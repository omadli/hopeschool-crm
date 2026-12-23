//! Botga yozilgan xabarlar. Javob shu so'rovning o'zida qaytadi: Telegram'ga alohida so'rov ketmaydi.
use axum::{
    Json,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use chrono::Utc;
use sea_orm::{ActiveValue::Set, TransactionTrait, entity::prelude::*, sea_query::OnConflict};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    ApiError, AppState,
    audit::{self, Kind},
    auth::parse_phone,
    entity::chat,
    family::{self, Kid},
};

/// Telegram javob olmasa update'ni qayta yuboradi; ko'rilganlar shu yerda turadi.
#[derive(Clone, Debug, DeriveEntityModel)]
#[sea_orm(table_name = "telegram_update")]
pub struct Model {
    #[sea_orm(primary_key, auto_increment = false)]
    pub update_id: i64,
    pub received_at: DateTimeUtc,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}
impl ActiveModelBehavior for ActiveModel {}

// Faqat kerakli maydonlar o'qiladi: Telegram yangisini qo'shsa ham bot to'xtamaydi.
#[derive(Deserialize)]
struct Update {
    update_id: i64,
    message: Option<Message>,
    my_chat_member: Option<Member>,
}
#[derive(Deserialize)]
struct Message {
    chat: Chat,
    from: Option<User>,
    text: Option<String>,
    contact: Option<Contact>,
}
#[derive(Deserialize)]
struct Chat {
    id: i64,
    r#type: String,
}
#[derive(Deserialize)]
struct User {
    id: i64,
}
#[derive(Deserialize)]
struct Contact {
    phone_number: String,
    user_id: Option<i64>,
}
#[derive(Deserialize)]
struct Member {
    chat: Chat,
    new_chat_member: Status,
}
#[derive(Deserialize)]
struct Status {
    status: String,
}

pub async fn webhook(
    State(s): State<AppState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Result<Response, ApiError> {
    let given = headers
        .get("x-telegram-bot-api-secret-token")
        .map_or(&b""[..], |v| v.as_bytes());
    if !same(given, s.webhook_secret.as_bytes()) {
        return Err(ApiError::Unauthorized);
    }
    let Ok(update) = serde_json::from_slice::<Update>(&body) else {
        // Rad etilsa, Telegram shuni qayta-qayta yuborib, keyingi xabarlarni ushlab turadi.
        tracing::warn!("telegram update o'qilmadi");
        return Ok(().into_response());
    };
    // Ko'rilgani va ishi birga yoziladi: xato chiqsa, Telegram qayta yuborganda boshidan bajariladi.
    let txn = s.db.begin().await?;
    let fresh = Entity::insert(ActiveModel {
        update_id: Set(update.update_id),
        received_at: Set(Utc::now()),
    })
    .on_conflict(OnConflict::column(Column::UpdateId).do_nothing().to_owned())
    .exec_without_returning(&txn)
    .await?;
    if fresh == 0 {
        return Ok(().into_response());
    }
    let mut answer = None;
    if let Some(m) = update.my_chat_member {
        if m.chat.r#type == "private" {
            switch(&txn, m.chat.id, m.new_chat_member.status == "member").await?;
        }
    } else if let Some(m) = update.message {
        answer = message(&txn, m).await?;
    }
    txn.commit().await?;
    Ok(answer.map_or_else(|| ().into_response(), |a| Json(a).into_response()))
}

fn say(chat: i64, text: &str, keyboard: &Value) -> Option<Value> {
    Some(json!({"method": "sendMessage", "chat_id": chat, "text": text, "reply_markup": keyboard}))
}

