//! Darsdan lavhalar: rasm va videolar avval saqlanadi, tasdiqlangandagina guruhning ota-onalariga albom bo'lib boradi.
//! Fayl bo'laklab keladi (umumiy nginx 1 MB dan kattasini o'tkazmaydi) va Telegram guruhiga yuklangach bazadan o'chadi:
//! bazada faqat file_id qoladi.
use std::collections::{BTreeMap, BTreeSet};

use axum::{
    Json,
    body::Bytes,
    extract::{Path, Query, State},
    http::header,
    response::IntoResponse,
};
use chrono::{DateTime, Utc};
use futures_util::stream::try_unfold;
use reqwest::multipart::Part;
use sea_orm::{
    ActiveValue::Set, DatabaseTransaction, QueryOrder, QuerySelect, TransactionTrait,
    entity::prelude::*, sea_query::OnConflict,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind},
    auth::{Area, Me},
    entity::{album, shot, shot_part, study_group},
    groups, letter,
    photo::{PhotoDay, clear_photo},
    timetable::{day_text, today},
};

/// Telegram bitta albomga 10 tagacha oladi.
const MOST: u64 = 10;
/// Bot 50 MB gacha yuklay oladi. Shakli o'zgarmasin: brauzer ham shu songa bo'ladi.
pub const LIMIT: i32 = 50_000_000;
const PART: i32 = 900_000;
/// 0-bo'lak: videoning muqovasi.
const COVER: i32 = 0;
/// Kichik ko'rinishi turgan bo'lak.
fn first(x: &shot::Model) -> i32 {
    if x.video { COVER } else { 1 }
}
/// Shuncha bo'lak kelsa, fayl to'liq.
pub fn parts(size: i32) -> i32 {
    (size + PART - 1) / PART
}

#[derive(Serialize, ToSchema)]
pub struct ShotRow {
    pub id: i64,
    pub video: bool,
    /// Video uzunligi
    pub secs: i32,
    /// Kichik ko'rinishi bor. Brauzer ocholmagan videoda bo'lmasligi mumkin
    pub thumb: bool,
    /// Telegram'ga yuklangan, yuborsa bo'ladi
    pub ready: bool,
    /// Telegram olmagan bo'lsa, sababi
    pub error: String,
}
#[derive(Serialize, ToSchema)]
pub struct AlbumRow {
    pub id: i64,
    pub who: String,
    pub note: String,
    pub sent_at: Option<DateTime<Utc>>,
    pub shots: Vec<ShotRow>,
}
/// Bir kunning lavhalari: yuborilmagani bittadan ortiq bo'lmaydi.
#[utoipa::path(get, path = "/api/groups/{id}/shots", params(("id" = i64, Path), PhotoDay), responses((status = 200, description = "Bajarildi", body = [AlbumRow]), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn shots(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<PhotoDay>,
) -> Result<Json<Vec<AlbumRow>>, ApiError> {
    me.need(Area::Xabarlar, 1)?;
    let txn = s.db.begin().await?;
    groups::find(&txn, &me, id).await?;
    let albums = album::Entity::find()
        .filter(album::Column::GroupId.eq(id))
        .filter(album::Column::Day.eq(q.day))
        .order_by_desc(album::Column::Id)
        .all(&txn)
        .await?;
    let mut own: BTreeMap<i64, Vec<ShotRow>> = BTreeMap::new();
    let all = shot::Entity::find()
        .filter(shot::Column::AlbumId.is_in(albums.iter().map(|a| a.id)))
        .order_by_asc(shot::Column::Id);
    let all = all.all(&txn).await?;
    let parts: BTreeSet<(i64, i32)> = shot_part::Entity::find()
        .select_only()
        .columns([shot_part::Column::ShotId, shot_part::Column::N])
        .filter(shot_part::Column::ShotId.is_in(all.iter().map(|x| x.id)))
        .filter(shot_part::Column::N.lte(1))
        .into_tuple()
        .all(&txn)
        .await?
        .into_iter()
        .collect();
    for x in all {
        own.entry(x.album_id).or_default().push(ShotRow {
            id: x.id,
            video: x.video,
            secs: x.secs,
            thumb: !x.thumb_id.is_empty() || parts.contains(&(x.id, first(&x))),
            ready: x.file_id.is_some(),
            error: x.error,
        });
    }
    let rows = albums.into_iter().map(|a| AlbumRow {
        shots: own.remove(&a.id).unwrap_or_default(),
        id: a.id,
        who: a.who,
        note: a.note,
        sent_at: a.sent_at,
    });
    Ok(Json(rows.collect()))
}

