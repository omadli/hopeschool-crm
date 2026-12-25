//! Kirish, sessiya va ruxsat. JWT emas: xodim ketsa yoki telefon yo'qolsa, kirish shu zahoti yopiladi.
use std::{collections::BTreeMap, net::SocketAddr, sync::LazyLock};

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    Json,
    extract::{ConnectInfo, FromRequestParts, Path, Request, State},
    http::{HeaderMap, HeaderValue, Method, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use chrono::{DateTime, Duration, Utc};
use sea_orm::{
    ActiveValue::Set, DatabaseConnection, ExprTrait, FromQueryResult, Iterable, QueryOrder,
    QuerySelect, TransactionTrait, entity::prelude::*, sea_query::OnConflict,
};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::sync::Semaphore;
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, audit,
    entity::{account, chat, login, role, session, staff},
    family,
};

// --- ruxsatlar ---
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Area {
    Lidlar,
    Marketing,
    Davomat,
    Oquvchilar,
    Guruhlar,
    Oqituvchilar,
    Tolovlar,
    Kassa,
    Moliya,
    Xabarlar,
    Sozlamalar,
    Tarix,
    Telefon,
    Maosh,
    Kochir,
    Chegirma,
    Muzlat,
    Arxiv,
    Excel,
    Topshir,
}
/// 0 yo'q, 1 ko'radi, 2 o'zgartiradi.
pub type Can = BTreeMap<Area, u8>;

/// Notanish kalit tashlab ketiladi: deploy paytida eski kod yangi ruxsatni ko'rishi mumkin.
pub fn parse_can(json: &str) -> Can {
    serde_json::from_str::<BTreeMap<String, u8>>(json)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, v)| Some((serde_json::from_value(k.into()).ok()?, v)))
        .collect()
}

/// Kirgan xodim. `guard` har so'rovda bazadan o'qiydi, shuning uchun rol o'zgarishi darrov ishlaydi.
#[derive(Clone, Debug)]
pub struct Me {
    pub staff_id: i64,
    pub account_id: i64,
    pub session_id: i64,
    pub name: String,
    pub phone: String,
    pub role: role::Model,
    pub can: Can,
    pub branch_id: Option<i64>,
    pub must_change: bool,
    pub shares: bool,
}
impl Me {
    pub fn is_owner(&self) -> bool {
        self.role.key.as_deref() == Some("owner")
    }
    pub fn can(&self, area: Area, level: u8) -> bool {
        self.is_owner() || self.can.get(&area).is_some_and(|v| *v >= level)
    }
    pub fn need(&self, area: Area, level: u8) -> Result<(), ApiError> {
        self.can(area, level)
            .then_some(())
            .ok_or(ApiError::Forbidden)
    }
    /// O'qituvchi faqat o'z guruhlarini ko'radi.
    pub fn is_teacher(&self) -> bool {
        self.role.key.as_deref() == Some("teacher")
    }
    /// Lavhalarni ota-onalarga yuborish: o'qituvchiga alohida beriladi, boshqalarda "Xabar yuborish" bilan birga.
    pub fn can_share(&self) -> bool {
        if self.is_teacher() {
            self.shares
        } else {
            self.can(Area::Xabarlar, 1)
        }
    }
    pub fn owner(&self) -> Result<(), ApiError> {
        self.is_owner().then_some(()).ok_or(ApiError::Forbidden)
    }
    /// Butun markazga tegishli bo'lim: bitta filial xodimiga yopiq.
    pub fn everywhere(&self, area: Area, level: u8) -> Result<(), ApiError> {
        (self.can(area, level) && self.branch_id.is_none())
            .then_some(())
            .ok_or(ApiError::Forbidden)
    }
}
impl<S: Send + Sync> FromRequestParts<S> for Me {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        parts
            .extensions
            .get::<Me>()
            .cloned()
            .ok_or(ApiError::Unauthorized)
    }
}

