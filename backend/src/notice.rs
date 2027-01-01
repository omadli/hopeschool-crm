//! Ota-ona va o'quvchiga botdan boradigan xabarlar: davomat, baho va uyga vazifa.
//! Navbatda faqat "kimga, qaysi dars haqida" turadi. Matn yuborish paytida bazadan yoziladi:
//! o'qituvchi shu orada tuzatsa, to'g'risi boradi. Yuborilgandan keyin tuzatsa, "Tuzatildi" deb qayta boradi.
use std::{
    collections::BTreeMap,
    sync::Arc,
    time::{Duration, Instant},
};

use chrono::{DateTime, Timelike, Utc};
use reqwest::multipart::Form;
use sea_orm::{
    ActiveValue::Set,
    Condition, QueryOrder, QuerySelect,
    entity::prelude::*,
    sea_query::{OnConflict, Query},
};
use serde_json::{Value, json};

use crate::{
    bell::Rest,
    bot::{self, Bot, Fail},
    entity::{
        account, album, branch, chat, enroll, lesson, letter_to, mark, mark::Came, message, photo,
        reminder, staff, student, study_group, todo,
    },
    family::Parents,
    groups,
    journal::{self, Score},
    letter,
    look::{BOLD, html, quote, whose},
    nudge, settings, telegram,
    timetable::{day_text, long_day, tashkent, today},
};

/// Kechiktiriladigan vaqt, millisekund.
const MINUTE: i64 = 60_000;
#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    /// Faqat ota-onaga
    Davomat,
    /// Baho va uyga vazifa bitta xabarda
    Dars,
}
impl Kind {
    fn key(self) -> &'static str {
        match self {
            Self::Davomat => "davomat",
            Self::Dars => "dars",
        }
    }
    /// Adashib bosilganini tuzatishga ulgurish uchun.
    fn delay(self) -> i64 {
        match self {
            Self::Davomat => MINUTE,
            Self::Dars => 5 * MINUTE,
        }
    }
}

/// Darsdagi o'zgarish bilan bitta tranzaksiyada chaqiriladi: biri yozilib, ikkinchisi yo'qolib qolmaydi.
pub async fn queue<C: ConnectionTrait>(
    db: &C,
    lesson: &lesson::Model,
    kind: Kind,
    enrolls: Vec<enroll::Model>,
) -> Result<(), DbErr> {
    // Eski darsni tartibga solish hech kimni bezovta qilmaydi.
    if lesson.day < today() - chrono::Days::new(1) {
        return Ok(());
    }
    let kids: BTreeMap<i64, student::Model> = student::Entity::find()
        .filter(student::Column::Id.is_in(enrolls.iter().map(|e| e.student_id)))
        .filter(student::Column::ArchivedAt.is_null())
        .all(db)
        .await?
        .into_iter()
        .map(|s| (s.id, s))
        .collect();
    let parents = Parents::of(db, kids.values()).await?;
    let phones = kids.values().filter_map(|s| s.phone.as_ref());
    let chats = chat::Entity::find()
        .filter(chat::Column::Phone.is_in(phones.chain(parents.phones())))
        .filter(chat::Column::OffAt.is_null())
        .all(db)
        .await?;
    let due = Utc::now().timestamp_millis() + kind.delay();
    let mut rows = vec![];
    for e in &enrolls {
        let Some(kid) = kids.get(&e.student_id) else {
            continue;
        };
        for c in chats.iter().filter(|c| reads(&parents, kid, c, kind)) {
            rows.push(message::ActiveModel {
                telegram_id: Set(c.telegram_id),
                kind: Set(kind.key().into()),
                lesson_id: Set(lesson.id),
                enroll_id: Set(e.id),
                due: Set(due),
                last: Set(String::new()),
                error: Set(String::new()),
                ..Default::default()
            });
        }
    }
    if rows.is_empty() {
        return Ok(());
    }
    use message::Column::{Due, EnrollId, Error, Kind as K, LessonId, SentAt, TelegramId};
    let again = OnConflict::columns([TelegramId, K, LessonId, EnrollId])
        .update_columns([Due, SentAt, Error])
        .to_owned();
    message::Entity::insert_many(rows)
        .on_conflict(again)
        .exec_without_returning(db)
        .await?;
    Ok(())
}
/// O'qituvchi qatori, yangi qatordan boshlanadi.
pub(crate) async fn teacher<C: ConnectionTrait>(db: &C, id: i64) -> Result<String, DbErr> {
    let who = staff::Entity::find_by_id(id).one(db).await?;
    Ok(who.map_or(String::new(), |w| format!("\n👤 O'qituvchi: {}", w.name)))
}
fn reads(parents: &Parents, kid: &student::Model, c: &chat::Model, kind: Kind) -> bool {
    parents.has(kid.id, &c.phone) || (kind == Kind::Dars && kid.phone.as_ref() == Some(&c.phone))
}