#[derive(Deserialize, ToSchema)]
pub struct ShotForm {
    pub video: bool,
    /// Bayt
    pub size: i32,
    pub width: i32,
    pub height: i32,
    pub secs: i32,
}
#[utoipa::path(post, path = "/api/groups/{id}/shots", params(("id" = i64, Path), PhotoDay), request_body = ShotForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn add_shot(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<PhotoDay>,
    Json(f): Json<ShotForm>,
) -> Result<Json<i64>, ApiError> {
    me.need(Area::Xabarlar, 1)?;
    if q.day > today() {
        return Err(ApiError::Invalid("Bu dars hali bo'lmagan"));
    }
    if f.size < 1 || f.size > if f.video { LIMIT } else { PART } {
        return Err(ApiError::Invalid("Video 50 MB dan oshmasin"));
    }
    let txn = groups::lock(&s.db).await?;
    groups::live(&txn, &me, id).await?;
    let t = groups::load_since(&txn, q.day, Some(id)).await?;
    let class = t.class(id).ok_or(ApiError::NotFound)?;
    if t.lesson(class, q.day).is_none() {
        return Err(ApiError::Conflict("Bu kuni guruhda dars yo'q"));
    }
    let draft = album::Entity::find()
        .filter(album::Column::GroupId.eq(id))
        .filter(album::Column::Day.eq(q.day))
        .filter(album::Column::SentAt.is_null())
        .one(&txn)
        .await?;
    let album_id = if let Some(a) = draft {
        a.id
    } else {
        let row = album::ActiveModel {
            group_id: Set(id),
            day: Set(q.day),
            who: Set(me.name.clone()),
            note: Set(String::new()),
            ..Default::default()
        };
        row.insert(&txn).await?.id
    };
    let own = shot::Entity::find().filter(shot::Column::AlbumId.eq(album_id));
    if own.count(&txn).await? >= MOST {
        return Err(ApiError::Conflict(
            "Bir marta 10 tagacha rasm va video yuboriladi",
        ));
    }
    let row = shot::ActiveModel {
        album_id: Set(album_id),
        video: Set(f.video),
        size: Set(f.size),
        width: Set(f.width.clamp(0, 10_000)),
        height: Set(f.height.clamp(0, 10_000)),
        secs: Set(f.secs.clamp(0, 36_000)),
        error: Set(String::new()),
        at: Set(Utc::now()),
        ..Default::default()
    };
    let row = row.insert(&txn).await?;
    txn.commit().await?;
    Ok(Json(row.id))
}

/// Lavha va uning albomi. Guruhga ruxsat ham shu yerda tekshiriladi.
async fn find(
    txn: &DatabaseTransaction,
    me: &Me,
    id: i64,
) -> Result<(shot::Model, album::Model), ApiError> {
    me.need(Area::Xabarlar, 1)?;
    let x = shot::Entity::find_by_id(id).one(txn).await?;
    let x = x.ok_or(ApiError::NotFound)?;
    let (a, _) = find_album(txn, me, x.album_id).await?;
    Ok((x, a))
}
async fn find_album(
    txn: &DatabaseTransaction,
    me: &Me,
    id: i64,
) -> Result<(album::Model, study_group::Model), ApiError> {
    me.need(Area::Xabarlar, 1)?;
    let a = album::Entity::find_by_id(id).one(txn).await?;
    let a = a.ok_or(ApiError::NotFound)?;
    let g = groups::find(txn, me, a.group_id).await?;
    Ok((a, g))
}
fn draft(a: &album::Model) -> Result<(), ApiError> {
    if a.sent_at.is_some() {
        return Err(ApiError::Conflict("Bu lavhalar yuborib bo'lingan"));
    }
    Ok(())
}