/// Kirgan odam: xodim, ota-ona yoki o'quvchi. Bitta akkaunt ham xodim, ham ota-ona bo'lishi mumkin.
#[derive(Clone)]
pub struct Signed {
    pub account_id: i64,
    pub session_id: i64,
    pub phone: String,
    pub must_change: bool,
    /// Paroli bor. Faqat bot orqali kiradigan ota-onada yo'q
    pub password: bool,
    pub me: Option<Me>,
    pub kids: Vec<family::Kid>,
}
impl Signed {
    fn name(&self) -> String {
        match (&self.me, self.kids.first()) {
            (Some(me), _) => me.name.clone(),
            (None, Some(k)) if !k.parent => k.name.clone(),
            (None, Some(k)) if !k.parent_name.is_empty() => k.parent_name.clone(),
            _ => "Ota-ona".into(),
        }
    }
}
impl<S: Send + Sync> FromRequestParts<S> for Signed {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        let who = parts.extensions.get::<Signed>().cloned();
        who.ok_or(ApiError::Unauthorized)
    }
}

// --- parol ---
/// Bir vaqtda ko'pi bilan 4 ta hisob: har biri 19 MB xotira oladi.
static HASHING: Semaphore = Semaphore::const_new(4);
/// Raqam topilmasa ham shuncha vaqt ketadi, bor-yo'qligi vaqtidan bilinmaydi.
static NOBODY: LazyLock<String> = LazyLock::new(|| hash_now("hech kim"));

fn hash_now(password: &str) -> String {
    Argon2::default()
        .hash_password(password.as_bytes())
        .expect("argon2")
        .to_string()
}
pub async fn hash(password: String) -> String {
    let _turn = HASHING.acquire().await.expect("yopilmaydi");
    tokio::task::spawn_blocking(move || hash_now(&password))
        .await
        .expect("argon2")
}
async fn verify(password: String, stored: Option<String>) -> bool {
    let _turn = HASHING.acquire().await.expect("yopilmaydi");
    tokio::task::spawn_blocking(move || {
        let known = stored.is_some();
        let text = stored.unwrap_or_else(|| NOBODY.clone());
        PasswordHash::new(&text).is_ok_and(|h| {
            Argon2::default()
                .verify_password(password.as_bytes(), &h)
                .is_ok()
        }) && known
    })
    .await
    .expect("argon2")
}
pub fn check_password(password: &str) -> Result<(), ApiError> {
    match password.chars().count() {
        0..8 => Err(ApiError::Invalid("Parol kamida 8 belgi bo'lsin")),
        129.. => Err(ApiError::Invalid("Parol juda uzun")),
        _ => Ok(()),
    }
}

/// "+998 90 123-45-67" → "901234567"
pub fn parse_phone(text: &str) -> Result<String, ApiError> {
    let digits: String = text.chars().filter(char::is_ascii_digit).collect();
    let short = match digits.len() {
        12 => digits.strip_prefix("998").map(str::to_owned),
        9 => Some(digits),
        _ => None,
    };
    short.ok_or(ApiError::Invalid("Raqamni to'liq yozing"))
}

// --- sessiya ---
// __Host-: faqat HTTPS, faqat shu domen, qo'shni saytlar ustiga yoza olmaydi.
const COOKIE: &str = "__Host-sid";
const DAYS: i64 = 30;

fn digest(token: &str) -> String {
    Sha256::digest(token.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}
fn token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .find_map(|c| c.trim().strip_prefix(COOKIE)?.strip_prefix('='))
}
fn cookie(token: &str, seconds: i64) -> HeaderValue {
    HeaderValue::from_str(&format!(
        "{COOKIE}={token}; Path=/; Max-Age={seconds}; HttpOnly; Secure; SameSite=Lax"
    ))
    .expect("hex belgilar")
}

/// Akkauntning ochiq kirishlarini yopadi, `keep` dan boshqa.
pub async fn end_sessions<C: ConnectionTrait>(
    db: &C,
    account_id: i64,
    keep: Option<i64>,
) -> Result<(), DbErr> {
    session::Entity::update_many()
        .col_expr(session::Column::EndedAt, Expr::value(Utc::now()))
        .filter(session::Column::AccountId.eq(account_id))
        .filter(session::Column::EndedAt.is_null())
        .filter(session::Column::Id.ne(keep.unwrap_or(0)))
        .exec(db)
        .await?;
    Ok(())
}

