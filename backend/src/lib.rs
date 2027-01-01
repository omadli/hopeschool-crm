pub mod audit;
pub mod auth;
pub mod bell;
pub mod bot;
mod dump;
pub mod entity;
pub mod erase;
pub mod family;
pub mod form;
pub mod groups;
pub mod journal;
pub mod lead;
pub mod letter;
pub mod look;
pub mod migration;
pub mod money;
pub mod notice;
pub mod nudge;
pub mod panel;
pub mod photo;
pub mod relief;
pub mod settings;
pub mod shot;
pub mod site;
pub mod spend;
pub mod staff;
pub mod students;
pub mod telegram;
pub mod till;
pub mod timetable;
pub mod todo;
pub mod wage;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::{Request, State},
    http::StatusCode,
    middleware::{Next, from_fn, from_fn_with_state},
    response::{IntoResponse, Response},
};
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, DbErr};
use serde::{Deserialize, Serialize};
use utoipa::{
    ToSchema,
    openapi::{Info, OpenApi},
};
use utoipa_axum::{router::OpenApiRouter, routes};

#[derive(Clone)]
pub struct AppState {
    pub db: DatabaseConnection,
    pub webhook_secret: Arc<str>,
    /// Faqat nginx orqasida: X-Real-IP sarlavhasiga ishoniladi.
    pub behind_proxy: bool,
    pub bot: Option<Arc<bot::Bot>>,
    /// Sayt arizalarni shu kalit bilan imzolaydi. Berilmasa, saytdan hech narsa olinmaydi.
    pub site_key: Option<Arc<str>>,
}

pub async fn connect(url: &str) -> Result<DatabaseConnection, DbErr> {
    let mut options = ConnectOptions::new(url);
    options.max_connections(10).sqlx_logging(false);
    let db = Database::connect(options).await?;
    if db.get_database_backend() == DbBackend::Sqlite {
        // WAL faylda saqlanadi: o'qish yozishni kutmaydi.
        db.execute_unprepared("PRAGMA journal_mode=WAL").await?;
    }
    Ok(db)
}

/// Kirmasdan ochiladigan manzillar. Shu ro'yxatda yo'q hamma narsa kirishni talab qiladi.
fn public() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(ready))
        .routes(routes!(auth::sign_in))
        .routes(routes!(auth::telegram_in))
        .routes(routes!(settings::center))
        .routes(routes!(form::open_form))
        .routes(routes!(form::send_form))
        .routes(routes!(site::from_site, site::for_site))
}

