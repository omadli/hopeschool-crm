//! Botga yozilgan xabarlar. Javob shu so'rovning o'zida qaytadi: Telegram'ga alohida so'rov ketmaydi.
use axum::{
    Json,
    extract::State,
    http::HeaderMap,
    response::{IntoResponse, Response},
};
use chrono::Utc;
use reqwest::multipart::Form;
use sea_orm::{ActiveValue::Set, TransactionTrait, entity::prelude::*, sea_query::OnConflict};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    ApiError, AppState,
    audit::{self, Kind},
    auth::parse_phone,
    bot::Bot,
    dump,
    entity::{bot_state, chat},
    family, letter,
    look::{Widget, html},
    notice,
    panel::{self, Person},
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
pub(crate) struct Message {
    #[serde(default)]
    pub message_id: i64,
    pub message_thread_id: Option<i64>,
    #[serde(default)]
    pub is_topic_message: bool,
    pub chat: Chat,
    pub from: Option<User>,
    pub sender_chat: Option<Chat>,
    pub text: Option<String>,
    contact: Option<Contact>,
}
#[derive(Deserialize)]
pub(crate) struct Chat {
    pub id: i64,
    pub r#type: String,
}
#[derive(Deserialize)]
pub(crate) struct User {
    pub id: i64,
}
#[derive(Deserialize)]
pub(crate) struct Contact {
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
    let (mut answer, mut widgets, mut ping) = (None, vec![], None);
    let mut to = 0;
    if let Some(m) = update.my_chat_member {
        if m.chat.r#type == "private" {
            switch(&txn, m.chat.id, m.new_chat_member.status == "member").await?;
        } else {
            // Guruhda botga ruxsat berildi: ochilmay qolgan topic'larga yana uriniladi.
            let own = format!("topic:{}:", m.chat.id);
            bot_state::Entity::delete_many()
                .filter(bot_state::Column::Key.starts_with(own))
                .filter(bot_state::Column::Value.eq(0))
                .exec(&txn)
                .await?;
        }
    } else if let Some(m) = update.message {
        if let Some(bot) = s.bot.clone().filter(|b| dump::wanted(&m, b)) {
            txn.commit().await?;
            tokio::spawn(async move { dump::run(s.db, &bot, m).await });
            return Ok(().into_response());
        }
        let chat = m.chat.id;
        answer = message(&txn, s.bot.as_deref(), m, &mut widgets, &mut ping).await?;
        to = chat;
    }
    txn.commit().await?;
    if let (Some(bot), Some((chats, text))) = (s.bot.clone(), ping) {
        // Javob bazada turibdi: xodimga xabar ketmay qolsa ham saytda ko'rinadi.
        tokio::spawn(async move {
            for to in chats {
                let sent = notice::send(&bot, to, &text, &[], None, Utc::now()).await;
                if let Err(why) = sent {
                    tracing::warn!("javob haqida xabar ketmadi: {why:?}");
                }
            }
        });
    }
    if let Some(bot) = s.bot.clone().filter(|_| !widgets.is_empty()) {
        // Telegram bir so'rovga bitta javob oladi, farzand esa bir nechta bo'lishi mumkin.
        tokio::spawn(async move { draw(&bot, to, widgets).await });
        return Ok(().into_response());
    }
    Ok(answer.map_or_else(|| ().into_response(), |a| Json(a).into_response()))
}

async fn draw(bot: &Bot, to: i64, widgets: Vec<Widget>) {
    for w in widgets {
        let button = bot.open("Kabinetda ochish", "/");
        let form = || {
            let form = Form::new()
                .text("chat_id", to.to_string())
                .text("parse_mode", "HTML");
            match &button {
                Some(b) => form.text("reply_markup", b.to_string()),
                None => form,
            }
        };
        let card = form()
            .text("html", w.html)
            .text("caption", html(&w.caption));
        if let Err(why) = bot.call("sendWidget", card).await {
            tracing::warn!("widget ketmadi: {why:?}");
            let text = form().text("text", html(&w.text));
            if let Err(why) = bot.call("sendMessage", text).await {
                tracing::warn!("javob ketmadi: {why:?}");
            }
        }
    }
}
fn say(chat: i64, text: &str, keyboard: &Value) -> Option<Value> {
    Some(
        json!({"method": "sendMessage", "chat_id": chat, "text": html(text), "parse_mode": "HTML", "reply_markup": keyboard}),
    )
}

