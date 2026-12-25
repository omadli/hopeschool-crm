//! Uyga vazifa rasmlari. Telegram guruhida saqlanadi, bazada faqat file_id turadi.
//! Yuklanguncha (bir necha soniya, bot sozlanmagan bo'lsa sozlanguncha) bazada kutadi: internet uzilsa ham rasm yo'qolmaydi.
use std::io::Cursor;

use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::header,
    response::IntoResponse,
};
use chrono::{NaiveDate, Utc};
use image::{ImageDecoder, ImageFormat, ImageReader, codecs::jpeg::JpegEncoder};
use sea_orm::{ActiveValue::Set, QuerySelect, QueryTrait, TransactionTrait, entity::prelude::*};
use serde::Deserialize;
use tokio::sync::Semaphore;
use utoipa::IntoParams;

use crate::{
    ApiError, AppState, ErrorBody,
    auth::{Area, Me},
    entity::{lesson, photo},
    groups, journal, notice,
};

const MOST: u64 = 5;
const SIDE: u32 = 2000;
/// Bir vaqtda ko'pi bilan 2 ta rasm ochiladi: har biri 12 MB gacha xotira oladi.
static WORK: Semaphore = Semaphore::const_new(2);

/// Rasm ochilib, qaytadan yoziladi: joylashuv kabi yashirin ma'lumot ham, rasm ichiga yashirilgan narsa ham qolmaydi.
fn redo(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height) = (Some(SIDE), Some(SIDE));
    limits.max_alloc = Some(32 << 20);
    let mut reader = ImageReader::with_format(Cursor::new(bytes), ImageFormat::Jpeg);
    reader.limits(limits);
    let mut decoder = reader.into_decoder().ok()?;
    let turn = decoder.orientation().ok()?;
    let mut picture = image::DynamicImage::from_decoder(decoder).ok()?;
    picture.apply_orientation(turn);
    let mut out = vec![];
    let encoder = JpegEncoder::new_with_quality(&mut out, 80);
    picture.to_rgb8().write_with_encoder(encoder).ok()?;
    Some(out)
}

pub(crate) async fn clear_photo(body: Bytes) -> Result<Vec<u8>, ApiError> {
    let _turn = WORK.acquire().await.expect("yopilmaydi");
    let work = tokio::task::spawn_blocking(move || redo(&body));
    let got = work.await.ok().flatten();
    got.ok_or(ApiError::Invalid("Bu fayl rasm emas yoki ochilmadi"))
}

#[derive(Deserialize, IntoParams)]
#[into_params(parameter_in = Query)]
pub struct PhotoDay {
    pub day: NaiveDate,
}
#[utoipa::path(post, path = "/api/groups/{id}/photos", params(("id" = i64, Path), PhotoDay), request_body(content = Vec<u8>, content_type = "image/jpeg"), responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn add_photo(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<PhotoDay>,
    body: Bytes,
) -> Result<Json<i64>, ApiError> {
    // Ruxsati yo'q odam serverga rasm ishlata olmaydi.
    me.need(Area::Davomat, 2)?;
    let bytes = clear_photo(body).await?;
    let at = journal::open(&s.db, &me, id, q.day).await?;
    let own = photo::Entity::find().filter(photo::Column::LessonId.eq(at.lesson.id));
    if own.count(&at.txn).await? >= MOST {
        return Err(ApiError::Conflict("Bitta darsga 5 tagacha rasm qo'shiladi"));
    }
    let row = photo::ActiveModel {
        lesson_id: Set(at.lesson.id),
        who: Set(me.name.clone()),
        at: Set(Utc::now()),
        bytes: Set(bytes),
        ..Default::default()
    };
    let row = photo::Entity::insert(row).exec(&at.txn).await?;
    at.tell(notice::Kind::Dars, None).await?;
    at.done(&me, vec![]).await?;
    Ok(Json(row.last_insert_id))
}

/// Rasm qaysi darsniki. Rasmning o'zi o'qilmaydi.
pub(crate) async fn lesson_of<C: ConnectionTrait>(
    db: &C,
    id: i64,
) -> Result<lesson::Model, ApiError> {
    let own = photo::Entity::find()
        .select_only()
        .column(photo::Column::LessonId)
        .filter(photo::Column::Id.eq(id))
        .into_query();
    lesson::Entity::find()
        .filter(lesson::Column::Id.in_subquery(own))
        .one(db)
        .await?
        .ok_or(ApiError::NotFound)
}
/// Ochiq havola emas: har safar kirish va guruhga ruxsat tekshiriladi.
#[utoipa::path(get, path = "/api/photos/{id}", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = Vec<u8>, content_type = "image/jpeg"), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn photo(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<impl IntoResponse, ApiError> {
    me.need(Area::Davomat, 1)?;
    let txn = s.db.begin().await?;
    groups::find(&txn, &me, lesson_of(&txn, id).await?.group_id).await?;
    txn.commit().await?;
    send(&s, id).await
}
/// Ruxsat tekshirilgandan keyin rasmning o'zi. Telegram manzili va token brauzerga chiqmaydi.
pub(crate) async fn send(s: &AppState, id: i64) -> Result<impl IntoResponse + use<>, ApiError> {
    let row = photo::Entity::find_by_id(id).one(&s.db).await?;
    let row = row.ok_or(ApiError::NotFound)?;
    let bytes = if row.bytes.is_empty() {
        let bot = s.bot.as_ref().ok_or(ApiError::Telegram)?;
        let got = bot.download(row.file_id.as_deref().unwrap_or_default());
        got.await.map_err(|e| {
            tracing::warn!(photo = id, "rasm olinmadi: {e:?}");
            ApiError::Telegram
        })?
    } else {
        row.bytes
    };
    Ok(([(header::CONTENT_TYPE, "image/jpeg")], bytes))
}
#[utoipa::path(delete, path = "/api/photos/{id}", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn remove_photo(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    let l = lesson_of(&s.db, id).await?;
    let at = journal::open(&s.db, &me, l.group_id, l.day).await?;
    let gone = photo::Entity::delete_by_id(id).exec(&at.txn).await?;
    if gone.rows_affected == 0 {
        return Err(ApiError::NotFound);
    }
    at.tell(notice::Kind::Dars, None).await?;
    at.done(&me, vec!["Uyga vazifa rasmi olib tashlandi".into()])
        .await
}