/// Kirgan har kim: xodim, ota-ona, o'quvchi. Bu yerga faqat o'zi yoki farzandi haqidagi manzil qo'shiladi.
fn anyone() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(auth::me))
        .routes(routes!(auth::sign_out))
        .routes(routes!(auth::change_password))
        .routes(routes!(auth::my_sessions))
        .routes(routes!(auth::end_others))
        .routes(routes!(auth::end_session))
        .routes(routes!(family::family))
        .routes(routes!(family::family_photo))
        .routes(routes!(letter::family_letters))
}
fn private() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(staff::people, staff::create_staff))
        .routes(routes!(staff::update_staff))
        .routes(routes!(staff::archive_staff))
        .routes(routes!(staff::roles, staff::create_role))
        .routes(routes!(staff::update_role))
        .routes(routes!(staff::archive_role))
        .routes(routes!(staff::logins))
        .routes(routes!(audit::actions))
        .routes(routes!(settings::save_center))
        .routes(routes!(settings::branches, settings::create_branch))
        .routes(routes!(settings::update_branch))
        .routes(routes!(settings::archive_branch))
        .routes(routes!(settings::lists, settings::create_item))
        .routes(routes!(settings::order_items))
        .routes(routes!(settings::update_item))
        .routes(routes!(settings::archive_item))
        .routes(routes!(groups::teachers))
        .routes(routes!(groups::groups, groups::create_group))
        .routes(routes!(groups::update_group))
        .routes(routes!(groups::update_plan))
        .routes(routes!(groups::archive_group))
        .routes(routes!(groups::schedule))
        .routes(routes!(groups::move_lessons))
        .routes(routes!(groups::undo_move))
        .routes(routes!(groups::cancel_lessons))
        .routes(routes!(groups::restore_lesson))
        .routes(routes!(groups::add_lesson))
        .routes(routes!(groups::free_days))
        .routes(routes!(groups::suggest))
        .routes(routes!(groups::holidays, groups::create_holiday))
        .routes(routes!(groups::archive_holiday))
        .routes(routes!(groups::courses, groups::create_course))
        .routes(routes!(groups::update_course))
        .routes(routes!(groups::archive_course))
        .routes(routes!(students::students, students::create_student))
        .routes(routes!(students::student_one, students::update_student))
        .routes(routes!(students::archive_student))
        .routes(routes!(erase::erase))
        .routes(routes!(students::lookup))
        .routes(routes!(students::import_students))
        .routes(routes!(students::add_note))
        .routes(routes!(students::add_relative))
        .routes(routes!(students::remove_relative))
        .routes(routes!(family::open_cabinet))
        .routes(routes!(students::enroll_student))
        .routes(routes!(students::accept_trial))
        .routes(routes!(students::leave_group))
        .routes(routes!(journal::journal))
        .routes(routes!(journal::save_marks))
        .routes(routes!(journal::save_grade))
        .routes(routes!(journal::save_scale))
        .routes(routes!(journal::save_homework))
        .routes(routes!(journal::save_taught))
        .routes(routes!(photo::add_photo))
        .routes(routes!(shot::shots, shot::add_shot))
        .routes(routes!(shot::waiting))
        .routes(routes!(shot::add_part))
        .routes(routes!(shot::shot, shot::remove_shot))
        .routes(routes!(shot::save_album))
        .routes(routes!(shot::send_album))
        .routes(routes!(photo::photo, photo::remove_photo))
        .routes(routes!(journal::student_marks))
        .routes(routes!(journal::risks))
        .routes(routes!(journal::save_limit))
        .routes(routes!(journal::add_contact))
        .routes(routes!(letter::letters, letter::send_letter))
        .routes(routes!(letter::letter_reach))
        .routes(routes!(lead::leads, lead::create_lead))
        .routes(routes!(lead::lead_lookup))
        .routes(routes!(lead::lead_stats))
        .routes(routes!(lead::many_leads))
        .routes(routes!(lead::edit_event))
        .routes(routes!(form::forms, form::create_form))
        .routes(routes!(form::update_form))
        .routes(routes!(form::archive_form))
        .routes(routes!(form::form_answers))
        .routes(routes!(lead::merge_leads))
        .routes(routes!(lead::lead_one, lead::update_lead))
        .routes(routes!(lead::archive_lead))
        .routes(routes!(lead::note_lead))
        .routes(routes!(lead::move_lead))
        .routes(routes!(lead::join_lead))
        .routes(routes!(todo::todos, todo::create_todo))
        .routes(routes!(todo::update_todo))
        .routes(routes!(todo::finish_todo))
        .routes(routes!(todo::remove_todo))
        .routes(routes!(money::overview, money::save_due_day))
        .routes(routes!(money::receipts, money::create_receipt))
        .routes(routes!(money::cancel_receipt))
        .routes(routes!(money::student_money))
        .routes(routes!(money::debtors))
        .routes(routes!(relief::discounts, relief::create_discount))
        .routes(routes!(relief::stop_discount))
        .routes(routes!(relief::create_pause))
        .routes(routes!(relief::end_pause))
        .routes(routes!(till::tills))
        .routes(routes!(till::close_till))
        .routes(routes!(till::till_closes))
        .routes(routes!(spend::expenses, spend::create_expense))
        .routes(routes!(spend::cancel_expense))
        .routes(routes!(spend::finance))
        .routes(routes!(wage::wages))
        .routes(routes!(wage::wage_one))
        .routes(routes!(wage::save_rate))
        .routes(routes!(wage::pay_wage))
        .routes(routes!(wage::close_wage))
        .routes(routes!(wage::reopen_wage))
}

pub fn router(state: AppState) -> Router {
    let private = private()
        .split_for_parts()
        .0
        .route_layer(from_fn_with_state(state.clone(), auth::guard));
    let anyone = anyone()
        .split_for_parts()
        .0
        .route_layer(from_fn_with_state(state.clone(), auth::guard_any));
    let web = public().split_for_parts().0.merge(private).merge(anyone);
    // Webhook brauzerdan kelmaydi, o'z sirini tekshiradi va OpenAPI'ga kirmaydi.
    let hook = axum::routing::post(telegram::webhook);
    web.route_layer(from_fn(auth::same_site))
        .route("/api/telegram/webhook", hook)
        .layer(from_fn(watch))
        .with_state(state)
}