async fn message<C: ConnectionTrait>(
    db: &C,
    bot: Option<&Bot>,
    m: Message,
    widgets: &mut Vec<Widget>,
    ping: &mut Option<(Vec<i64>, String)>,
) -> Result<Option<Value>, ApiError> {
    let id = m.chat.id;
    let text = m.text.unwrap_or_default();
    if m.chat.r#type != "private" {
        // Guruhni ulash uchun (scripts/guruh.sh).
        let answer = json!({"method": "sendMessage", "chat_id": id, "text": format!("Bu guruh raqami: {id}")});
        return Ok(text.starts_with("/start").then_some(answer));
    }
    let ask = panel::guest();
    let Some(contact) = m.contact else {
        let known = chat::Entity::find_by_id(id).one(db).await?;
        let Some(known) = known else {
            if panel::is_about(&text) {
                return Ok(say(id, &panel::about(db).await?, &ask));
            }
            let text = "\u{1}👋 Assalomu alaykum! Bu Hope School boti\n\n✅ Davomat, ⭐ baho va 📝 uyga vazifa shu yerga keladi.\n\n👇 Pastdagi tugma bilan raqamingizni yuboring.";
            return Ok(say(id, text, &ask));
        };
        // Yozayotgan bo'lsa, botni qayta yoqqan.
        switch(db, id, true).await?;
        let mut who = Person::find(db, &known.phone).await?;
        if panel::is_parent(&text) {
            who.become_parent(db, &known.phone).await?;
            who = Person::find(db, &known.phone).await?;
        } else if text.starts_with("/start")
            && let Some((ask, keys)) = who.ask_who()
        {
            return Ok(say(id, &ask, &keys));
        }
        if panel::is_cabinet(&text)
            && let Some(button) = bot.and_then(|b| b.open("Kabinetni ochish", "/"))
        {
            return Ok(say(id, "Kabinet shu yerda, parolsiz ochiladi.", &button));
        }
        if bot.is_some() {
            *widgets = who.widgets(db, &text).await?;
        }
        let answer = if panel::is_about(&text) {
            Some(panel::about(db).await?)
        } else {
            who.answer(db, &text).await?
        };
        if answer.is_none()
            && !text.starts_with('/')
            && let Some(got) = letter::reply(db, id, &text).await?
        {
            *ping = Some(got);
            return Ok(say(id, "✅ Javobingiz yetkazildi", &who.menu()));
        }
        let answer = answer.unwrap_or_else(|| who.hello());
        return Ok(say(id, &answer, &who.menu()));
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
        return Ok(say(id, text, &ask));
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
    if old.is_none_or(|c| c.phone != phone)
        && let Some(who) = family::names(db, [phone.as_str()].into_iter())
            .await?
            .remove(&phone)
    {
        audit::write(db, None, Kind::Add, format!("Botga ulandi: {who}"), vec![]).await?;
    }
    let who = Person::find(db, &phone).await?;
    if let Some((ask, keys)) = who.ask_who() {
        return Ok(say(id, &ask, &keys));
    }
    Ok(say(id, &who.hello(), &who.menu()))
}

/// Shu Telegram ulangan telefon raqami.
pub(crate) async fn phone_of(db: &DatabaseConnection, id: i64) -> Result<Option<String>, DbErr> {
    let known = chat::Entity::find_by_id(id).one(db).await?;
    Ok(known.map(|c| c.phone))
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
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}