/// Sessiya egasi. `kids` bu yerda o'qilmaydi.
async fn load(db: &DatabaseConnection, token: &str) -> Result<Option<Signed>, DbErr> {
    #[derive(FromQueryResult)]
    struct Row {
        session_id: i64,
        seen_at: DateTime<Utc>,
        account_id: i64,
        phone: String,
        must_change: bool,
        password_hash: Option<String>,
        how: String,
        staff_id: Option<i64>,
        staff_name: Option<String>,
        branch_id: Option<i64>,
        shares: Option<bool>,
        #[sea_orm(nested)]
        role: Option<role::Model>,
    }
    let now = Utc::now();
    // Har so'rovda ishlaydi, shuning uchun to'rt jadval bitta murojaatda o'qiladi.
    let mut query = session::Entity::find()
        .select_only()
        .column_as(session::Column::Id, "session_id")
        .column(session::Column::SeenAt)
        .column(session::Column::AccountId)
        .columns([
            account::Column::Phone,
            account::Column::MustChange,
            account::Column::PasswordHash,
        ])
        .column(login::Column::How)
        .column_as(staff::Column::Id, "staff_id")
        .column_as(staff::Column::Name, "staff_name")
        .column(staff::Column::BranchId)
        .column(staff::Column::Shares)
        .columns(role::Column::iter())
        .filter(session::Column::TokenHash.eq(digest(token)))
        .filter(session::Column::EndedAt.is_null())
        .filter(session::Column::ExpiresAt.gt(now));
    let owner = Expr::col((session::Entity, session::Column::AccountId));
    QuerySelect::query(&mut query)
        .inner_join(
            account::Entity,
            owner.clone().equals((account::Entity, account::Column::Id)),
        )
        .inner_join(
            login::Entity,
            Expr::col((session::Entity, session::Column::LoginId))
                .equals((login::Entity, login::Column::Id)),
        )
        .left_join(
            staff::Entity,
            owner
                .equals((staff::Entity, staff::Column::AccountId))
                .and(Expr::col((staff::Entity, staff::Column::ArchivedAt)).is_null()),
        )
        .left_join(
            role::Entity,
            Expr::col((staff::Entity, staff::Column::RoleId))
                .equals((role::Entity, role::Column::Id)),
        );
    let Some(row) = query.into_model::<Row>().one(db).await? else {
        return Ok(None);
    };
    // Har so'rovda yozmaslik uchun 5 daqiqada bir marta uzaytiriladi.
    if now - row.seen_at > Duration::minutes(5) {
        session::Entity::update_many()
            .col_expr(session::Column::SeenAt, Expr::value(now))
            .col_expr(
                session::Column::ExpiresAt,
                Expr::value(now + Duration::days(DAYS)),
            )
            .filter(session::Column::Id.eq(row.session_id))
            .exec(db)
            .await?;
    }
    // Telegram orqali kirgan odam vaqtinchalik parolni bilmaydi ham. Parol bilan kirsa, almashtiradi.
    let must_change = row.must_change && row.how != TELEGRAM;
    let staff = row.staff_id.zip(row.staff_name).zip(row.role);
    Ok(Some(Signed {
        me: staff.map(|((staff_id, name), role)| Me {
            staff_id,
            account_id: row.account_id,
            session_id: row.session_id,
            name,
            phone: row.phone.clone(),
            can: parse_can(&role.can),
            role,
            branch_id: row.branch_id,
            must_change,
            shares: row.shares.unwrap_or(false),
        }),
        account_id: row.account_id,
        session_id: row.session_id,
        phone: row.phone,
        must_change,
        password: row.password_hash.is_some(),
        kids: vec![],
    }))
}
async fn signed(s: &AppState, headers: &HeaderMap, path: &str) -> Result<Signed, ApiError> {
    let who = match token(headers) {
        Some(t) => load(&s.db, t).await?,
        None => None,
    }
    .ok_or(ApiError::Unauthorized)?;
    // Vaqtinchalik parol bilan faqat uni almashtirish mumkin.
    let open = ["/api/me", "/api/me/password", "/api/logout"];
    if who.must_change && !open.contains(&path) {
        return Err(ApiError::Forbidden);
    }
    Ok(who)
}

