//! Telegram guruhi (dasturchi, rahbar va bot): hodisalar toifasi bo'yicha topic'larga boradi, vazifa rasmlari shu yerda saqlanadi.
//! Navbat alohida emas: tarix va kirishlar jadvalidan qayergacha yuborilgani eslab qolinadi, internet uzilsa keyin yetib boradi.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use chrono::{DateTime, Datelike, FixedOffset, TimeDelta, Utc};
use hmac::{Hmac, KeyInit, Mac};
use reqwest::{
    Client,
    multipart::{Form, Part},
};
use sea_orm::{
    ActiveValue::Set, Condition, QueryOrder, QuerySelect, entity::prelude::*, sea_query::OnConflict,
};
use serde_json::{Value, json};
use sha2::Sha256;

use crate::auth::TELEGRAM;
use crate::bell::Rest;
use crate::entity::{
    album, audit, bot_state, lesson, login, photo, role, shot, staff, study_group,
};
use crate::look::{BOLD, blue, html, key, quote};
use crate::timetable::tashkent;

// Kaliti, nomi va Telegram'ning tayyor animatsion ikoni (getForumTopicIconStickers).
const PEOPLE: Topic = Topic("odamlar", "Yangi odamlar", "5386435923204382258");
const STUDY: Topic = Topic("oquv", "O'quv ishlari", "5350481781306958339");
const MONEY: Topic = Topic("pul", "To'lovlar", "5350452584119279096");
const REPORT: Topic = Topic("hisobot", "Kunlik hisobot", "5350305691942788490");
const OFFICE: Topic = Topic("boshqaruv", "Xodimlar va sozlamalar", "5348227245599105972");
const LOGINS: Topic = Topic("kirish", "Kirishlar", "5418115271267197333");
const PHOTOS: Topic = Topic("rasm", "Vazifa rasmlari", "5310039132297242441");
const SHOTS: Topic = Topic("lavha", "Darsdan lavhalar", "5368653135101310687");
const ERRORS: Topic = Topic("xato", "Xatolar", "5377498341074542641");
const TOPICS: [Topic; 9] = [
    PEOPLE, STUDY, MONEY, REPORT, OFFICE, LOGINS, PHOTOS, SHOTS, ERRORS,
];