/// Yozgan so'rovdan keyin orqadagi ishchilar uyg'onadi. Serverdagi har bir xato guruhga xabar bo'lib boradi.
async fn watch(req: Request, next: Next) -> Response {
    let what = format!("{} {}", req.method(), req.uri().path());
    let wrote = !req.method().is_safe();
    let answer = next.run(req).await;
    // Tranzaksiya yopilgan: ishchi yangi ishni ko'radi.
    if wrote {
        bell::ring();
    }
    if answer.status() == StatusCode::INTERNAL_SERVER_ERROR {
        bot::trouble(what);
    }
    answer
}

pub fn openapi() -> OpenApi {
    let mut api = public()
        .merge(anyone())
        .merge(private())
        .split_for_parts()
        .1;
    api.info = Info::new("Hope School CRM", env!("CARGO_PKG_VERSION"));
    api
}

#[derive(Deserialize, ToSchema)]
pub struct Archive {
    pub archived: bool,
}

/// Bo'sh joylarni kesadi, bo'sh yoki juda uzun matnni rad etadi.
pub(crate) fn clean(text: &str, max: usize, empty: &'static str) -> Result<String, ApiError> {
    let text = text.trim();
    if text.is_empty() {
        return Err(ApiError::Invalid(empty));
    }
    if text.chars().count() > max {
        return Err(ApiError::Invalid("Matn juda uzun"));
    }
    Ok(text.into())
}

/// Nginx shu nusxaga so'rov yuborsa bo'ladimi?
#[utoipa::path(get, path = "/api/health/ready", responses((status = 200, description = "Tayyor"), (status = 500, description = "Baza javob bermadi", body = ErrorBody)))]
async fn ready(State(state): State<AppState>) -> Result<(), ApiError> {
    Ok(state.db.ping().await?)
}

#[derive(Serialize, ToSchema)]
pub struct ErrorBody {
    pub message: String,
}

#[derive(Debug)]
pub enum ApiError {
    Invalid(&'static str),
    Conflict(&'static str),
    Unauthorized,
    BadLogin,
    TooMany,
    /// Ismi yoki kuni aytilgan rad javobi
    Refused(String),
    Forbidden,
    NotFound,
    /// Rasm Telegram'da turadi, hozir olib bo'lmadi
    Telegram,
    Db(DbErr),
}

impl From<DbErr> for ApiError {
    fn from(e: DbErr) -> Self {
        Self::Db(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            Self::Invalid(m) => (StatusCode::UNPROCESSABLE_ENTITY, m),
            Self::Conflict(m) => (StatusCode::CONFLICT, m),
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "Tizimga kiring"),
            Self::BadLogin => (StatusCode::UNAUTHORIZED, "Raqam yoki parol noto'g'ri"),
            Self::TooMany => (
                StatusCode::TOO_MANY_REQUESTS,
                "Urinishlar ko'payib ketdi, 15 daqiqadan keyin qayta kiring",
            ),
            Self::Refused(m) => {
                return (StatusCode::CONFLICT, Json(ErrorBody { message: m })).into_response();
            }
            Self::Forbidden => (StatusCode::FORBIDDEN, "Bunga ruxsatingiz yo'q"),
            Self::NotFound => (StatusCode::NOT_FOUND, "Topilmadi"),
            Self::Telegram => (
                StatusCode::BAD_GATEWAY,
                "Rasm hozir ochilmadi, birozdan keyin qayta urinib ko'ring",
            ),
            // Ko'rinmas belgi yoki imkonsiz sana: baza qabul qilmaydi, server aybdor emas.
            Self::Db(e)
                if ["0x00", "out of range"]
                    .iter()
                    .any(|t| e.to_string().contains(t)) =>
            {
                tracing::warn!("baza qabul qilmadi: {e}");
                (
                    StatusCode::UNPROCESSABLE_ENTITY,
                    "Ma'lumotda xato bor, tekshirib qayta yozing",
                )
            }
            Self::Db(e) => {
                tracing::error!("baza xatosi: {e}");
                (StatusCode::INTERNAL_SERVER_ERROR, "Serverda xato")
            }
        };
        (
            status,
            Json(ErrorBody {
                message: message.into(),
            }),
        )
            .into_response()
    }
}