/// Xodimlar uchun. Ochiq ro'yxatda yo'q har bir manzil shu yerdan o'tadi, ota-ona o'ta olmaydi.
pub async fn guard(
    State(s): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let me = signed(&s, req.headers(), req.uri().path()).await?.me;
    let me = me.ok_or(ApiError::Forbidden)?;
    req.extensions_mut().insert(me);
    Ok(next.run(req).await)
}
/// Kirgan har kim uchun: o'z akkaunti va farzandlari. Xodim ham emas, farzandi ham yo'q odam kirmagan hisoblanadi.
pub async fn guard_any(
    State(s): State<AppState>,
    mut req: Request,
    next: Next,
) -> Result<Response, ApiError> {
    let mut who = signed(&s, req.headers(), req.uri().path()).await?;
    who.kids = family::kids(&s.db, &who.phone).await?;
    if who.me.is_none() && who.kids.is_empty() {
        return Err(ApiError::Unauthorized);
    }
    req.extensions_mut().insert(who);
    Ok(next.run(req).await)
}

/// CSRF: boshqa saytdan yuborilgan o'zgartirish rad etiladi.
pub async fn same_site(req: Request, next: Next) -> Result<Response, ApiError> {
    if !is_ours(req.method(), req.headers()) {
        return Err(ApiError::Forbidden);
    }
    Ok(next.run(req).await)
}
fn is_ours(method: &Method, headers: &HeaderMap) -> bool {
    let get = |name: &str| headers.get(name).and_then(|v| v.to_str().ok());
    if matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS) {
        return true;
    }
    match get("sec-fetch-site") {
        Some(v) => v == "same-origin",
        // Eski brauzer: Origin bilan Host solishtiriladi. Origin ham bo'lmasa, bu brauzer emas.
        None => {
            get("origin").is_none_or(|o| o.split_once("://").map(|(_, host)| host) == get("host"))
        }
    }
}

pub struct Client {
    ip: String,
    agent: String,
}
impl FromRequestParts<AppState> for Client {
    type Rejection = ApiError;
    async fn from_request_parts(parts: &mut Parts, s: &AppState) -> Result<Self, ApiError> {
        let text = |name: &str| parts.headers.get(name).and_then(|v| v.to_str().ok());
        // Sarlavhaga faqat o'zimizning nginx orqasida ishonamiz.
        let proxied = text("x-real-ip").filter(|_| s.behind_proxy);
        let direct = || {
            let info = parts.extensions.get::<ConnectInfo<SocketAddr>>();
            info.map_or(String::new(), |c| c.0.ip().to_string())
        };
        Ok(Self {
            ip: proxied.map_or_else(direct, str::to_owned),
            agent: text("user-agent").unwrap_or("").chars().take(300).collect(),
        })
    }
}

// --- manzillar ---
#[derive(Deserialize, ToSchema)]
pub struct Credentials {
    pub phone: String,
    pub password: String,
    /// Qurilma ID: brauzer izi. Faqat ogohlantirish uchun.
    pub device: Option<String>,
}