enum Letter {
    /// Aytadigan gap qolmagan
    Nothing,
    /// Rasm hali guruhga yuklanmoqda
    Later,
    Ready {
        text: String,
        photos: Vec<String>,
    },
}
/// Avval xabar ketgan bo'lsa, bekor bo'lgani ham aytiladi: ota-onada eskisi qolib ketmasin.
fn taken_back(m: &message::Model, text: String) -> Letter {
    if m.last.is_empty() {
        return Letter::Nothing;
    }
    Letter::Ready {
        text,
        photos: vec![],
    }
}
async fn compose(
    db: &DatabaseConnection,
    m: &message::Model,
    now: DateTime<Utc>,
) -> Result<Letter, DbErr> {
    let kind = match m.kind.as_str() {
        "davomat" => Kind::Davomat,
        "dars" => Kind::Dars,
        _ => return Ok(Letter::Nothing),
    };
    let c = chat::Entity::find_by_id(m.telegram_id).one(db).await?;
    let l = lesson::Entity::find_by_id(m.lesson_id).one(db).await?;
    let e = enroll::Entity::find_by_id(m.enroll_id).one(db).await?;
    let (Some(c), Some(l), Some(e)) = (c, l, e) else {
        return Ok(Letter::Nothing);
    };
    let kid = student::Entity::find_by_id(e.student_id).one(db).await?;
    let parents = Parents::of(db, kid.iter()).await?;
    // Navbatda turganda raqam almashgan yoki o'quvchi arxivga tushgan bo'lishi mumkin.
    let Some(kid) = kid.filter(|k| {
        c.off_at.is_none()
            && k.archived_at.is_none()
            && reads(&parents, k, &c, kind)
            && crate::family::inside(&e, l.day)
    }) else {
        return Ok(Letter::Nothing);
    };
    let parent = parents.has(kid.id, &c.phone);
    let group = study_group::Entity::find_by_id(l.group_id).one(db).await?;
    let Some(group) = group else {
        return Ok(Letter::Nothing);
    };
    let place = format!("📚 {}, {}", group.name, day_text(l.day));
    let mark = mark::Entity::find()
        .filter(mark::Column::LessonId.eq(l.id))
        .filter(mark::Column::EnrollId.eq(e.id))
        .one(db)
        .await?;
    if kind == Kind::Davomat {
        let Some((came, reason)) = mark.and_then(|m| Some((m.came?, m.reason))) else {
            return Ok(taken_back(
                m,
                format!(
                    "{BOLD}🔄 Farzandingiz {}: oldingi davomat xabarini hisobga olmang\n{place}",
                    kid.name
                ),
            ));
        };
        let mut head = match came {
            Came::Keldi => format!("✅ Farzandingiz {} darsga keldi", kid.name),
            Came::Kechikdi => format!("⏰ Farzandingiz {} darsga kechikib keldi", kid.name),
            Came::Kelmadi => format!("❌ Farzandingiz {} darsga kelmadi", kid.name),
        };
        head += &format!("\n{place}");
        if came != Came::Kelmadi {
            head += &format!(", soat {}", l.start);
        } else if !reason.is_empty() {
            head += &format!("\n💬 Sababi: {reason}");
        } else {
            let phone = settings::load_center(db).await?.phone;
            head += "\n❗️ Sababini markazga aytib qo'ying";
            if !phone.is_empty() {
                head += &format!(": +998{phone}");
            }
        }
        return Ok(Letter::Ready {
            text: format!("{BOLD}{head}"),
            photos: vec![],
        });
    }
    let mut parts = vec![];
    if let Some(mark) = mark {
        if let Some(g) = mark.points {
            let grade = Score(g, mark.out_of.unwrap_or(5));
            let word = match if grade.1 == 5 { g } else { 0 } {
                5 => ", a'lo 🎉",
                4 => ", yaxshi 👏",
                3 => ", qoniqarli",
                2 => ", qoniqarsiz",
                _ => "",
            };
            parts.push(format!("⭐ Baho: {grade}{word}"));
        }
        if !mark.remark.is_empty() && parent {
            parts.push(format!("💬 O'qituvchi izohi:\n{}", quote(&mark.remark)));
        }
    }
    if !l.homework.is_empty() {
        parts.push(format!("📝 Uyga vazifa:\n{}", quote(&l.homework)));
    }
    let shots: Vec<(Option<String>, DateTime<Utc>)> = photo::Entity::find()
        .select_only()
        .columns([photo::Column::FileId, photo::Column::At])
        .filter(photo::Column::LessonId.eq(l.id))
        .order_by_asc(photo::Column::Id)
        .into_tuple()
        .all(db)
        .await?;
    let patience = now - chrono::Duration::minutes(15);
    if shots.iter().any(|(id, at)| id.is_none() && *at > patience) {
        return Ok(Letter::Later);
    }
    let total = shots.len();
    let photos: Vec<String> = shots
        .into_iter()
        .filter_map(|(id, _)| id.filter(|x| !x.is_empty()))
        .collect();
    if photos.len() < total {
        parts.push("Vazifa rasmini kabinetda oching: crm.hopeschool.uz".into());
    } else if total > 0 && l.homework.is_empty() {
        parts.push("📝 Uyga vazifa rasmda".into());
    }
    if parts.is_empty() {
        return Ok(taken_back(
            m,
            format!(
                "{BOLD}🔄 {}{}: oldingi baho va vazifani hisobga olmang\n{place}",
                if parent { "Farzandingiz " } else { "" },
                kid.name
            ),
        ));
    }
    Ok(Letter::Ready {
        text: format!(
            "{BOLD}{}\n{place}{}\n\n{}",
            whose(&kid.name, parent),
            teacher(db, l.teacher_id).await?,
            parts.join("\n\n")
        ),
        photos,
    })
}