/// Qayta yuborilgan bo'lak o'zining o'rniga yoziladi: internet uzilsa, davom etaveradi.
#[utoipa::path(put, path = "/api/shots/{id}/parts/{n}", params(("id" = i64, Path), ("n" = i32, Path)), request_body(content = Vec<u8>, content_type = "application/octet-stream"), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn add_part(
    State(s): State<AppState>,
    me: Me,
    Path((id, n)): Path<(i64, i32)>,
    body: Bytes,
) -> Result<(), ApiError> {
    let check = async |txn: &DatabaseTransaction| {
        let (x, a) = find(txn, &me, id).await?;
        draft(&a)?;
        if x.file_id.is_some() {
            return Err(ApiError::Conflict("Bu fayl yuklab bo'lingan"));
        }
        Ok(x)
    };
    let txn = s.db.begin().await?;
    let x = check(&txn).await?;
    txn.commit().await?;
    let last = parts(x.size);
    let want = Ord::min(PART, x.size - (n - 1).clamp(0, last) * PART);
    let cover = x.video && n == COVER;
    if !cover && (!(1..=last).contains(&n) || i32::try_from(body.len()) != Ok(want)) {
        return Err(ApiError::Invalid("Fayl to'liq kelmadi, qayta tanlang"));
    }
    if cover && body.len() > 190_000 {
        return Err(ApiError::Invalid("Muqova juda katta"));
    }
    // MP4 va MOV shunday boshlanadi, boshqasini Telegram video deb ko'rsatmaydi.
    if x.video && n == 1 && body.get(4..8) != Some(&b"ftyp"[..]) {
        return Err(ApiError::Invalid("Video MP4 yoki MOV bo'lsin"));
    }
    let bytes = if x.video && !cover {
        body.to_vec()
    } else {
        clear_photo(body).await?
    };
    let row = shot_part::ActiveModel {
        shot_id: Set(id),
        n: Set(n),
        bytes: Set(bytes),
    };
    let again = OnConflict::columns([shot_part::Column::ShotId, shot_part::Column::N])
        .update_column(shot_part::Column::Bytes)
        .to_owned();
    // Rasm ochilayotganda olib tashlangan bo'lishi mumkin.
    let txn = groups::lock(&s.db).await?;
    check(&txn).await?;
    shot_part::Entity::insert(row)
        .on_conflict(again)
        .exec_without_returning(&txn)
        .await?;
    Ok(txn.commit().await?)
}

/// Kichik ko'rinishi. Ochiq havola emas: har safar kirish va guruhga ruxsat tekshiriladi.
#[utoipa::path(get, path = "/api/shots/{id}", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = Vec<u8>, content_type = "image/jpeg"), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn shot(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<impl IntoResponse, ApiError> {
    let txn = s.db.begin().await?;
    let (x, _) = find(&txn, &me, id).await?;
    let part = shot_part::Entity::find_by_id((id, first(&x)))
        .one(&txn)
        .await?;
    txn.commit().await?;
    let bytes = if let Some(p) = part {
        p.bytes
    } else {
        if x.thumb_id.is_empty() {
            return Err(ApiError::NotFound);
        }
        let bot = s.bot.as_ref().ok_or(ApiError::Telegram)?;
        bot.download(&x.thumb_id).await.map_err(|e| {
            tracing::warn!(shot = id, "lavha olinmadi: {e:?}");
            ApiError::Telegram
        })?
    };
    Ok(([(header::CONTENT_TYPE, "image/jpeg")], bytes))
}
#[utoipa::path(delete, path = "/api/shots/{id}", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn remove_shot(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    let txn = groups::lock(&s.db).await?;
    let (_, a) = find(&txn, &me, id).await?;
    draft(&a)?;
    drop_parts(&txn, id).await?;
    shot::Entity::delete_by_id(id).exec(&txn).await?;
    Ok(txn.commit().await?)
}
pub(crate) async fn drop_parts<C: ConnectionTrait>(db: &C, id: i64) -> Result<(), DbErr> {
    let own = shot_part::Entity::delete_many().filter(shot_part::Column::ShotId.eq(id));
    own.exec(db).await.map(|_| ())
}

#[derive(Deserialize, ToSchema)]
pub struct AlbumForm {
    pub note: String,
}
#[utoipa::path(put, path = "/api/albums/{id}", params(("id" = i64, Path)), request_body = AlbumForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_album(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<AlbumForm>,
) -> Result<(), ApiError> {
    // Boshqaruv belgilari bot matnida qalin va iqtibosni bildiradi.
    let note = f.note.replace("\r\n", "\n");
    let note = note.replace(|c: char| c.is_control() && c != '\n', "");
    let note = note.trim();
    // Rasm tagidagi yozuv Telegram'da 1024 belgidan oshmaydi, unga guruh va ismlar ham sig'sin.
    if note.encode_utf16().count() > 600 {
        return Err(ApiError::Invalid("Izoh 600 belgidan oshmasin"));
    }
    let txn = groups::lock(&s.db).await?;
    let (a, _) = find_album(&txn, &me, id).await?;
    draft(&a)?;
    let mut row: album::ActiveModel = a.into();
    row.note = Set(note.into());
    album::Entity::update(row).exec(&txn).await?;
    Ok(txn.commit().await?)
}