async fn message<C: ConnectionTrait>(db: &C, m: Message) -> Result<Option<Value>, ApiError> {
    let id = m.chat.id;
    let start = m.text.is_some_and(|t| t.starts_with("/start"));
    let nothing = json!({"remove_keyboard": true});
    if m.chat.r#type != "private" {
        // Guruhni ulash uchun (scripts/guruh.sh).
        let text = format!("Bu guruh raqami: {id}");
        return Ok(say(id, &text, &nothing).filter(|_| start));
    }
    let ask = json!({
        "keyboard": [[{"text": "📱 Raqamimni yuborish", "request_contact": true}]],
        "resize_keyboard": true,
    });
    let Some(contact) = m.contact else {
        let known = chat::Entity::find_by_id(id).one(db).await?;
        let Some(known) = known else {
            let text = "Assalomu alaykum! Bu Hope School boti.\n\nDavomat, baho va uyga vazifa shu yerga keladi. Buning uchun pastdagi tugma bilan raqamingizni yuboring.";
            return Ok(say(id, text, &ask));
        };
        // Yozayotgan bo'lsa, botni qayta yoqqan.
        switch(db, id, true).await?;
        let kids = family::kids(db, &known.phone).await?;
        return Ok(say(id, &hello(&kids), &nothing));
    };
    // Boshqa odamning kontakti yuborilsa, uning farzandlari ko'rinib qolmasin.
    if contact.user_id.is_none() || contact.user_id != m.from.map(|u| u.id) {
        let text = "Bu boshqa odamning raqami. Pastdagi tugmani bosib, o'zingiznikini yuboring.";
        return Ok(say(id, text, &ask));
    }
    // Telegram raqamni doim davlat kodi bilan beradi: 9 xonali chet el raqami o'zimiznikiga o'xshab qolmasin.
    let full = |p: &String| p.trim_start_matches('+').len() == 12;
    let phone = Some(contact.phone_number).filter(full);
    let Some(phone) = phone.and_then(|p| parse_phone(&p).ok()) else {
        let text =
            "Hozircha faqat O'zbekiston raqamlari ulanadi (+998). Markazga qo'ng'iroq qiling.";
        return Ok(say(id, text, &nothing));
    };
    let old = chat::Entity::find_by_id(id).one(db).await?;
    let row = chat::ActiveModel {
        telegram_id: Set(id),
        phone: Set(phone.clone()),
        linked_at: Set(Utc::now()),
        off_at: Set(None),
    };
    let again = OnConflict::column(chat::Column::TelegramId)
        .update_columns([
            chat::Column::Phone,
            chat::Column::LinkedAt,
            chat::Column::OffAt,
        ])
        .to_owned();
    chat::Entity::insert(row)
        .on_conflict(again)
        .exec_without_returning(db)
        .await?;
    let kids = family::kids(db, &phone).await?;
    if old.is_none_or(|c| c.phone != phone)
        && let Some(who) = family::names(db, [phone.as_str()].into_iter())
            .await?
            .remove(&phone)
    {
        audit::write(db, None, Kind::Add, format!("Botga ulandi: {who}"), vec![]).await?;
    }
    Ok(say(id, &hello(&kids), &nothing))
}

fn hello(kids: &[Kid]) -> String {
    let list = |parent: bool| {
        let own = kids.iter().filter(|k| k.parent == parent);
        own.map(|k| k.name.as_str()).collect::<Vec<_>>().join(", ")
    };
    let (children, own) = (list(true), list(false));
    if !children.is_empty() {
        format!(
            "✅ Ulandi. Farzandingiz: {children}\n\nDavomat, baho va uyga vazifa shu yerga keladi."
        )
    } else if !own.is_empty() {
        format!("✅ Ulandi. {own}, baho va uyga vazifa shu yerga keladi.")
    } else {
        "Raqamingiz saqlandi, lekin markaz ro'yxatida topilmadi. Markazga shu raqamingizni ayting, qo'shilgach xabarlar o'zi kela boshlaydi.".into()
    }
}

/// Odam botni to'xtatsa, unga yozilmaydi. Qayta yoqsa, davom etadi.
pub(crate) async fn switch<C: ConnectionTrait>(db: &C, id: i64, on: bool) -> Result<(), DbErr> {
    chat::Entity::update_many()
        .col_expr(chat::Column::OffAt, Expr::value((!on).then(Utc::now)))
        .filter(chat::Column::TelegramId.eq(id))
        .exec(db)
        .await?;
    Ok(())
}

/// Vaqt bo'yicha sir sizmasligi uchun hamma bayt solishtiriladi.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}
