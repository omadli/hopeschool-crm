use axum::{
    Json,
    extract::State,
    http::{HeaderMap, StatusCode},
};
use chrono::Utc;
use frankenstein::updates::Update;
use sea_orm::{ActiveValue::Set, entity::prelude::*, sea_query::OnConflict};

use crate::{ApiError, AppState};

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

pub async fn webhook(
    State(s): State<AppState>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Result<StatusCode, ApiError> {
    let given = headers
        .get("x-telegram-bot-api-secret-token")
        .map_or(&b""[..], |v| v.as_bytes());
    if !same(given, s.webhook_secret.as_bytes()) {
        return Err(ApiError::Unauthorized);
    }
    let Json(update) =
        Json::<Update>::from_bytes(&body).map_err(|_| ApiError::Invalid("Update o'qilmadi"))?;
    let fresh = Entity::insert(ActiveModel {
        update_id: Set(update.update_id.into()),
        received_at: Set(Utc::now()),
    })
    .on_conflict(OnConflict::column(Column::UpdateId).do_nothing().to_owned())
    .exec_without_returning(&s.db)
    .await?;
    tracing::info!(update_id = update.update_id, fresh, "telegram update");
    Ok(StatusCode::OK)
}

/// Vaqt bo'yicha sir sizmasligi uchun hamma bayt solishtiriladi.
fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |acc, (x, y)| acc | (x ^ y)) == 0
}