pub(crate) struct Media {
    pub video: bool,
    pub file_id: String,
}
/// Kechasi ovozsiz.
pub(crate) fn plain(to: i64, now: DateTime<Utc>) -> Form {
    let hour = (now + chrono::Duration::hours(5)).hour();
    let quiet = !(7..22).contains(&hour);
    Form::new()
        .text("chat_id", to.to_string())
        .text("disable_notification", quiet.to_string())
        .text("parse_mode", "HTML")
}
/// Bittasi o'zi, ko'pi bitta albom bo'lib boradi. Albomga tugma qo'yib bo'lmaydi, Telegram ruxsat bermaydi.
pub(crate) async fn show(
    bot: &Bot,
    form: impl Fn() -> Form,
    media: &[Media],
    text: &str,
) -> Result<(), Fail> {
    let caption = html(text);
    let kind = |m: &Media| if m.video { "video" } else { "photo" };
    let got = if let [one] = media {
        let form = form()
            .text(kind(one), one.file_id.clone())
            .text("caption", caption);
        let method = if one.video { "sendVideo" } else { "sendPhoto" };
        bot.call(method, form).await
    } else {
        let list = media.iter().enumerate().map(|(i, m)| {
            let caption = if i == 0 { caption.as_str() } else { "" };
            json!({"type": kind(m), "media": m.file_id, "caption": caption, "parse_mode": "HTML"})
        });
        let list = json!(list.collect::<Vec<_>>()).to_string();
        bot.call("sendMediaGroup", form().text("media", list)).await
    };
    got.map(|_| ())
}
pub(crate) async fn send(
    bot: &Bot,
    to: i64,
    text: &str,
    photos: &[String],
    open: Option<Value>,
    now: DateTime<Utc>,
) -> Result<(), Fail> {
    let form = || match &open {
        Some(button) => plain(to, now).text("reply_markup", button.to_string()),
        None => plain(to, now),
    };
    // Rasm tagidagi yozuv 1024 belgidan oshmaydi.
    let short = text.encode_utf16().count() <= 1000;
    if photos.is_empty() || !short {
        let form = form().text("text", html(text));
        bot.call("sendMessage", form).await?;
    }
    if photos.is_empty() {
        return Ok(());
    }
    let media = photos.iter().map(|id| Media {
        video: false,
        file_id: id.clone(),
    });
    let media: Vec<_> = media.collect();
    let caption = if short { text } else { "" };
    let got = if media.len() == 1 {
        show(bot, form, &media, caption).await
    } else {
        show(bot, || plain(to, now), &media, caption).await
    };
    match got {
        // Bot almashgan bo'lsa, eski file_id ishlamaydi: vazifa matni baribir borsin.
        Err(Fail::Refused(why)) if why.contains("file") && short => {
            tracing::warn!("rasm ketmadi: {why}");
            let text = format!("{text}\n\nVazifa rasmini kabinetda oching: crm.hopeschool.uz");
            bot.call("sendMessage", form().text("text", html(&text)))
                .await?;
            Ok(())
        }
        other => other,
    }
}

