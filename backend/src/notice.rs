//! Ota-ona va o'quvchiga botdan boradigan xabarlar: davomat, baho va uyga vazifa.
//! Navbatda faqat "kimga, qaysi dars haqida" turadi. Matn yuborish paytida bazadan yoziladi:
//! o'qituvchi shu orada tuzatsa, to'g'risi boradi. Yuborilgandan keyin tuzatsa, "Tuzatildi" deb qayta boradi.
use std::{collections::BTreeMap, sync::Arc, time::Duration};

use chrono::{DateTime, Datelike, Timelike, Utc};
use reqwest::multipart::Form;
use sea_orm::{
    ActiveValue::Set,
    Condition, QueryOrder, QuerySelect,
    entity::prelude::*,
    sea_query::{OnConflict, Query},
};
use serde_json::{Value, json};

use crate::{
    bot::{self, Bot, Fail},
    entity::{
        account, branch, chat, enroll, lesson, mark, mark::Came, message, pause, photo, reminder,
        staff, student, study_group,
    },
    groups, journal, letter,
    look::{BOLD, html, quote},
    nudge, settings, telegram,
    timetable::{Slot, long_day, tashkent, today},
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
    let phones = kids.values().flat_map(|s| [&s.phone, &s.parent_phone]);
    let chats = chat::Entity::find()
        .filter(chat::Column::Phone.is_in(phones.flatten()))
        .filter(chat::Column::OffAt.is_null())
        .all(db)
        .await?;
    let due = Utc::now().timestamp_millis() + kind.delay();
    let mut rows = vec![];
    for e in &enrolls {
        let Some(kid) = kids.get(&e.student_id) else {
            continue;
        };
        for c in chats.iter().filter(|c| reads(kid, c, kind)) {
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
fn is_parent(kid: &student::Model, c: &chat::Model) -> bool {
    kid.parent_phone.as_ref() == Some(&c.phone)
}
fn reads(kid: &student::Model, c: &chat::Model, kind: Kind) -> bool {
    is_parent(kid, c) || (kind == Kind::Dars && kid.phone.as_ref() == Some(&c.phone))
}

/// Xabardagi dars: guruh, o'qituvchi, vaqt va joy.
struct Places {
    staff: BTreeMap<i64, String>,
    rooms: BTreeMap<i64, String>,
    branches: BTreeMap<i64, branch::Model>,
}
impl Places {
    async fn load(db: &DatabaseConnection) -> Result<Self, DbErr> {
        let staff = staff::Entity::find().all(db).await?;
        let branches = branch::Entity::find().all(db).await?;
        Ok(Self {
            staff: staff.into_iter().map(|s| (s.id, s.name)).collect(),
            rooms: groups::room_names(db).await?,
            branches: branches.into_iter().map(|b| (b.id, b)).collect(),
        })
    }
    /// Manzil faqat darsga kelishdan oldin kerak.
    fn card(&self, group: &str, teacher: i64, branch: i64, s: &Slot, address: bool) -> String {
        let teacher = self.staff.get(&teacher).map_or("", String::as_str);
        let room = self.rooms.get(&s.room_id).map_or("", String::as_str);
        let branch = self.branches.get(&branch).map(|b| {
            let address = Some(&b.address).filter(|a| address && !a.is_empty());
            address.map_or(b.name.clone(), |a| format!("{}, {a}", b.name))
        });
        format!(
            "📚 {group}\n👤 O'qituvchi: {teacher}\n📆 {}\n⏰ {}–{}\n📍 {room}, {}",
            long_day(s.day),
            s.start,
            s.end,
            branch.unwrap_or_default()
        )
    }
}
/// Shu darsdan keyingi, hali boshlanmagan dars. O'quvchi guruhdan chiqqan bo'lsa, yo'q.
async fn next_lesson(
    db: &DatabaseConnection,
    l: &lesson::Model,
    e: &enroll::Model,
    now: DateTime<Utc>,
) -> Result<Option<String>, DbErr> {
    let (day, time) = tashkent(now);
    let t = groups::load_since(db, l.day, Some(l.group_id)).await?;
    let Some(class) = t.class(l.group_id) else {
        return Ok(None);
    };
    let away = pause::Entity::find().filter(pause::Column::EnrollId.eq(e.id));
    let away = away.all(db).await?;
    let days = l.day.iter_days().skip(1).take(21);
    let mut coming = days
        .filter(|d| crate::family::inside(e, *d))
        .filter(|d| !away.iter().any(|p| (p.from_day..=p.to_day).contains(d)))
        .filter_map(|d| t.lesson(class, d))
        .filter(|s| (s.day, &s.start) > (day, &time));
    let next = coming.next();
    Ok(next.map(|s| format!("📌 Keyingi dars: {}, soat {}", long_day(s.day), s.start)))
}
/// Shu oydagi davomati, bir qator.
async fn this_month(
    db: &DatabaseConnection,
    l: &lesson::Model,
    e: &enroll::Model,
) -> Result<String, DbErr> {
    let first = l.day.with_day(1).unwrap_or(l.day);
    let marks = mark::Entity::find()
        .filter(mark::Column::EnrollId.eq(e.id))
        .filter(mark::Column::Day.between(first, l.day))
        .filter(mark::Column::Came.is_not_null())
        .all(db)
        .await?;
    let count = |c| marks.iter().filter(|m| m.came == Some(c)).count();
    let mut text = format!("📊 Shu oyda: {} marta keldi", count(Came::Keldi));
    for (came, word) in [(Came::Kechikdi, "kechikdi"), (Came::Kelmadi, "kelmadi")] {
        let n = count(came);
        if n > 0 {
            text += &format!(", {n} marta {word}");
        }
    }
    Ok(text)
}

enum Letter {
    /// Aytadigan gap qolmagan
    Nothing,
    /// Rasm hali guruhga yuklanmoqda
    Later,
    Ready {
        text: String,
        /// Vaqt o'tishi bilan o'zgaradigan qatorlar: shular uchun "Tuzatildi" yuborilmaydi
        extra: String,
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
        extra: String::new(),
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
    // Navbatda turganda raqam almashgan yoki o'quvchi arxivga tushgan bo'lishi mumkin.
    let Some(kid) = kid.filter(|k| {
        c.off_at.is_none()
            && k.archived_at.is_none()
            && reads(k, &c, kind)
            && crate::family::inside(&e, l.day)
    }) else {
        return Ok(Letter::Nothing);
    };
    let group = study_group::Entity::find_by_id(l.group_id).one(db).await?;
    let Some(group) = group else {
        return Ok(Letter::Nothing);
    };
    let slot = Slot {
        day: l.day,
        start: l.start.clone(),
        end: l.end.clone(),
        room_id: l.room_id,
    };
    let places = Places::load(db).await?;
    let place = places.card(&group.name, l.teacher_id, group.branch_id, &slot, false);
    let next = next_lesson(db, &l, &e, now).await?;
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
                    "{BOLD}🔄 {}: oldingi davomat xabari bekor qilindi\n\n{place}",
                    kid.name
                ),
            ));
        };
        let mut head = match came {
            Came::Keldi => format!("✅ {} darsga keldi", kid.name),
            Came::Kechikdi => format!("⏰ {} darsga kechikib keldi", kid.name),
            Came::Kelmadi => format!("❌ {} darsga kelmadi", kid.name),
        };
        head += &format!("\n\n{place}");
        if came == Came::Kelmadi && reason.is_empty() {
            let phone = settings::load_center(db).await?.phone;
            head += "\n\n❗️ Sababi bizga noma'lum. Iltimos, markazga aytib qo'ying";
            if !phone.is_empty() {
                head += &format!(": +998{phone}");
            }
        } else if came == Came::Kelmadi {
            head += &format!("\n\n💬 Sababi: {reason}");
        }
        let mut extra = format!("\n\n{}", this_month(db, &l, &e).await?);
        if let Some(next) = next {
            extra += &format!("\n{next}");
        }
        return Ok(Letter::Ready {
            text: format!("{BOLD}{head}"),
            extra,
            photos: vec![],
        });
    }
    let mut parts = vec![];
    if let Some(mark) = mark {
        if let Some(grade) = mark.grade {
            let word = match grade {
                5 => ", a'lo 🎉",
                4 => ", yaxshi 👏",
                3 => ", qoniqarli",
                2 => ", qoniqarsiz",
                _ => "",
            };
            parts.push(format!("⭐ Baho: {grade}{word}"));
        }
        if !mark.remark.is_empty() && is_parent(&kid, &c) {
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
                "{BOLD}🔄 {}: oldin yuborilgan baho va vazifa bekor qilindi\n\n{place}",
                kid.name
            ),
        ));
    }
    let graded = parts[0].starts_with('⭐');
    let head = if graded {
        format!("🎓 {}: darsdagi bahosi", kid.name)
    } else if l.homework.is_empty() && total == 0 {
        format!("💬 {}: o'qituvchi izohi", kid.name)
    } else {
        format!("📝 {}: uyga vazifa", kid.name)
    };
    Ok(Letter::Ready {
        text: format!("{BOLD}{head}\n\n{place}\n\n{}", parts.join("\n\n")),
        extra: next.map_or(String::new(), |n| format!("\n\n{n}")),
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
        let (text, extra, photos) = match compose(db, &m, now).await? {
            Letter::Ready {
                text,
                extra,
                photos,
            } => (text, extra, photos),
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
            text + &extra
        } else {
            format!("✏️ Tuzatildi\n\n{text}{extra}")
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
    let phones = kids.iter().flat_map(|s| [&s.phone, &s.parent_phone]);
    let chats = chat::Entity::find()
        .filter(chat::Column::Phone.is_in(phones.flatten()))
        .filter(chat::Column::OffAt.is_null())
        .all(db)
        .await?;
    let done = reminder::Entity::find()
        .filter(reminder::Column::Day.eq(day))
        .filter(reminder::Column::GroupId.is_in(ids()))
        .all(db)
        .await?;
    let places = Places::load(db).await?;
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
                own.any(|e| e.student_id == k.id) && reads(k, c, Kind::Dars)
            };
            let names: Vec<&str> = kids.iter().filter(here).map(|k| k.name.as_str()).collect();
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
            let mut text = format!(
                "{BOLD}🔔 Bugun soat {} da dars bor\n\n🎓 {}\n{}",
                slot.start,
                names.join(", "),
                places.card(&class.name, class.teacher_id, class.branch_id, slot, true)
            );
            if !task.is_empty() {
                text += &format!("\n\n📝 Uyga vazifani unutmang:\n{}", quote(&task));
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
    let mut n = 0u64;
    loop {
        tokio::time::sleep(Duration::from_secs(3)).await;
        n += 1;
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
        if result.is_ok() && n.is_multiple_of(20) {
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
        }
        bot::end_turn(&db, bot::PEOPLE_TURN, result).await;
    }
}