#[derive(Serialize, ToSchema)]
pub struct Profile {
    /// Xodim raqami. Ota-ona va o'quvchida bo'sh
    pub id: Option<i64>,
    pub name: String,
    pub phone: String,
    pub role: String,
    pub owner: bool,
    pub teacher: bool,
    /// Lavhalarni ota-onalarga yubora oladi
    pub shares: bool,
    #[schema(inline)]
    pub can: Can,
    pub branch_id: Option<i64>,
    pub must_change: bool,
    /// Paroli bor. Yo'q bo'lsa, faqat bot orqali kiradi
    pub password: bool,
    /// Shu raqam ota-onasi yoki o'zi deb yozilgan o'quvchilar
    pub kids: Vec<family::Kid>,
}
impl From<Signed> for Profile {
    fn from(who: Signed) -> Self {
        let me = who.me.as_ref();
        let family = match who.kids.first() {
            Some(k) if !k.parent => "O'quvchi",
            _ => "Ota-ona",
        };
        Self {
            id: me.map(|m| m.staff_id),
            name: who.name(),
            role: me.map_or(family.into(), |m| m.role.name.clone()),
            owner: me.is_some_and(Me::is_owner),
            teacher: me.is_some_and(Me::is_teacher),
            shares: me.is_some_and(Me::can_share),
            can: me.map(|m| m.can.clone()).unwrap_or_default(),
            branch_id: me.and_then(|m| m.branch_id),
            phone: who.phone,
            must_change: who.must_change,
            password: who.password,
            kids: who.kids,
        }
    }
}

const WINDOW: i64 = 15;
/// 15 daqiqada nechta xato mumkin: shu raqam shu joydan, shu joydan, shu raqam har joydan.
const LIMITS: [u64; 3] = [5, 30, 50];

#[utoipa::path(post, path = "/api/login", request_body = Credentials, responses(
    (status = 200, description = "Bajarildi", body = Profile), (status = 401, description = "Xato", body = crate::ErrorBody), (status = 422, description = "Xato", body = crate::ErrorBody), (status = 429, description = "Xato", body = crate::ErrorBody)))]
pub async fn sign_in(
    State(s): State<AppState>,
    client: Client,
    Json(form): Json<Credentials>,
) -> Result<Response, ApiError> {
    let phone = parse_phone(&form.phone)?;
    if form.password.len() > 512 {
        return Err(ApiError::Invalid("Parol juda uzun"));
    }
    let device = form.device.map(|d| d.chars().take(64).collect::<String>());
    let now = Utc::now();
    // Urinish avval yoziladi, keyin sanaladi: birdan yuborilgan 100 ta so'rov ham chegaradan o'tmaydi.
    let entry = login::Entity::insert(login::ActiveModel {
        at: Set(now),
        phone: Set(phone.clone()),
        ok: Set(false),
        how: Set("parol".into()),
        ip: Set(client.ip.clone()),
        agent: Set(client.agent),
        device: Set(device.clone()),
        new_device: Set(false),
        ..Default::default()
    })
    .exec(&s.db)
    .await?
    .last_insert_id;
    let failed = login::Entity::find()
        .filter(login::Column::At.gt(now - Duration::minutes(WINDOW)))
        .filter(login::Column::Ok.eq(false))
        .filter(login::Column::How.eq("parol"));
    let by_phone = failed.clone().filter(login::Column::Phone.eq(&phone));
    let by_ip = failed.filter(login::Column::Ip.eq(&client.ip));
    let counts = [
        by_phone.clone().filter(login::Column::Ip.eq(&client.ip)),
        by_ip,
        by_phone,
    ];
    for (query, limit) in counts.into_iter().zip(LIMITS) {
        if query.count(&s.db).await? > limit {
            login::Entity::update_many()
                .col_expr(login::Column::How, Expr::value("cheklov"))
                .filter(login::Column::Id.eq(entry))
                .exec(&s.db)
                .await?;
            return Err(ApiError::TooMany);
        }
    }

    let account = account::Entity::find()
        .filter(account::Column::Phone.eq(&phone))
        .one(&s.db)
        .await?;
    let stored = account.as_ref().and_then(|a| a.password_hash.clone());
    let right = verify(form.password, stored).await;
    let Some(account) = account.filter(|_| right) else {
        return Err(ApiError::BadLogin);
    };

    let before = login::Entity::find()
        .filter(login::Column::AccountId.eq(account.id))
        .filter(login::Column::Ok.eq(true));
    let known = before.clone().filter(login::Column::Device.eq(device));
    let new_device = before.count(&s.db).await? > 0 && known.count(&s.db).await? == 0;

    let txn = s.db.begin().await?;
    let secret = open_session(&txn, account.id, entry, now).await?;
    login::Entity::update_many()
        .col_expr(login::Column::Ok, Expr::value(true))
        .col_expr(login::Column::AccountId, Expr::value(account.id))
        .col_expr(login::Column::NewDevice, Expr::value(new_device))
        .filter(login::Column::Id.eq(entry))
        .exec(&txn)
        .await?;
    // Arxivdagi xodim yoki farzandi qolmagan ota-ona: xato parol bilan bir xil javob oladi.
    let kids = family::kids(&txn, &phone).await?;
    if kids.is_empty() && !works(&txn, account.id).await? {
        return Err(ApiError::BadLogin);
    }
    txn.commit().await?;
    entered(&s.db, &secret, kids).await
}
async fn works<C: ConnectionTrait>(db: &C, account_id: i64) -> Result<bool, DbErr> {
    let own = staff::Entity::find()
        .filter(staff::Column::AccountId.eq(account_id))
        .filter(staff::Column::ArchivedAt.is_null());
    Ok(own.count(db).await? > 0)
}
async fn open_session<C: ConnectionTrait>(
    db: &C,
    account_id: i64,
    login_id: i64,
    now: DateTime<Utc>,
) -> Result<String, DbErr> {
    let mut secret = [0u8; 32];
    getrandom::fill(&mut secret).expect("tasodifiy son manbai");
    let secret: String = secret.iter().map(|b| format!("{b:02x}")).collect();
    session::Entity::insert(session::ActiveModel {
        account_id: Set(account_id),
        login_id: Set(login_id),
        token_hash: Set(digest(&secret)),
        seen_at: Set(now),
        expires_at: Set(now + Duration::days(DAYS)),
        ..Default::default()
    })
    .exec_without_returning(db)
    .await?;
    Ok(secret)
}
async fn entered(
    db: &DatabaseConnection,
    secret: &str,
    kids: Vec<family::Kid>,
) -> Result<Response, ApiError> {
    let mut me = load(db, secret).await?.ok_or(ApiError::BadLogin)?;
    me.kids = kids;
    let headers = [(header::SET_COOKIE, cookie(secret, DAYS * 86_400))];
    Ok((headers, Json(Profile::from(me))).into_response())
}