#[derive(Clone, Copy, PartialEq)]
struct Topic(&'static str, &'static str, &'static str);
/// Tarixdagi yozuvning guruhdagi ko'rinishi: qaysi topic, belgisi va sarlavhasi.
fn face(what: &str, kind: &str) -> (Topic, &'static str, String) {
    let head = what.split(": ").next().unwrap_or(what);
    let new = kind == "add";
    let sign = match kind {
        "add" => "➕",
        "archive" => "🗂",
        "restore" => "🔄",
        "erase" => "❌",
        _ => "✏️",
    };
    // Narsaning nomi bo'lsa, unga nima bo'lgani aytiladi. Qolganlari o'zi gap: "Kassa yopildi".
    let named = |name: &str| match kind {
        "add" => format!("Yangi {}", name.to_lowercase()),
        "archive" => format!("{name} arxivga solindi"),
        "restore" => format!("{name} arxivdan qaytarildi"),
        "erase" => format!("{name} butunlay o'chirildi"),
        _ => format!("{name} ma'lumoti o'zgardi"),
    };
    let person = if new { PEOPLE } else { STUDY };
    let (topic, sign) = match head {
        "O'quvchi" => (person, if new { "🎉" } else { sign }),
        "Lid" => (PEOPLE, if new { "📥" } else { sign }),
        "Guruh" => (STUDY, if new { "👥" } else { sign }),
        "Kurs" => (STUDY, if new { "📚" } else { sign }),
        "Bayram" => (STUDY, if new { "🏖" } else { sign }),
        "Xodim" => (
            if new { PEOPLE } else { OFFICE },
            if new { "💼" } else { sign },
        ),
        "Rol" | "Filial" | "Forma" | "Topshiriq" => (OFFICE, sign),
        _ => {
            let say = |t, sign, text: &str| (t, sign, text.to_owned());
            return match head {
                "To'lov" => say(MONEY, "💰", "To'lov qabul qilindi"),
                "Xarajat" => say(MONEY, "💸", "Xarajat yozildi"),
                "Chegirma" => say(MONEY, "🎁", "Chegirma berildi"),
                "Chegirma to'xtatildi" => say(MONEY, "⛔", head),
                "Kassa yopildi" => say(MONEY, "🔐", head),
                "To'lov qaytarildi" => say(MONEY, "📉", head),
                "To'lov bekor qilindi" | "Xarajat bekor qilindi" => say(MONEY, "❌", head),
                "O'qishi muzlatildi" => say(STUDY, "❄️", head),
                "Muzlatish tugatildi" => say(STUDY, "✅", head),
                "Dars ko'chirildi" => say(STUDY, "🔄", head),
                "Dars bekor qilindi" => say(STUDY, "❌", head),
                "Dars tiklandi" => say(STUDY, "✅", head),
                "Qo'shimcha dars" => say(STUDY, "📆", "Qo'shimcha dars qo'yildi"),
                "Jurnal tuzatildi" => say(STUDY, "✏️", head),
                "Xabar yuborildi" => say(STUDY, "📣", head),
                "Dars lavhalari yuborildi" => say(STUDY, "🖼", head),
                "Botga ulandi" => say(PEOPLE, "📱", head),
                _ if head.starts_with("Maosh") => say(MONEY, "💼", head),
                _ if head.starts_with("Kabinet") => say(PEOPLE, "🔐", head),
                _ if head.starts_with("Rahbar") => say(PEOPLE, "💼", head),
                _ if head.starts_with("O'quvchi") => say(person, "👥", head),
                _ if head.starts_with("Dars") => say(STUDY, sign, head),
                _ => say(OFFICE, sign, head),
            };
        }
    };
    (topic, sign, named(head))
}
/// O'zgarish qatorining belgisi, mazmuniga qarab.
fn fact(line: &str) -> String {
    let starts = |list: &[&str]| list.iter().any(|x| line.starts_with(x));
    let sign = if starts(&["Izoh", "Sababi"]) {
        "💬"
    } else if starts(&["O'qituvchi", "Mas'ul", "Roli"]) {
        "👤"
    } else if starts(&["Jadval", "Dars", "Oy:", "Sanasi"]) {
        "📆"
    } else if starts(&["Kurs", "«"]) || line.contains("» guruhi") {
        "📚"
    } else if starts(&["Filial"]) {
        "📍"
    } else if starts(&["Manba"]) {
        "📣"
    } else if starts(&["Forma"]) {
        "📝"
    } else if starts(&["Kam chiqdi", "Qarzi"]) {
        "❗️"
    } else if line.ends_with("qarzi qolmadi") {
        "✅"
    } else if line.contains(" so'm") || starts(&["Narxi"]) {
        "💰"
    } else {
        "▫️"
    };
    format!("{sign} {line}")
}

pub struct Bot {
    http: Client,
    api: String,
    token: String,
    pub(crate) group: Option<i64>,
    /// `/backup` so'rovi boradigan joy: `backup` konteyneri
    pub backup: String,
    /// Saytning tashqi manzili: tugmalar kabinetni shu yerdan ochadi
    pub site: Option<String>,
}
#[derive(Debug)]
pub enum Fail {
    /// Telegram shuncha soniya kutishni so'radi
    Wait(i64),
    Refused(String),
    Net(String),
}
impl From<DbErr> for Fail {
    fn from(e: DbErr) -> Self {
        Self::Net(e.to_string())
    }
}
impl From<reqwest::Error> for Fail {
    /// Manzilda token bor: jurnalga tushmasin.
    fn from(e: reqwest::Error) -> Self {
        Self::Net(e.without_url().to_string())
    }
}

impl Bot {
    pub fn new(api: &str, token: &str, group: Option<i64>) -> Result<Self, reqwest::Error> {
        let http = Client::builder().timeout(Duration::from_secs(20));
        Ok(Self {
            http: http.build()?,
            api: api.trim_end_matches('/').into(),
            token: token.into(),
            group,
            backup: "backup:9000".into(),
            site: None,
        })
    }
    /// Telegram ichida kabinetni ochadigan tugma.
    pub fn open(&self, text: &str, path: &str) -> Option<Value> {
        let url = format!("{}{path}", self.site.as_ref()?);
        Some({
            let mut open = blue(key('🏠', text));
            open["web_app"] = json!({"url": url});
            json!({"inline_keyboard": [[open]]})
        })
    }
    /// Kabinet Telegram ichida ochilganda beriladigan imzoli ma'lumot. To'g'ri bo'lsa, odamning Telegram raqami.
    /// Imzo faqat bot tokeni bilan yasaladi, bir soatdan keyin eskiradi.
    pub fn signed(&self, data: &str, now: DateTime<Utc>) -> Option<i64> {
        let sign = |key: &[u8]| Hmac::<Sha256>::new_from_slice(key).expect("har qanday uzunlik");
        let url = reqwest::Url::parse(&format!("https://t.me/?{data}")).ok()?;
        let mut fields: BTreeMap<_, _> = url.query_pairs().into_owned().collect();
        let given = fields.remove("hash")?;
        let given: Option<Vec<u8>> = (0..given.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(given.get(i..i + 2)?, 16).ok())
            .collect();
        let lines: Vec<_> = fields.iter().map(|(k, v)| format!("{k}={v}")).collect();
        let key = sign(b"WebAppData")
            .chain_update(&self.token)
            .finalize()
            .into_bytes();
        let own = sign(&key).chain_update(lines.join("\n"));
        own.verify_slice(&given?).ok()?;
        let age = now.timestamp() - fields.get("auth_date")?.parse::<i64>().ok()?;
        let user: Value = serde_json::from_str(fields.get("user")?).ok()?;
        user["id"].as_i64().filter(|_| (-300..3600).contains(&age))
    }
    pub(crate) async fn call(&self, method: &str, form: Form) -> Result<Value, Fail> {
        let url = format!("{}/bot{}/{method}", self.api, self.token);
        // 50 MB video 20 soniyada ulgurmaydi.
        let wait = if method == "sendVideo" { 600 } else { 20 };
        let ask = self.http.post(url).timeout(Duration::from_secs(wait));
        let answer = ask.multipart(form).send().await?;
        let mut v: Value = answer.json().await?;
        if v["ok"] == true {
            return Ok(v["result"].take());
        }
        if let Some(n) = v["parameters"]["retry_after"].as_i64() {
            return Err(Fail::Wait(n));
        }
        let why = v["description"].as_str().unwrap_or("sababi aytilmadi");
        Err(Fail::Refused(format!("{method}: {why}")))
    }
    /// Rasmning o'zi. Kichik nusxalarini Telegram yasaydi, bizda faqat file_id turadi.
    // ponytail: xotirada saqlanmaydi, brauzer bir kun eslab qoladi. Ko'p ochilsa, nginx keshiga qo'yiladi.
    pub async fn download(&self, file_id: &str) -> Result<Vec<u8>, Fail> {
        let form = Form::new().text("file_id", file_id.to_owned());
        let file = self.call("getFile", form).await?;
        let path = file["file_path"].as_str().unwrap_or_default();
        let url = format!("{}/file/bot{}/{path}", self.api, self.token);
        let answer = self.http.get(url).send().await?.error_for_status()?;
        Ok(answer.bytes().await?.to_vec())
    }
    fn key(&self, t: Topic) -> String {
        format!("topic:{}:{}", self.group.unwrap_or(0), t.0)
    }
    async fn send(
        &self,
        db: &DatabaseConnection,
        t: Topic,
        method: &str,
        form: Form,
    ) -> Result<Value, Fail> {
        let group = self.group.unwrap_or(0);
        let mut form = form.text("chat_id", group.to_string());
        // Baza ishlamayotgan bo'lsa, xato haqidagi xabar umumiy topic'ga boradi.
        if let Some(thread) = get(db, &self.key(t))
            .await
            .ok()
            .flatten()
            .filter(|n| *n > 0)
        {
            form = form.text("message_thread_id", thread.to_string());
        }
        let got = self.call(method, form).await;
        if matches!(&got, Err(Fail::Refused(why)) if why.contains("thread not found")) {
            // Topic guruhda o'chirilgan: keyingi safar yangisi ochiladi.
            bot_state::Entity::delete_by_id(self.key(t))
                .exec(db)
                .await?;
        }
        got
    }
    async fn say(&self, db: &DatabaseConnection, t: Topic, text: String) -> Result<(), Fail> {
        let form = Form::new()
            .text("text", html(&text))
            .text("parse_mode", "HTML")
            .text("link_preview_options", r#"{"is_disabled":true}"#);
        self.send(db, t, "sendMessage", form).await.map(|_| ())
    }

    /// Bir marta: yangi yozuvlar va rasmlar. `settled`: hali yozilayotgan tranzaksiya raqami o'tib ketmasligi uchun kutiladi.
    pub async fn tick(&self, db: &DatabaseConnection, settled: TimeDelta) -> Result<(), Fail> {
        for t in TOPICS {
            if get(db, &self.key(t)).await?.is_some() {
                continue;
            }
            let form = Form::new()
                .text("chat_id", self.group.unwrap_or(0).to_string())
                .text("name", t.1)
                .text("icon_custom_emoji_id", t.2);
            let thread = match self.call("createForumTopic", form).await {
                Ok(v) => v["message_thread_id"].as_i64().unwrap_or(0),
                // Guruhda topic yoqilmagan yoki botga ruxsat yo'q: umumiy oqimga yozadi, dastur qayta ishga tushganda yana urinadi.
                Err(Fail::Refused(why)) => {
                    tracing::warn!("topic ochilmadi: {why}");
                    0
                }
                Err(e) => return Err(e),
            };
            put(db, &self.key(t), thread).await?;
        }
        let before = Utc::now() - settled;
        for t in [PEOPLE, STUDY, MONEY, OFFICE] {
            self.actions(db, t, before).await?;
        }
        self.logins(db, before).await?;
        self.photos(db).await?;
        self.shots(db).await
    }
    /// Dars lavhasi: guruhga yuklanadi, file_id olingach bazadagi bo'laklari o'chiriladi.
    async fn shots(&self, db: &DatabaseConnection) -> Result<(), Fail> {
        let Some(x) = crate::shot::next(db).await? else {
            return Ok(());
        };
        // Katta fayl uzoq ketadi: ikkinchi nusxa navbatni olib, uni qayta yubormasin.
        put(db, GROUP_TURN, Utc::now().timestamp() + 700).await?;
        let mut caption = String::new();
        if let Some(a) = album::Entity::find_by_id(x.album_id).one(db).await? {
            let group = study_group::Entity::find_by_id(a.group_id).one(db).await?;
            let group = group.map(|g| g.name).unwrap_or_default();
            let place = format!("{group}, {}", a.day.format("%d.%m.%Y"));
            let who = format!("\n👤 O'qituvchi: {}", a.who);
            caption = crate::shot::caption("", &place, &who, "");
        }
        let form = Form::new()
            .text("caption", html(&caption))
            .text("parse_mode", "HTML");
        let file = crate::shot::whole(db, &x).await?;
        let (method, form) = if x.video {
            let mut form = form
                .part("video", file.file_name("dars.mp4").mime_str("video/mp4")?)
                .text("supports_streaming", "true");
            for (key, value) in [
                ("width", x.width),
                ("height", x.height),
                ("duration", x.secs),
            ] {
                if value > 0 {
                    form = form.text(key, value.to_string());
                }
            }
            if let Some(cover) = crate::shot::cover(db, &x).await? {
                form = form.part("thumbnail", Part::bytes(cover).file_name("muqova.jpg"));
            }
            ("sendVideo", form)
        } else {
            ("sendPhoto", form.part("photo", file.file_name("dars.jpg")))
        };
        let text = |v: &Value| v["file_id"].as_str().unwrap_or_default().to_owned();
        let mut why = "Telegram bu faylni qabul qilmadi, boshqasini tanlang";
        let (file_id, thumb_id) = match self.send(db, SHOTS, method, form).await {
            // GIF'ni albomga qo'shib bo'lmaydi.
            Ok(v) if v["animation"].is_object() => {
                why =
                    "Bu videoda ovoz yo'q, Telegram uni GIF deb qabul qildi. Ovozli video tanlang";
                Default::default()
            }
            Ok(v) if x.video => (text(&v["video"]), text(&v["video"]["thumbnail"])),
            Ok(v) => {
                let all = v["photo"].as_array().cloned().unwrap_or_default();
                let small = all.iter().find(|p| p["width"].as_i64() >= Some(300));
                let last = all.last().map(text).unwrap_or_default();
                (last.clone(), small.map_or(last, text))
            }
            // Bot yoki guruh sozlamasidagi xato: tuzatilguncha kutadi. Qolgani shu faylniki, navbatni to'smaydi.
            Err(Fail::Refused(e))
                if !["thread", "chat", "Unauthorized", "Forbidden", "rights"]
                    .iter()
                    .any(|w| e.contains(w)) =>
            {
                tracing::warn!(shot = x.id, "lavha guruhga ketmadi: {e}");
                Default::default()
            }
            Err(e) => return Err(e),
        };
        let mut done = shot::Entity::update_many().filter(shot::Column::Id.eq(x.id));
        done = if file_id.is_empty() {
            done.col_expr(shot::Column::Error, Expr::value(why))
        } else {
            done.col_expr(shot::Column::FileId, Expr::value(file_id))
                .col_expr(shot::Column::ThumbId, Expr::value(thumb_id))
        };
        done.exec(db).await?;
        Ok(crate::shot::drop_parts(db, x.id).await?)
    }

    /// Soat 21:00 dan keyin, kuniga bir marta.
    pub async fn report(&self, db: &DatabaseConnection, now: DateTime<Utc>) -> Result<(), Fail> {
        const DONE: &str = "hisobot";
        let (day, time) = tashkent(now);
        let today = i64::from(day.num_days_from_ce());
        if time.as_str() < "21:00" || get(db, DONE).await? == Some(today) {
            return Ok(());
        }
        if let Some(text) = crate::nudge::report(db, now).await? {
            self.say(db, REPORT, text).await?;
        }
        put(db, DONE, today).await
    }

    async fn actions(
        &self,
        db: &DatabaseConnection,
        t: Topic,
        before: DateTimeUtc,
    ) -> Result<(), Fail> {
        let key = format!("audit:{}", t.0);
        let Some(from) = get(db, &key).await? else {
            // Birinchi marta: eski tarix guruhga to'kilmaydi.
            let last = audit::Entity::find().order_by_desc(audit::Column::Id);
            let last = last.one(db).await?.map_or(0, |a| a.id);
            return put(db, &key, last).await;
        };
        let rows = audit::Entity::find()
            .filter(audit::Column::Id.gt(from))
            .filter(audit::Column::At.lte(before))
            .order_by_asc(audit::Column::Id)
            .limit(100)
            .all(db)
            .await?;
        let Some(mut last) = rows.last().map(|a| a.id) else {
            return Ok(());
        };
        let mut text = Text::default();
        for a in rows.iter().filter(|a| face(&a.what, &a.kind).0 == t) {
            let (_, sign, title) = face(&a.what, &a.kind);
            let mut one = format!("{BOLD}{sign} {title}\n");
            if let Some((_, name)) = a.what.split_once(": ") {
                one += &format!("{BOLD}{name}\n");
            }
            // Kim qancha olishi guruhga yozilmaydi, faqat saytda ko'rinadi.
            let lines = if a.what.starts_with("Maosh") {
                "[]"
            } else {
                &a.changes
            };
            for change in serde_json::from_str::<Vec<String>>(lines).unwrap_or_default() {
                // Ota-onalarga yozilgan xabarning o'zi iqtibos bo'lib turadi.
                one += &if a.what.starts_with("Xabar yuborildi") {
                    format!("{}\n", quote(&change))
                } else {
                    format!("{}\n", fact(&change))
                };
            }
            // Odam o'zi qilgani (ariza, botga ulanish) xodim nomisiz chiqadi.
            if a.who != "Server" {
                one += &format!("👤 Kiritdi: {}\n", a.who);
            }
            one += &format!("⏰ {}", clock(a.at));
            if !text.add(&one) {
                break;
            }
            last = a.id;
        }
        // Sig'magani keyingi xabarda ketadi.
        if !text.full {
            last = rows.last().map_or(last, |a| a.id);
        }
        if !text.body.is_empty() {
            self.say(db, t, text.body).await?;
        }
        put(db, &key, last).await
    }

    async fn logins(&self, db: &DatabaseConnection, before: DateTimeUtc) -> Result<(), Fail> {
        let key = "login";
        let Some(from) = get(db, key).await? else {
            let last = login::Entity::find().order_by_desc(login::Column::Id);
            let last = last.one(db).await?.map_or(0, |l| l.id);
            return put(db, key, last).await;
        };
        let rows = login::Entity::find()
            .filter(login::Column::Id.gt(from))
            .filter(login::Column::At.lte(before))
            .order_by_asc(login::Column::Id)
            .limit(500)
            .all(db)
            .await?;
        let Some(end) = rows.last().map(|l| l.id) else {
            return Ok(());
        };
        let ids = rows.iter().filter_map(|l| l.account_id);
        let roles = role::Entity::find().all(db).await?;
        let role = |id: i64| roles.iter().find(|r| r.id == id).map_or("", |r| &r.name);
        let staff: BTreeMap<_, _> = staff::Entity::find()
            .filter(staff::Column::AccountId.is_in(ids))
            .all(db)
            .await?
            .into_iter()
            .map(|p| (p.account_id, format!("{} ({})", role(p.role_id), p.name)))
            .collect();
        let family = crate::family::names(db, rows.iter().map(|l| l.phone.as_str())).await?;
        let (mut text, mut last, mut seen) = (Text::default(), end, BTreeSet::new());
        let mut previous = from;
        for l in &rows {
            // Bitta noto'g'ri parol xabar emas. Urinishlar tugagani xabar, lekin har biri alohida emas.
            let blocked = l.how == "cheklov";
            if l.ok || (blocked && seen.insert((&l.phone, &l.ip))) {
                let name = l.account_id.and_then(|id| staff.get(&id));
                let name = name.or_else(|| family.get(&l.phone)).cloned();
                // Raqamning o'zi guruhga chiqmaydi, u saytdagi "Kirishlar"da ko'rinadi.
                let name = name.unwrap_or_else(|| "Noma'lum raqam".into());
                let sign = match (blocked, l.new_device) {
                    (true, _) => "⛔ Parol ko'p marta noto'g'ri yozildi",
                    (_, true) => "⚠️ Yangi qurilmadan kirildi",
                    _ => "✅ Tizimga kirildi",
                };
                let how = match (blocked, l.how == TELEGRAM) {
                    (true, _) => "Kirish vaqtincha to'xtatildi",
                    (_, true) => "Telegram orqali, parolsiz",
                    _ => "Telefon raqam va parol bilan",
                };
                let one = format!(
                    "{BOLD}{sign}\n👤 {name}\n🔐 {how}\n💻 {}\n🌐 IP {}\n⏰ {}\n{}",
                    device(&l.agent),
                    l.ip,
                    clock(l.at),
                    quote(&l.agent)
                );
                if !text.add(&one) {
                    last = previous;
                    break;
                }
            }
            previous = l.id;
        }
        if !text.body.is_empty() {
            self.say(db, LOGINS, text.body).await?;
        }
        put(db, key, last).await
    }

    /// Bazada vaqtincha turgan rasm guruhga yuklanadi, keyin bazada faqat file_id qoladi.
    async fn photos(&self, db: &DatabaseConnection) -> Result<(), Fail> {
        let rows = photo::Entity::find()
            .filter(photo::Column::FileId.is_null())
            .order_by_asc(photo::Column::Id)
            .limit(3)
            .all(db)
            .await?;
        for p in rows {
            let place = lesson::Entity::find_by_id(p.lesson_id).one(db).await?;
            let mut caption = format!("👤 {}", p.who);
            if let Some(l) = place {
                let group = study_group::Entity::find_by_id(l.group_id).one(db).await?;
                let group = group.map(|g| g.name).unwrap_or_default();
                let day = l.day.format("%d.%m.%Y");
                caption = format!("{BOLD}📝 Uyga vazifa\n\n📚 {group}\n📆 {day}\n{caption}");
            }
            let part = Part::bytes(p.bytes).file_name("vazifa.jpg");
            let form = Form::new()
                .text("caption", html(&caption))
                .text("parse_mode", "HTML")
                .part("photo", part);
            let file_id = match self.send(db, PHOTOS, "sendPhoto", form).await {
                // Oxirgisi eng kattasi.
                Ok(v) => v["photo"].as_array().and_then(|x| x.last()).map(|x| {
                    let id = x["file_id"].as_str().unwrap_or_default();
                    id.to_owned()
                }),
                // Telegram aynan shu rasmni olmadi: bazada qoladi, navbatni to'smaydi.
                Err(Fail::Refused(why)) if why.contains("PHOTO") || why.contains("IMAGE") => {
                    tracing::warn!(photo = p.id, "rasm guruhga ketmadi: {why}");
                    None
                }
                Err(e) => return Err(e),
            };
            let file_id = file_id.unwrap_or_default();
            let mut done = photo::Entity::update_many().filter(photo::Column::Id.eq(p.id));
            if !file_id.is_empty() {
                done = done.col_expr(photo::Column::Bytes, Expr::value(Vec::<u8>::new()));
            }
            done.col_expr(photo::Column::FileId, Expr::value(file_id))
                .exec(db)
                .await?;
        }
        Ok(())
    }
}

/// Bitta xabarga sig'gancha yig'adi: Telegram chegarasi 4096 belgi.
#[derive(Default)]
struct Text {
    body: String,
    full: bool,
}
impl Text {
    fn add(&mut self, one: &str) -> bool {
        let one: String = one.chars().take(1500).collect();
        let size = |s: &str| s.encode_utf16().count();
        if size(&self.body) + size(&one) > 4000 {
            self.full = true;
            return false;
        }
        if !self.body.is_empty() {
            self.body += "\n\n";
        }
        self.body += &one;
        true
    }
}
fn clock(at: DateTimeUtc) -> String {
    let tashkent = FixedOffset::east_opt(5 * 3600).expect("UTC+5");
    at.with_timezone(&tashkent)
        .format("%d.%m.%Y %H:%M")
        .to_string()
}
fn device(agent: &str) -> String {
    let kinds = [
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Windows", "Windows"),
        ("Mac OS", "Mac"),
        ("Linux", "Linux"),
    ];
    // Tartibi muhim: Edge va Opera o'zini Chrome deb ham ataydi, Chrome esa Safari deb.
    let browsers = [
        ("Edg", "Edge"),
        ("OPR/", "Opera"),
        ("YaBrowser", "Yandex"),
        ("Firefox", "Firefox"),
        ("Chrome", "Chrome"),
        ("CriOS", "Chrome"),
        ("Safari", "Safari"),
    ];
    let find = |list: &[(&str, &'static str)]| {
        let found = list.iter().find(|(x, _)| agent.contains(x));
        found.map(|x| x.1)
    };
    let kind = find(&kinds).unwrap_or("Noma'lum qurilma");
    find(&browsers).map_or(kind.into(), |b| format!("{kind}, {b}"))
}

pub(crate) async fn get(db: &DatabaseConnection, key: &str) -> Result<Option<i64>, DbErr> {
    let row = bot_state::Entity::find_by_id(key.to_owned())
        .one(db)
        .await?;
    Ok(row.map(|r| r.value))
}
pub(crate) async fn put(db: &DatabaseConnection, key: &str, value: i64) -> Result<(), Fail> {
    let row = bot_state::ActiveModel {
        key: Set(key.into()),
        value: Set(value),
    };
    let same = OnConflict::column(bot_state::Column::Key)
        .update_column(bot_state::Column::Value)
        .to_owned();
    bot_state::Entity::insert(row)
        .on_conflict(same)
        .exec_without_returning(db)
        .await?;
    Ok(())
}
pub const GROUP_TURN: &str = "navbatchi";
pub const PEOPLE_TURN: &str = "xabarchi";
/// Bir nechta nusxadan faqat bittasi yuboradi. Navbatchi o'chib qolsa, 2 daqiqadan keyin boshqasi oladi.
pub async fn take_turn(db: &DatabaseConnection, turn: &str) -> Result<bool, DbErr> {
    let now = Utc::now().timestamp();
    let got = bot_state::Entity::update_many()
        .col_expr(bot_state::Column::Value, Expr::value(now + 120))
        .filter(bot_state::Column::Key.eq(turn))
        .filter(bot_state::Column::Value.lte(now))
        .exec(db)
        .await?;
    Ok(got.rows_affected == 1)
}
/// Navbatni bo'shatadi. Xato bo'lsa, birozdan keyin yana uriniladi.
pub(crate) async fn end_turn(db: &DatabaseConnection, turn: &str, result: Result<(), Fail>) {
    let pause = match result {
        Ok(()) => 0,
        Err(Fail::Wait(n)) => n,
        Err(e) => {
            tracing::warn!("{turn} yubora olmadi: {e:?}");
            // Aloqa bir lahza uzilgani navbatni bir daqiqa ushlab turmasin.
            if matches!(e, Fail::Net(_)) { 10 } else { 60 }
        }
    };
    let _ = put(db, turn, Utc::now().timestamp() + pause).await;
}

// --- server xatolari ---
static TROUBLE: Mutex<BTreeMap<String, u32>> = Mutex::new(BTreeMap::new());
/// Xato xabari guruhga ketadi. Baza xatosining matni emas: unda raqam va ism bo'lishi mumkin.
pub fn trouble(what: String) {
    if let Ok(mut list) = TROUBLE.lock()
        && (list.len() < 30 || list.contains_key(&what))
    {
        *list.entry(what).or_default() += 1;
    }
}
fn troubles() -> Option<String> {
    let list = std::mem::take(&mut *TROUBLE.lock().ok()?);
    if list.is_empty() {
        return None;
    }
    let lines = list
        .iter()
        .map(|(what, n)| format!("⛔ {what} ({n} marta)"));
    let lines: Vec<String> = lines.collect();
    let mut text = Text::default();
    text.add(&lines.join("\n"));
    Some(format!(
        "{BOLD}⚠️ Serverda xato chiqdi\n\n{}\n\n🔎 Batafsil: scripts/loglar.sh api",
        text.body
    ))
}

/// Daqiqada bir marta qilinadigan ishlar uchun: bo'sh turgan ishchi ham daqiqada bir uyg'onadi, shuning uchun sal qisqaroq.
pub(crate) const MINUTE: Duration = Duration::from_secs(55);
/// Guruhga yuklanishini kutayotgan rasm yoki video bo'lsa, hozir.
pub async fn uploads(db: &DatabaseConnection) -> Result<Option<DateTimeUtc>, DbErr> {
    let photo = photo::Entity::find().filter(photo::Column::FileId.is_null());
    let some = photo.count(db).await? > 0 || crate::shot::next(db).await?.is_some();
    Ok(some.then(Utc::now))
}
/// Dastur bilan birga ishlaydi. Guruh kiritilmagan bo'lsa, hech narsa qilmaydi.
pub async fn run(db: DatabaseConnection, bot: Arc<Bot>) {
    if bot.group.is_none() {
        return;
    }
    // Oldin ochilmagan topic'larga yana bir urinish.
    let missed = Condition::all()
        .add(bot_state::Column::Key.starts_with("topic:"))
        .add(bot_state::Column::Value.eq(0));
    let _ = bot_state::Entity::delete_many()
        .filter(missed)
        .exec(&db)
        .await;
    let mut rest = Rest::new(Duration::from_secs(4));
    let mut told = Instant::now();
    loop {
        let next = if rest.is_awake() {
            None
        } else {
            uploads(&db).await.unwrap_or_default()
        };
        rest.wait(next).await;
        if told.elapsed() >= MINUTE
            && let Some(text) = troubles()
            && let Err(e) = bot.say(&db, ERRORS, text).await
        {
            tracing::warn!("guruhga xato xabari ketmadi: {e:?}");
        }
        if told.elapsed() >= MINUTE {
            told = Instant::now();
        }
        if !matches!(take_turn(&db, GROUP_TURN).await, Ok(true)) {
            continue;
        }
        let mut result = bot.tick(&db, TimeDelta::seconds(10)).await;
        if result.is_ok() {
            result = bot.report(&db, Utc::now()).await;
        }
        end_turn(&db, GROUP_TURN, result).await;
    }
}

/// Tarixdagi har xil yozuv o'z topic'iga borishi kerak: matni o'zgarsa, shu yerda bilinadi.
#[test]
fn every_event_has_its_topic() {
    let of = |what: &str, kind: &str| {
        let (t, _, title) = face(&format!("{what}: Ali"), kind);
        (t.0, title)
    };
    for (what, kind, topic) in [
        ("O'quvchi", "add", PEOPLE),
        ("O'quvchi", "edit", STUDY),
        ("O'quvchi", "archive", STUDY),
        ("Lid", "add", PEOPLE),
        ("Lid", "edit", PEOPLE),
        ("Botga ulandi", "add", PEOPLE),
        ("Kabinet paroli berildi", "edit", PEOPLE),
        ("Kabinetga birinchi marta kirdi", "edit", PEOPLE),
        ("Xodim", "add", PEOPLE),
        ("Xodim", "edit", OFFICE),
        ("Rahbar serverdan qo'yildi", "add", PEOPLE),
        ("Guruh", "edit", STUDY),
        ("Kurs", "add", STUDY),
        ("Bayram", "archive", STUDY),
        ("O'qishi muzlatildi", "edit", STUDY),
        ("Muzlatish tugatildi", "edit", STUDY),
        ("Dars ko'chirildi", "edit", STUDY),
        ("Dars bekor qilindi", "edit", STUDY),
        ("Dars tiklandi", "edit", STUDY),
        ("Qo'shimcha dars", "add", STUDY),
        ("Dars lavhalari yuborildi", "add", STUDY),
        ("Jurnal tuzatildi", "edit", STUDY),
        ("Xabar yuborildi", "add", STUDY),
        ("To'lov", "add", MONEY),
        ("To'lov qaytarildi", "add", MONEY),
        ("To'lov bekor qilindi", "edit", MONEY),
        ("Chegirma", "add", MONEY),
        ("Chegirma to'xtatildi", "edit", MONEY),
        ("Xarajat", "add", MONEY),
        ("Xarajat bekor qilindi", "edit", MONEY),
        ("Kassa yopildi", "add", MONEY),
        ("Maosh berildi", "add", MONEY),
        ("Maosh stavkasi", "edit", MONEY),
        ("Rol", "add", OFFICE),
        ("Filial", "edit", OFFICE),
        ("Forma", "add", OFFICE),
        ("Parol almashtirildi", "edit", OFFICE),
        ("Tizimdan chiqarildi", "edit", OFFICE),
    ] {
        assert_eq!(of(what, kind).0, topic.0, "{what} {kind}");
    }
    let whole = |what: &str, kind: &str| face(what, kind).0.0;
    assert_eq!(whole("To'lov kuni", "edit"), OFFICE.0);
    assert_eq!(
        whole("Dars qoldirganlar ro'yxati sozlandi", "edit"),
        STUDY.0
    );
    assert_eq!(whole("O'quvchilar Excel'dan ko'chirildi", "add"), PEOPLE.0);
    assert_eq!(of("Lid", "add").1, "Yangi lid");
    assert_eq!(of("Guruh", "archive").1, "Guruh arxivga solindi");
    assert_eq!(of("Xodim", "erase").1, "Xodim butunlay o'chirildi");
}
/// Ochiq qo'llanmadagi namuna, haqiqiy bot emas: docs.telegram-mini-apps.com/platform/init-data
#[test]
fn telegram_signature() {
    let token = concat!("5768337691", ":", "AAH5YkoiEuPk8-FZa32hStHTqXiLPtAEhx8");
    let data = "query_id=AAHdF6IQAAAAAN0XohDhrOrc&user=%7B%22id%22%3A279058397%2C%22first_name%22%3A%22Vladislav%22%2C%22last_name%22%3A%22Kibenko%22%2C%22username%22%3A%22vdkfrost%22%2C%22language_code%22%3A%22ru%22%2C%22is_premium%22%3Atrue%7D&auth_date=1662771648&hash=c501b71e775f74ce10e377dea85a7ea24ecd640b223ea86dfe453e0eaed2e2b2";
    let bot = Bot::new("", token, None).unwrap();
    let at = |n: i64| DateTime::from_timestamp(1_662_771_648 + n, 0).unwrap();
    assert_eq!(bot.signed(data, at(60)), Some(279_058_397));
    assert_eq!(bot.signed(data, at(3601)), None);
    assert_eq!(
        bot.signed(&data.replace("279058397", "279058398"), at(60)),
        None
    );
    assert_eq!(bot.signed(&data.replace("c501", "c50"), at(60)), None);
    assert_eq!(bot.signed("salom", at(60)), None);
    let other = Bot::new("", "1:boshqa", None).unwrap();
    assert_eq!(other.signed(data, at(60)), None);
}