/// Tasdiqlangach chaqiriladi. Xabarlar navbatiga qo'yiladi, tarixi ham o'sha yerda.
#[utoipa::path(post, path = "/api/albums/{id}/send", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn send_album(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    // Navbat: ikki marta bosilsa, ikkinchisi yuborilganini ko'radi.
    let txn = groups::lock(&s.db).await?;
    let (a, g) = find_album(&txn, &me, id).await?;
    draft(&a)?;
    let own = shot::Entity::find().filter(shot::Column::AlbumId.eq(id));
    let own = own.all(&txn).await?;
    if own.is_empty() {
        return Err(ApiError::Conflict("Avval rasm yoki video qo'shing"));
    }
    if own.iter().any(|x| !x.error.is_empty()) {
        return Err(ApiError::Conflict("Yuklanmagan faylni olib tashlang"));
    }
    if own.iter().any(|x| x.file_id.is_none()) {
        return Err(ApiError::Conflict("Fayllar hali yuklanyapti, biroz kuting"));
    }
    let title = format!("{}, {}", g.name, day_text(a.day));
    let people = letter::share(&txn, &me, &a, format!("Lavhalar: {title}")).await?;
    let mut row: album::ActiveModel = a.into();
    row.sent_at = Set(Some(Utc::now()));
    album::Entity::update(row).exec(&txn).await?;
    let what = format!("Dars lavhalari yuborildi: {title}, {people} kishiga");
    audit::write(&txn, Some(&me), Kind::Add, what, vec![]).await?;
    Ok(txn.commit().await?)
}

/// To'liq kelgan, lekin hali Telegram'ga yuklanmagan birinchi lavha. Bir kunda ham to'liq kelmagani o'chiriladi.
pub(crate) async fn next<C: ConnectionTrait>(db: &C) -> Result<Option<shot::Model>, DbErr> {
    let wait = shot::Entity::find()
        .filter(shot::Column::FileId.is_null())
        .filter(shot::Column::Error.eq(""))
        .order_by_asc(shot::Column::Id);
    for x in wait.all(db).await? {
        let got = shot_part::Entity::find()
            .filter(shot_part::Column::ShotId.eq(x.id))
            .filter(shot_part::Column::N.gte(1));
        if got.count(db).await? == u64::try_from(parts(x.size)).unwrap_or(0) {
            return Ok(Some(x));
        }
        if x.at < Utc::now() - chrono::Duration::days(1) {
            drop_parts(db, x.id).await?;
            shot::Entity::delete_by_id(x.id).exec(db).await?;
        }
    }
    Ok(None)
}
/// Fayl Telegram'ga bo'laklab uzatiladi: 50 MB video ham xotirada bitta bo'lakcha joy oladi.
pub(crate) async fn whole(db: &DatabaseConnection, x: &shot::Model) -> Result<Part, DbErr> {
    if !x.video {
        // Rasm bitta bo'lak va qayta yozilgani uchun hajmi boshqacha.
        let part = shot_part::Entity::find_by_id((x.id, 1)).one(db).await?;
        return Ok(Part::bytes(part.map(|p| p.bytes).unwrap_or_default()));
    }
    let (db, id, last) = (db.clone(), x.id, parts(x.size));
    let flow = try_unfold(1, move |n| {
        let db = db.clone();
        async move {
            if n > last {
                return Ok(None);
            }
            let part = shot_part::Entity::find_by_id((id, n)).one(&db).await?;
            // Shu orada olib tashlangan bo'lsa, yuklash to'xtaydi.
            let part = part.ok_or(DbErr::RecordNotFound("lavha bo'lagi".into()))?;
            Ok::<_, DbErr>(Some((part.bytes, n + 1)))
        }
    });
    let size = u64::try_from(x.size).unwrap_or(0);
    let flow = reqwest::Body::wrap_stream(flow);
    Ok(Part::stream_with_length(flow, size))
}
pub(crate) async fn cover<C: ConnectionTrait>(
    db: &C,
    x: &shot::Model,
) -> Result<Option<Vec<u8>>, DbErr> {
    let part = shot_part::Entity::find_by_id((x.id, COVER)).one(db).await?;
    Ok(part.map(|p| p.bytes))
}

#[test]
fn counts_parts() {
    assert_eq!(parts(1), 1);
    assert_eq!(parts(PART), 1);
    assert_eq!(parts(PART + 1), 2);
    assert_eq!(parts(LIMIT), 56);
}
