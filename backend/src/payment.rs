use axum::{
    Json,
    extract::{Query, State},
};
use chrono::{DateTime, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, ExprTrait, QuerySelect, entity::prelude::*, sea_query::OnConflict,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{ApiError, AppState, ErrorBody};

#[derive(Clone, Debug, PartialEq, DeriveEntityModel, Serialize, ToSchema)]
#[schema(as = Payment)]
#[sea_orm(table_name = "payment")]
pub struct Model {
    #[sea_orm(primary_key)]
    pub id: i64,
    /// Butun so'm
    pub amount: i64,
    pub paid_on: NaiveDate,
    #[sea_orm(unique)]
    pub idempotency_key: String,
    pub created_at: DateTime<Utc>,
}

#[derive(Copy, Clone, Debug, EnumIter, DeriveRelation)]
pub enum Relation {}
impl ActiveModelBehavior for ActiveModel {}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct NewPayment {
    #[schema(minimum = 1)]
    pub amount: i64,
    pub paid_on: NaiveDate,
    /// Frontend har to'lovga bitta kalit yaratadi: tugma ikki marta bosilsa ham bitta yozuv.
    #[schema(min_length = 8, max_length = 64)]
    pub idempotency_key: String,
}

#[utoipa::path(post, path = "/api/payments", request_body = NewPayment, responses(
    (status = 200, description = "Saqlandi", body = Model), (status = 409, description = "Kalit band", body = ErrorBody), (status = 422, description = "Noto'g'ri ma'lumot", body = ErrorBody)))]
pub async fn create(
    State(s): State<AppState>,
    Json(new): Json<NewPayment>,
) -> Result<Json<Model>, ApiError> {
    if new.amount <= 0 {
        return Err(ApiError::Invalid("Summa noldan katta bo'lsin"));
    }
    if !(8..=64).contains(&new.idempotency_key.len()) {
        return Err(ApiError::Invalid("Kalit 8-64 belgi bo'lsin"));
    }
    Entity::insert(ActiveModel {
        amount: Set(new.amount),
        paid_on: Set(new.paid_on),
        idempotency_key: Set(new.idempotency_key.clone()),
        created_at: Set(Utc::now()),
        ..Default::default()
    })
    .on_conflict(
        OnConflict::column(Column::IdempotencyKey)
            .do_nothing()
            .to_owned(),
    )
    .exec_without_returning(&s.db)
    .await?;
    let row = Entity::find()
        .filter(Column::IdempotencyKey.eq(new.idempotency_key))
        .one(&s.db)
        .await?
        .ok_or_else(|| DbErr::RecordNotFound("payment".into()))?;
    if (row.amount, row.paid_on) != (new.amount, new.paid_on) {
        return Err(ApiError::Conflict("Bu kalit boshqa to'lovda ishlatilgan"));
    }
    Ok(Json(row))
}

#[derive(Deserialize, IntoParams)]
pub struct Range {
    pub from: NaiveDate,
    pub to: NaiveDate,
}

#[derive(Serialize, Deserialize, ToSchema)]
pub struct Summary {
    pub total: i64,
    pub count: i64,
}

#[utoipa::path(get, path = "/api/payments/summary", params(Range), responses((status = 200, description = "Davr yig'indisi", body = Summary)))]
pub async fn summary(
    State(s): State<AppState>,
    Query(r): Query<Range>,
) -> Result<Json<Summary>, ApiError> {
    // PostgreSQL'da SUM(bigint) numeric qaytaradi, shuning uchun CAST kerak.
    let (total, count) = Entity::find()
        .select_only()
        .column_as(Column::Amount.sum().cast_as("BIGINT"), "total")
        .column_as(Column::Id.count(), "count")
        .filter(Column::PaidOn.between(r.from, r.to))
        .into_tuple::<(Option<i64>, i64)>()
        .one(&s.db)
        .await?
        .unwrap_or_default();
    Ok(Json(Summary {
        total: total.unwrap_or(0),
        count,
    }))
}