/// `login.how`: bot ichida, parolsiz kirgan.
pub const TELEGRAM: &str = "telegram";

#[derive(Deserialize, ToSchema)]
pub struct TelegramForm {
    /// Telegram bergan imzoli ma'lumot, o'zgartirilmagan
    pub data: String,
}
/// Botga raqamini ulagan odam parolsiz kiradi: raqamni ham, imzoni ham Telegram tasdiqlagan.
#[utoipa::path(post, path = "/api/login/telegram", request_body = TelegramForm, responses(
    (status = 200, description = "Bajarildi", body = Profile), (status = 409, description = "Xato", body = crate::ErrorBody)))]
pub async fn telegram_in(
    State(s): State<AppState>,
    client: Client,
    headers: HeaderMap,
    Json(form): Json<TelegramForm>,
) -> Result<Response, ApiError> {
    let now = Utc::now();
    let id = s.bot.as_ref().and_then(|b| b.signed(&form.data, now));
    let id = id.ok_or(ApiError::Conflict(
        "Muddati o'tgan. Kabinetni botdan qaytadan oching",
    ))?;
    let own = chat::Entity::find_by_id(id).one(&s.db).await?;
    let phone = match own {
        // Raqam keyin boshqa Telegram'ga o'tgan bo'lsa, eskisi kira olmaydi.
        Some(c) => chat::Entity::find()
            .filter(chat::Column::Phone.eq(&c.phone))
            .order_by_desc(chat::Column::LinkedAt)
            .one(&s.db)
            .await?
            .filter(|last| last.telegram_id == id)
            .map(|c| c.phone),
        None => None,
    };
    let phone = phone.ok_or(ApiError::Conflict(
        "Avval botda \"Raqamimni yuborish\" tugmasini bosing",
    ))?;
    let stranger = || ApiError::Conflict("Raqamingiz markaz ro'yxatida yo'q");
    let find = || account::Entity::find().filter(account::Column::Phone.eq(&phone));

    let txn = s.db.begin().await?;
    let kids = family::kids(&txn, &phone).await?;
    let mut account = find().one(&txn).await?;
    if account.is_none() && !kids.is_empty() {
        // Parol olmagan ota-ona: akkaunti birinchi kirishda ochiladi.
        account::Entity::insert(account::ActiveModel {
            phone: Set(phone.clone()),
            password_hash: Set(None),
            must_change: Set(false),
            created_at: Set(now),
            ..Default::default()
        })
        .on_conflict(
            OnConflict::column(account::Column::Phone)
                .do_nothing()
                .to_owned(),
        )
        .exec_without_returning(&txn)
        .await?;
        account = find().one(&txn).await?;
    }
    let account = account.ok_or_else(stranger)?;
    if kids.is_empty() && !works(&txn, account.id).await? {
        return Err(stranger());
    }
    // Kabinet har ochilganda shu yerga keladi: o'z kirishi ochiq bo'lsa, yangisi yozilmaydi.
    let before = match token(&headers) {
        Some(t) => load(&s.db, t).await?,
        None => None,
    };
    if let Some(mut me) = before {
        if me.account_id == account.id && !me.must_change {
            txn.commit().await?;
            me.kids = kids;
            return Ok(Json(Profile::from(me)).into_response());
        }
        // Shu telefonda boshqa Telegram akkaunt ochildi.
        session::Entity::update_many()
            .col_expr(session::Column::EndedAt, Expr::value(now))
            .filter(session::Column::Id.eq(me.session_id))
            .exec(&txn)
            .await?;
    }
    let entry = login::Entity::insert(login::ActiveModel {
        at: Set(now),
        phone: Set(phone),
        account_id: Set(Some(account.id)),
        ok: Set(true),
        how: Set(TELEGRAM.into()),
        ip: Set(client.ip),
        agent: Set(client.agent),
        device: Set(None),
        new_device: Set(false),
        ..Default::default()
    })
    .exec(&txn)
    .await?
    .last_insert_id;
    let secret = open_session(&txn, account.id, entry, now).await?;
    txn.commit().await?;
    entered(&s.db, &secret, kids).await
}