/// Xabar qaysi farzand haqida bo'lsa, kabinet shunisida ochiladi.
async fn kid_page(db: &DatabaseConnection, bot: &Bot, enroll: i64) -> Result<Option<Value>, DbErr> {
    let e = enroll::Entity::find_by_id(enroll).one(db).await?;
    Ok(e.and_then(|e| {
        let path = format!("/farzandlarim?farzand={}", e.student_id);
        bot.open("Kabinetda ochish", &path)
    }))
}

/// Vaqti kelganlarini yuboradi. Bitta odamga ketmasa, qolganlari kutib qolmaydi.
pub async fn tick(db: &DatabaseConnection, bot: &Bot, now: DateTime<Utc>) -> Result<(), Fail> {
    let started = std::time::Instant::now();
    let rows = message::Entity::find()
        .filter(message::Column::SentAt.is_null())
        // Deploy paytida eski kod yangi turdagi xabarga tegmaydi.
        .filter(message::Column::Kind.is_in([Kind::Davomat.key(), Kind::Dars.key()]))
        .filter(message::Column::Error.eq(""))
        .filter(message::Column::Due.lte(now.timestamp_millis()))
        .order_by_asc(message::Column::Due)
        .order_by_asc(message::Column::Id)
        .limit(25)
        .all(db)
        .await?;
    for m in rows {
        // Navbatchilik 2 daqiqa: undan oldin tugatiladi, aks holda boshqa nusxa takror yuboradi.
        if started.elapsed() > Duration::from_secs(50) {
            break;
        }
        // Shu orada o'qituvchi yana tuzatgan bo'lsa, muddati boshqa: yangi navbatiga tegilmaydi.
        let own = Condition::all()
            .add(message::Column::Id.eq(m.id))
            .add(message::Column::Due.eq(m.due));
        let row = || message::Entity::update_many().filter(own.clone());
        let done = row().col_expr(message::Column::SentAt, Expr::value(Utc::now()));
        let (text, photos) = match compose(db, &m, now).await? {
            Letter::Ready { text, photos } => (text, photos),
            Letter::Nothing => {
                done.exec(db).await?;
                continue;
            }
            Letter::Later => {
                let due = now.timestamp_millis() + MINUTE / 3;
                row()
                    .col_expr(message::Column::Due, Expr::value(due))
                    .exec(db)
                    .await?;
                continue;
            }
        };
        let whole = format!("{text}\n{}", photos.join(" "));
        if whole == m.last {
            done.exec(db).await?;
            continue;
        }
        let text = if m.last.is_empty() {
            text
        } else {
            format!("✏️ Tuzatildi\n{text}")
        };
        let open = kid_page(db, bot, m.enroll_id).await?;
        match send(bot, m.telegram_id, &text, &photos, open, now).await {
            Ok(()) => {
                message::Entity::update_many()
                    .col_expr(message::Column::Last, Expr::value(whole))
                    .filter(message::Column::Id.eq(m.id))
                    .exec(db)
                    .await?;
                done.exec(db).await?;
            }
            Err(Fail::Refused(why)) if !why.contains("Unauthorized") => {
                refused(db, m.telegram_id, &why).await?;
                row()
                    .col_expr(message::Column::Error, Expr::value(why))
                    .exec(db)
                    .await?;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Botni to'xtatgan odamga boshqa yozilmaydi.
pub(crate) async fn refused(db: &DatabaseConnection, to: i64, why: &str) -> Result<(), DbErr> {
    tracing::warn!("xabar ketmadi: {why}");
    let gone = ["Forbidden", "chat not found", "deactivated"];
    if gone.iter().any(|x| why.contains(x)) {
        telegram::switch(db, to, false).await?;
    }
    Ok(())
}

/// Bir soat ichida boshlanadigan darslarni eslatadi. Ulgurmaganini keyingi safar yuboradi.
pub async fn remind(db: &DatabaseConnection, bot: &Bot, now: DateTime<Utc>) -> Result<(), Fail> {
    let started = std::time::Instant::now();
    let (day, time) = tashkent(now);
    let (last_day, last) = tashkent(now + chrono::Duration::hours(1));
    let t = groups::load_since(db, day, None).await?;
    let soon: Vec<_> = t
        .classes
        .iter()
        .filter_map(|c| Some((c, t.lesson(c, day)?)))
        .filter(|(_, s)| s.start > time && (s.start <= last || last_day > day))
        .collect();
    if soon.is_empty() {
        return Ok(());
    }
    let ids = || soon.iter().map(|(c, _)| c.id);
    let enrolls = enroll::Entity::find()
        .filter(enroll::Column::GroupId.is_in(ids()))
        .filter(journal::on_day(day))
        .all(db)
        .await?;
    let kids = student::Entity::find()
        .filter(student::Column::Id.is_in(enrolls.iter().map(|e| e.student_id)))
        .filter(student::Column::ArchivedAt.is_null())
        .order_by_asc(student::Column::Name)
        .all(db)
        .await?;
    let parents = Parents::of(db, kids.iter()).await?;
    let phones = kids.iter().filter_map(|s| s.phone.as_ref());
    let chats = chat::Entity::find()
        .filter(chat::Column::Phone.is_in(phones.chain(parents.phones())))
        .filter(chat::Column::OffAt.is_null())
        .all(db)
        .await?;
    let done = reminder::Entity::find()
        .filter(reminder::Column::Day.eq(day))
        .filter(reminder::Column::GroupId.is_in(ids()))
        .all(db)
        .await?;
    let rooms = groups::room_names(db).await?;
    let branches = branch::Entity::find().all(db).await?;
    for (class, slot) in &soon {
        // Bajarish kerak bo'lgan vazifa: oxirgi o'tilgan darsniki.
        let last = lesson::Entity::find()
            .filter(lesson::Column::GroupId.eq(class.id))
            .filter(lesson::Column::Day.lt(day))
            .order_by_desc(lesson::Column::Day)
            .one(db)
            .await?;
        let task: String = last.map_or(String::new(), |l| l.homework);
        let task: String = task.chars().take(500).collect();
        for c in &chats {
            let here = |k: &&student::Model| {
                let mut own = enrolls.iter().filter(|e| e.group_id == class.id);
                own.any(|e| e.student_id == k.id) && reads(&parents, k, c, Kind::Dars)
            };
            let own: Vec<_> = kids.iter().filter(here).collect();
            let names: Vec<&str> = own.iter().map(|k| k.name.as_str()).collect();
            let was = |r: &reminder::Model| {
                (r.telegram_id, r.group_id, &r.start) == (c.telegram_id, class.id, &slot.start)
            };
            if names.is_empty() || done.iter().any(was) {
                continue;
            }
            if started.elapsed() > Duration::from_secs(50) {
                return Ok(());
            }
            let row = reminder::ActiveModel {
                telegram_id: Set(c.telegram_id),
                group_id: Set(class.id),
                day: Set(day),
                start: Set(slot.start.clone()),
                ..Default::default()
            };
            let branch = branches.iter().find(|b| b.id == class.branch_id);
            let mut text = format!(
                "{BOLD}🔔 Bugun soat {} da dars bor\n{}\n📚 {}\n📍 {}, {}",
                slot.start,
                whose(
                    &names.join(", "),
                    own.iter().any(|k| parents.has(k.id, &c.phone))
                ),
                class.name,
                branch.map_or("", |b| &b.name),
                rooms.get(&slot.room_id).map_or("", String::as_str),
            );
            if !task.is_empty() {
                text += &format!("\n\n📝 Uyga vazifa:\n{}", quote(&task));
            }
            once(db, bot, c.telegram_id, row, &text, None, now).await?;
        }
    }
    Ok(())
}
/// Avval yoziladi, keyin yuboriladi: dastur shu payt o'chsa, eslatma ikki marta bormaydi.
async fn once(
    db: &DatabaseConnection,
    bot: &Bot,
    to: i64,
    row: reminder::ActiveModel,
    text: &str,
    open: Option<Value>,
    now: DateTime<Utc>,
) -> Result<(), Fail> {
    let row = reminder::Entity::insert(row).exec(db).await?.last_insert_id;
    match send(bot, to, text, &[], open, now).await {
        Err(Fail::Refused(why)) if !why.contains("Unauthorized") => {
            Ok(refused(db, to, &why).await?)
        }
        Err(e) => {
            reminder::Entity::delete_by_id(row).exec(db).await?;
            Err(e)
        }
        Ok(()) => Ok(()),
    }
}

/// Ishlayotgan xodimning botga ulangan chatlari.
pub(crate) async fn staff_chats<C: ConnectionTrait>(db: &C, id: i64) -> Result<Vec<i64>, DbErr> {
    let account = Query::select()
        .column(staff::Column::AccountId)
        .from(staff::Entity)
        .and_where(staff::Column::Id.eq(id))
        .and_where(staff::Column::ArchivedAt.is_null())
        .to_owned();
    let phone = Query::select()
        .column(account::Column::Phone)
        .from(account::Entity)
        .and_where(account::Column::Id.in_subquery(account))
        .to_owned();
    chat::Entity::find()
        .select_only()
        .column(chat::Column::TelegramId)
        .filter(chat::Column::Phone.in_subquery(phone))
        .filter(chat::Column::OffAt.is_null())
        .into_tuple()
        .all(db)
        .await
}

/// Dars tugaganiga 10 daqiqa bo'ldi, davomat esa belgilanmagan: guruh o'qituvchisiga bir marta eslatadi.
pub async fn unmarked(db: &DatabaseConnection, bot: &Bot, now: DateTime<Utc>) -> Result<(), Fail> {
    let (day, till) = tashkent(now - chrono::Duration::minutes(10));
    // Bir soatdan oshgani eslatilmaydi: bot uzoq o'chib tursa, eskilari birdan bormasin.
    let (from_day, from) = tashkent(now - chrono::Duration::hours(1));
    let t = groups::load_since(db, day, None).await?;
    let marked = |id: i64| t.held.get(&(id, day)).is_some_and(|h| h.marked);
    let mut ended: Vec<_> = t
        .classes
        .iter()
        .filter_map(|c| Some((c, t.lesson(c, day)?)))
        .filter(|(_, s)| s.end <= till && (s.end > from || from_day < day))
        .filter(|(c, _)| !marked(c.id))
        .collect();
    if ended.is_empty() {
        return Ok(());
    }
    // Bo'sh guruhda belgilaydigan odam yo'q.
    let full: Vec<i64> = enroll::Entity::find()
        .select_only()
        .column(enroll::Column::GroupId)
        .filter(enroll::Column::GroupId.is_in(ended.iter().map(|(c, _)| c.id)))
        .filter(journal::on_day(day))
        .into_tuple()
        .all(db)
        .await?;
    ended.retain(|(c, _)| full.contains(&c.id));
    for (class, slot) in ended {
        let chats = staff_chats(db, class.teacher_id).await?;
        for to in chats {
            // O'qituvchining farzandi shu guruhda bo'lsa, dars oldidan eslatma bilan aralashmaydi.
            let start = format!("davomat {}", slot.start);
            let done = reminder::Entity::find()
                .filter(reminder::Column::TelegramId.eq(to))
                .filter(reminder::Column::GroupId.eq(class.id))
                .filter(reminder::Column::Day.eq(day))
                .filter(reminder::Column::Start.eq(&start));
            if done.one(db).await?.is_some() {
                continue;
            }
            let row = reminder::ActiveModel {
                telegram_id: Set(to),
                group_id: Set(class.id),
                day: Set(day),
                start: Set(start),
                ..Default::default()
            };
            let pupils = full.iter().filter(|id| **id == class.id).count();
            let text = format!(
                "{BOLD}⚠️ Davomat hali belgilanmagan\n\n📚 {}\n📆 {}\n⏰ {}–{}, dars tugadi\n👥 {pupils} o'quvchi\n\nBelgilasangiz, ota-onalarga xabar o'zi boradi.",
                class.name,
                long_day(day),
                slot.start,
                slot.end
            );
            let page = format!("/davomat?guruh={}", class.id);
            let open = bot.open("Davomatni belgilash", &page);
            once(db, bot, to, row, &text, open, now).await?;
        }
    }
    Ok(())
}

/// Navbatdagi eng yaqin ish qachon: ishchi shungacha uxlaydi.
pub async fn waiting(db: &DatabaseConnection) -> Result<Option<DateTime<Utc>>, DbErr> {
    let letters = letter_to::Entity::find()
        .filter(letter_to::Column::SentAt.is_null())
        .filter(letter_to::Column::Error.eq(""));
    let albums = album::Entity::find().filter(album::Column::Tell.eq(true));
    if letters.count(db).await? > 0 || albums.count(db).await? > 0 {
        return Ok(Some(Utc::now()));
    }
    let m = message::Entity::find()
        .filter(message::Column::SentAt.is_null())
        .filter(message::Column::Kind.is_in([Kind::Davomat.key(), Kind::Dars.key()]))
        .filter(message::Column::Error.eq(""))
        .order_by_asc(message::Column::Due)
        .one(db)
        .await?;
    let t = todo::Entity::find()
        .filter(todo::Column::NextAt.is_not_null())
        .order_by_asc(todo::Column::NextAt)
        .one(db)
        .await?;
    let m = m.and_then(|m| DateTime::from_timestamp_millis(m.due));
    Ok(m.into_iter().chain(t.and_then(|t| t.next_at)).min())
}

/// `site`: tashqi manzil. Berilmasa, bot xabar qabul qilmaydi (kompyuterdagi nusxa saytnikini tortib olmasin).
pub async fn run(db: DatabaseConnection, bot: Arc<Bot>, secret: Arc<str>) {
    if let Some(site) = &bot.site {
        let connect = async || {
            let hook = Form::new()
                .text("url", format!("{site}/api/telegram/webhook"))
                .text("secret_token", secret.to_string())
                .text("allowed_updates", r#"["message","my_chat_member"]"#);
            bot.call("setWebhook", hook).await?;
            // Yozish joyi yonidagi tugma: kabinet Telegram ichida ochiladi.
            let menu = json!({"type": "web_app", "text": "Kabinet", "web_app": {"url": site}});
            let menu = Form::new().text("menu_button", menu.to_string());
            bot.call("setChatMenuButton", menu).await
        };
        while let Err(e) = connect().await {
            // Ikkala nusxa birga ulansa, Telegram bittasidan bir soniya kutishni so'raydi.
            let pause = match e {
                Fail::Wait(n) => n.unsigned_abs(),
                e => {
                    tracing::warn!("bot ulanmadi: {e:?}");
                    60
                }
            };
            tokio::time::sleep(Duration::from_secs(pause)).await;
        }
    }
    // Jadval og'irroq o'qiladi, eslatmaga daqiqada bir marta yetadi.
    let mut minute = Instant::now();
    let mut rest = Rest::new(Duration::from_secs(3));
    loop {
        let next = if rest.is_awake() {
            None
        } else {
            waiting(&db).await.unwrap_or_default()
        };
        rest.wait(next).await;
        if !matches!(bot::take_turn(&db, bot::PEOPLE_TURN).await, Ok(true)) {
            continue;
        }
        let mut result = tick(&db, &bot, Utc::now()).await;
        if result.is_ok() {
            result = letter::tick(&db, &bot, Utc::now()).await;
        }
        if result.is_ok() {
            result = crate::todo::tick(&db, &bot, Utc::now()).await;
        }
        if result.is_ok() {
            result = crate::shot::tell(&db, &bot, Utc::now()).await;
        }
        if result.is_ok() && minute.elapsed() >= bot::MINUTE {
            minute = Instant::now();
            result = remind(&db, &bot, Utc::now()).await;
            if result.is_ok() {
                result = unmarked(&db, &bot, Utc::now()).await;
            }
            if result.is_ok() {
                result = nudge::debts(&db, &bot, Utc::now()).await;
            }
            if result.is_ok() {
                result = nudge::tills(&db, &bot, Utc::now()).await;
            }
            if result.is_ok() {
                result = nudge::thaws(&db, &bot, Utc::now()).await;
            }
        }
        bot::end_turn(&db, bot::PEOPLE_TURN, result).await;
    }
}
