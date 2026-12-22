pub mod migration;
pub mod payment;
pub mod telegram;

use std::sync::Arc;

use axum::{
    Json, Router,
    extract::State,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbBackend, DbErr};
use serde::Serialize;
use utoipa::{
    ToSchema,
    openapi::{Info, OpenApi},
};
use utoipa_axum::{router::OpenApiRouter, routes};

#[derive(Clone)]
pub struct AppState {
    pub db: DatabaseConnection,
    pub webhook_secret: Arc<str>,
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

fn routes() -> OpenApiRouter<AppState> {
    OpenApiRouter::new()
        .routes(routes!(ready))
        .routes(routes!(payment::create))
        .routes(routes!(payment::summary))
        // Webhook frontend uchun emas, OpenAPI'ga kirmaydi.
        .route(
            "/api/telegram/webhook",
            axum::routing::post(telegram::webhook),
        )
}

pub fn router(state: AppState) -> Router {
    routes().with_state(state).split_for_parts().0
}

pub fn openapi() -> OpenApi {
    let mut api = routes().split_for_parts().1;
    api.info = Info::new("Hope School CRM", env!("CARGO_PKG_VERSION"));
    api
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
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "Ruxsat yo'q"),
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