#[utoipa::path(get, path = "/api/me", responses((status = 200, description = "Bajarildi", body = Profile), (status = 401, description = "Xato", body = crate::ErrorBody)))]
pub async fn me(me: Signed) -> Json<Profile> {
    Json(me.into())
}

#[utoipa::path(post, path = "/api/logout", responses((status = 200, description = "Bajarildi")))]
pub async fn sign_out(State(s): State<AppState>, me: Signed) -> Result<Response, ApiError> {
    let mut row: session::ActiveModel = find_session(&s.db, me.session_id).await?.into();
    row.ended_at = Set(Some(Utc::now()));
    session::Entity::update(row).exec(&s.db).await?;
    Ok([(header::SET_COOKIE, cookie("", 0))].into_response())
}
async fn find_session(db: &DatabaseConnection, id: i64) -> Result<session::Model, ApiError> {
    session::Entity::find_by_id(id)
        .one(db)
        .await?
        .ok_or(ApiError::NotFound)
}

#[derive(Deserialize, ToSchema)]
pub struct NewPassword {
    pub old: String,
    pub new: String,
}
#[utoipa::path(post, path = "/api/me/password", request_body = NewPassword, responses((status = 200, description = "Bajarildi"), (status = 422, description = "Xato", body = crate::ErrorBody)))]
pub async fn change_password(
    State(s): State<AppState>,
    me: Signed,
    Json(form): Json<NewPassword>,
) -> Result<(), ApiError> {
    check_password(&form.new)?;
    let account = account::Entity::find_by_id(me.account_id)
        .one(&s.db)
        .await?
        .ok_or(ApiError::NotFound)?;
    if form.old.len() > 512 || !verify(form.old.clone(), account.password_hash.clone()).await {
        return Err(ApiError::Invalid("Hozirgi parol noto'g'ri"));
    }
    if form.old == form.new {
        return Err(ApiError::Invalid("Yangi parol eskisidan boshqa bo'lsin"));
    }
    let hashed = hash(form.new).await;
    let txn = s.db.begin().await?;
    set_password(&txn, account.id, hashed, false).await?;
    end_sessions(&txn, account.id, Some(me.session_id)).await?;
    if me.me.is_none() && me.must_change {
        let what = format!("Kabinetga birinchi marta kirdi: {}", me.name());
        audit::write(&txn, None, audit::Kind::Add, what, vec![]).await?;
    }
    if let Some(me) = &me.me {
        let what = format!("Parol almashtirildi: {}", me.name);
        audit::write(&txn, Some(me), audit::Kind::Edit, what, vec![]).await?;
    }
    Ok(txn.commit().await?)
}
pub async fn set_password<C: ConnectionTrait>(
    db: &C,
    account_id: i64,
    hashed: String,
    must_change: bool,
) -> Result<(), DbErr> {
    account::Entity::update_many()
        .col_expr(account::Column::PasswordHash, Expr::value(hashed))
        .col_expr(account::Column::MustChange, Expr::value(must_change))
        .filter(account::Column::Id.eq(account_id))
        .exec(db)
        .await?;
    Ok(())
}

