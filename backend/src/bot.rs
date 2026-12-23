//! Telegram guruhi (dasturchi, rahbar va bot): hodisalar toifasi bo'yicha topic'larga boradi, vazifa rasmlari shu yerda saqlanadi.
//! Navbat alohida emas: tarix va kirishlar jadvalidan qayergacha yuborilgani eslab qolinadi, internet uzilsa keyin yetib boradi.
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{Arc, Mutex},
    time::Duration,
};

use chrono::{FixedOffset, TimeDelta, Utc};
use reqwest::{
    Client,
    multipart::{Form, Part},
};
use sea_orm::{
    ActiveValue::Set, Condition, QueryOrder, QuerySelect, entity::prelude::*, sea_query::OnConflict,
};
use serde_json::Value;

use crate::entity::{audit, bot_state, lesson, login, photo, staff, study_group};

const PEOPLE: Topic = Topic("odamlar", "🆕 Yangi odamlar");
const STUDY: Topic = Topic("oquv", "📚 O'quv ishlari");
const OFFICE: Topic = Topic("boshqaruv", "⚙️ Xodimlar va sozlamalar");
const LOGINS: Topic = Topic("kirish", "🔐 Kirishlar");
const PHOTOS: Topic = Topic("rasm", "🖼 Vazifa rasmlari");
const ERRORS: Topic = Topic("xato", "🚨 Xatolar");
const TOPICS: [Topic; 6] = [PEOPLE, STUDY, OFFICE, LOGINS, PHOTOS, ERRORS];

#[derive(Clone, Copy, PartialEq)]
struct Topic(&'static str, &'static str);
impl Topic {
    fn of(a: &audit::Model) -> Self {
        let starts = |list: &[&str]| list.iter().any(|x| a.what.starts_with(x));
        let person = starts(&["O'quvchi", "Xodim", "Rahbar"]);
        if starts(&["Kabinet", "Botga"]) || (a.kind == "add" && person) {
            PEOPLE
        } else if starts(&["O'quvchi", "Guruh", "Dars", "Jurnal", "Bayram", "Kurs"]) {
            STUDY
        } else {
            OFFICE
        }
    }
}

pub struct Bot {
    http: Client,
    api: String,
    token: String,
    group: Option<i64>,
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
        })
    }
    pub(crate) async fn call(&self, method: &str, form: Form) -> Result<Value, Fail> {
        let url = format!("{}/bot{}/{method}", self.api, self.token);
        let answer = self.http.post(url).multipart(form).send().await?;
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
            .text("text", text)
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
                .text("name", t.1);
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
        for t in [PEOPLE, STUDY, OFFICE] {
            self.actions(db, t, before).await?;
        }
        self.logins(db, before).await?;
        self.photos(db).await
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
        for a in rows.iter().filter(|a| Topic::of(a) == t) {
            let sign = match a.kind.as_str() {
                "add" => "➕",
                "archive" => "🗄",
                "restore" => "↩️",
                _ => "✏️",
            };
            let mut one = format!("{sign} {}\n", a.what);
            for change in serde_json::from_str::<Vec<String>>(&a.changes).unwrap_or_default() {
                one += &format!("    {change}\n");
            }
            one += &format!("    {}, {}", a.who, clock(a.at));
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
        let staff: BTreeMap<_, _> = staff::Entity::find()
            .filter(staff::Column::AccountId.is_in(ids))
            .all(db)
            .await?
            .into_iter()
            .map(|p| (p.account_id, p.name))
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
                    (true, _) => "⛔ Ko'p noto'g'ri urinish:",
                    (_, true) => "📱 Yangi qurilmadan kirdi:",
                    _ => "✅ Kirdi:",
                };
                let one = format!(
                    "{sign} {name}\n    {}, IP {}, {}",
                    device(&l.agent),
                    l.ip,
                    clock(l.at)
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
            let mut caption = p.who.clone();
            if let Some(l) = place {
                let group = study_group::Entity::find_by_id(l.group_id).one(db).await?;
                let group = group.map(|g| g.name).unwrap_or_default();
                caption = format!("{group}, {}\n{caption}", l.day.format("%d.%m.%Y"));
            }
            let part = Part::bytes(p.bytes).file_name("vazifa.jpg");
            let form = Form::new().text("caption", caption).part("photo", part);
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
        .format("%d.%m %H:%M")
        .to_string()
}
fn device(agent: &str) -> &'static str {
    let kinds = [
        ("iPhone", "iPhone"),
        ("iPad", "iPad"),
        ("Android", "Android"),
        ("Windows", "Windows"),
        ("Mac OS", "Mac"),
        ("Linux", "Linux"),
    ];
    let kind = kinds.iter().find(|(x, _)| agent.contains(x));
    kind.map_or("noma'lum qurilma", |x| x.1)
}

async fn get(db: &DatabaseConnection, key: &str) -> Result<Option<i64>, DbErr> {
    let row = bot_state::Entity::find_by_id(key.to_owned())
        .one(db)
        .await?;
    Ok(row.map(|r| r.value))
}
async fn put(db: &DatabaseConnection, key: &str, value: i64) -> Result<(), Fail> {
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
            60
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
    let lines = list.iter().map(|(what, n)| format!("{what} ({n} marta)"));
    let lines: Vec<String> = lines.collect();
    let mut text = Text::default();
    text.add(&lines.join("\n"));
    Some(format!("{}\n\nBatafsil: scripts/loglar.sh api", text.body))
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
    let mut n = 0u64;
    loop {
        tokio::time::sleep(Duration::from_secs(4)).await;
        n += 1;
        if n.is_multiple_of(15)
            && let Some(text) = troubles()
            && let Err(e) = bot.say(&db, ERRORS, text).await
        {
            tracing::warn!("guruhga xato xabari ketmadi: {e:?}");
        }
        if !matches!(take_turn(&db, GROUP_TURN).await, Ok(true)) {
            continue;
        }
        let result = bot.tick(&db, TimeDelta::seconds(10)).await;
        end_turn(&db, GROUP_TURN, result).await;
    }
}