#[derive(Serialize, ToSchema)]
pub struct OpenSession {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub seen_at: DateTime<Utc>,
    pub agent: String,
    pub ip: String,
    pub current: bool,
}
#[utoipa::path(get, path = "/api/me/sessions", responses((status = 200, description = "Bajarildi", body = [OpenSession])))]
pub async fn my_sessions(
    State(s): State<AppState>,
    me: Signed,
) -> Result<Json<Vec<OpenSession>>, ApiError> {
    let open = session::Entity::find()
        .filter(session::Column::AccountId.eq(me.account_id))
        .filter(session::Column::EndedAt.is_null())
        .filter(session::Column::ExpiresAt.gt(Utc::now()))
        .order_by_desc(session::Column::SeenAt)
        .all(&s.db)
        .await?;
    let mut from: BTreeMap<_, _> = login::Entity::find()
        .filter(login::Column::Id.is_in(open.iter().map(|x| x.login_id)))
        .all(&s.db)
        .await?
        .into_iter()
        .map(|l| (l.id, l))
        .collect();
    let rows = open.into_iter().filter_map(|x| {
        let l = from.remove(&x.login_id)?;
        Some(OpenSession {
            id: x.id,
            at: l.at,
            seen_at: x.seen_at,
            agent: l.agent,
            ip: l.ip,
            current: x.id == me.session_id,
        })
    });
    Ok(Json(rows.collect()))
}

#[utoipa::path(post, path = "/api/me/sessions/end-others", responses((status = 200, description = "Bajarildi")))]
pub async fn end_others(State(s): State<AppState>, me: Signed) -> Result<(), ApiError> {
    Ok(end_sessions(&s.db, me.account_id, Some(me.session_id)).await?)
}

/// O'zinikini hamma, boshqanikini faqat rahbar yopadi.
#[utoipa::path(post, path = "/api/sessions/{id}/end", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = crate::ErrorBody)))]
pub async fn end_session(
    State(s): State<AppState>,
    me: Signed,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    let open = find_session(&s.db, id).await?;
    let mine = open.account_id == me.account_id;
    if !mine && !me.me.as_ref().is_some_and(Me::is_owner) {
        return Err(ApiError::NotFound);
    }
    let txn = s.db.begin().await?;
    if !mine {
        let person = staff::Entity::find()
            .filter(staff::Column::AccountId.eq(open.account_id))
            .one(&txn)
            .await?;
        let what = format!(
            "Tizimdan chiqarildi: {}",
            person.map_or(String::new(), |p| p.name)
        );
        audit::write(&txn, me.me.as_ref(), audit::Kind::Edit, what, vec![]).await?;
    }
    let mut row: session::ActiveModel = open.into();
    row.ended_at = Set(Some(Utc::now()));
    session::Entity::update(row).exec(&txn).await?;
    Ok(txn.commit().await?)
}
