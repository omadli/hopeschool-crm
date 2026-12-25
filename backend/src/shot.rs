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
use chrono::{DateTime, NaiveDate, Utc};
use futures_util::stream::try_unfold;
use reqwest::multipart::Part;
use sea_orm::{
    ActiveValue::Set, DatabaseTransaction, QueryOrder, QuerySelect, TransactionTrait,
    entity::prelude::*, sea_query::OnConflict,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind},
    auth::{Area, Me, parse_can},
    bot::{Bot, Fail},
    entity::{album, role, shot, shot_part, staff, study_group},
    groups, letter,
    look::{BOLD, quote},
    notice,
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

/// Saqlash: hamma o'qituvchi va lavha yubora oladigan xodim.
fn may(me: &Me) -> Result<(), ApiError> {
    (me.is_teacher() || me.can_share())
        .then_some(())
        .ok_or(ApiError::Forbidden)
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
    pub saved_at: Option<DateTime<Utc>>,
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
    may(&me)?;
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
        saved_at: a.saved_at,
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
    may(&me)?;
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
        let id = a.id;
        touch(&txn, &me, a).await?;
        id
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
    may(me)?;
    let a = album::Entity::find_by_id(id).one(txn).await?;
    let a = a.ok_or(ApiError::NotFound)?;
    let g = groups::find(txn, me, a.group_id).await?;
    Ok((a, g))
}
/// O'qituvchi saqlaganini o'zgartirsa, yana "Saqlash"ni bosadi: administrator chala narsani ko'rmaydi.
async fn touch(txn: &DatabaseTransaction, me: &Me, a: album::Model) -> Result<(), DbErr> {
    if me.can_share() || a.saved_at.is_none() {
        return Ok(());
    }
    let mut row: album::ActiveModel = a.into();
    row.saved_at = Set(None);
    row.tell = Set(false);
    album::Entity::update(row).exec(txn).await.map(|_| ())
}
fn draft(a: &album::Model) -> Result<(), ApiError> {
    if a.sent_at.is_some() {
        return Err(ApiError::Conflict("Bu lavhalar allaqachon yuborilgan"));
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

#[derive(Deserialize, IntoParams)]
pub struct Look {
    /// Rasmning o'zi. Videoda faqat muqova
    pub full: Option<bool>,
}
/// Kichik ko'rinishi. Ochiq havola emas: har safar kirish va guruhga ruxsat tekshiriladi.
#[utoipa::path(get, path = "/api/shots/{id}", params(("id" = i64, Path), Look), responses((status = 200, description = "Bajarildi", body = Vec<u8>, content_type = "image/jpeg"), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn shot(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Query(look): Query<Look>,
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
        let big = x.file_id.filter(|_| look.full == Some(true) && !x.video);
        let file = big.unwrap_or(x.thumb_id);
        if file.is_empty() {
            return Err(ApiError::NotFound);
        }
        let bot = s.bot.as_ref().ok_or(ApiError::Telegram)?;
        bot.download(&file).await.map_err(|e| {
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
    touch(&txn, &me, a).await?;
    Ok(txn.commit().await?)
}
pub(crate) async fn drop_parts<C: ConnectionTrait>(db: &C, id: i64) -> Result<(), DbErr> {
    let own = shot_part::Entity::delete_many().filter(shot_part::Column::ShotId.eq(id));
    own.exec(db).await.map(|_| ())
}

#[derive(Deserialize, ToSchema)]
pub struct AlbumForm {
    pub note: String,
    /// Ekranda ko'rinib turgan lavhalar: shu orada o'zgargan bo'lsa, ko'rilmagani ketib qolmaydi
    pub shots: Vec<i64>,
}
impl AlbumForm {
    fn note(&self) -> Result<String, ApiError> {
        // Boshqaruv belgilari bot matnida qalin va iqtibosni bildiradi.
        let note = self.note.replace("\r\n", "\n");
        let note = note.replace(|c: char| c.is_control() && c != '\n', "");
        let note = note.trim();
        // Rasm tagidagi yozuv Telegram'da 1024 belgidan oshmaydi, unga guruh va ismlar ham sig'sin.
        if note.encode_utf16().count() > 600 {
            return Err(ApiError::Invalid("Izoh 600 belgidan oshmasin"));
        }
        Ok(note.into())
    }
}
/// Saqlashga ham, yuborishga ham yaraydigan albom.
async fn checked(
    txn: &DatabaseTransaction,
    me: &Me,
    id: i64,
    f: &AlbumForm,
) -> Result<(album::Model, study_group::Model, Vec<shot::Model>), ApiError> {
    let (a, g) = find_album(txn, me, id).await?;
    draft(&a)?;
    let own = shot::Entity::find().filter(shot::Column::AlbumId.eq(id));
    let own = own.order_by_asc(shot::Column::Id).all(txn).await?;
    if own.is_empty() {
        return Err(ApiError::Conflict("Avval rasm yoki video qo'shing"));
    }
    if !own.iter().map(|x| x.id).eq(f.shots.iter().copied()) {
        return Err(ApiError::Conflict(
            "Shu orada lavhalar o'zgardi. Sahifani yangilab, qayta ko'ring",
        ));
    }
    if own.iter().any(|x| !x.error.is_empty()) {
        return Err(ApiError::Conflict("Yuklanmagan faylni olib tashlang"));
    }
    Ok((a, g, own))
}

/// Yuborishga ruxsati bo'lmagan o'qituvchi saqlasa, administratorga xabar boradi.
#[utoipa::path(put, path = "/api/albums/{id}", params(("id" = i64, Path)), request_body = AlbumForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_album(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<AlbumForm>,
) -> Result<(), ApiError> {
    let note = f.note()?;
    let txn = groups::lock(&s.db).await?;
    let (a, ..) = checked(&txn, &me, id, &f).await?;
    // Ikki marta bosilsa, administratorga ikkinchi xabar ketmaydi.
    let same = a.saved_at.is_some() && a.note == note;
    let tell = if same { a.tell } else { !me.can_share() };
    let mut row: album::ActiveModel = a.into();
    row.note = Set(note);
    row.saved_at = Set(Some(Utc::now()));
    row.tell = Set(tell);
    album::Entity::update(row).exec(&txn).await?;
    Ok(txn.commit().await?)
}

/// Tasdiqlangach chaqiriladi. Xabarlar navbatiga qo'yiladi, tarixi ham o'sha yerda.
#[utoipa::path(post, path = "/api/albums/{id}/send", params(("id" = i64, Path)), request_body = AlbumForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn send_album(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<AlbumForm>,
) -> Result<(), ApiError> {
    if !me.can_share() {
        return Err(ApiError::Forbidden);
    }
    let note = f.note()?;
    // Navbat: ikki marta bosilsa, ikkinchisi yuborilganini ko'radi.
    let txn = groups::lock(&s.db).await?;
    let (mut a, g, own) = checked(&txn, &me, id, &f).await?;
    if own.iter().any(|x| x.file_id.is_none()) {
        return Err(ApiError::Conflict("Fayllar hali yuklanyapti, biroz kuting"));
    }
    a.note = note;
    let title = format!("{}, {}", g.name, day_text(a.day));
    let people = letter::share(&txn, &me, &a, format!("Lavhalar: {title}")).await?;
    let note = a.note.clone();
    let mut row: album::ActiveModel = a.into();
    row.note = Set(note);
    row.sent_at = Set(Some(Utc::now()));
    row.tell = Set(false);
    album::Entity::update(row).exec(&txn).await?;
    let what = format!("Dars lavhalari yuborildi: {title}, {people} kishiga");
    audit::write(&txn, Some(&me), Kind::Add, what, vec![]).await?;
    Ok(txn.commit().await?)
}

#[derive(Serialize, ToSchema)]
pub struct WaitRow {
    pub id: i64,
    pub group_id: i64,
    pub group: String,
    pub day: NaiveDate,
    pub who: String,
    pub count: usize,
}
/// Saqlangan, lekin hali yuborilmagan lavhalar: yubora oladigan xodimga.
#[utoipa::path(get, path = "/api/shots", responses((status = 200, description = "Bajarildi", body = [WaitRow]), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn waiting(State(s): State<AppState>, me: Me) -> Result<Json<Vec<WaitRow>>, ApiError> {
    if !me.can_share() {
        return Err(ApiError::Forbidden);
    }
    let albums = album::Entity::find()
        .filter(album::Column::SavedAt.is_not_null())
        .filter(album::Column::SentAt.is_null())
        .filter(album::Column::GroupId.in_subquery(groups::visible(&me)))
        .order_by_asc(album::Column::SavedAt)
        .limit(50)
        .all(&s.db)
        .await?;
    let ids = albums.iter().map(|a| a.group_id);
    let names = study_group::Entity::find()
        .filter(study_group::Column::Id.is_in(ids))
        .all(&s.db)
        .await?;
    let names: BTreeMap<_, _> = names.into_iter().map(|g| (g.id, g.name)).collect();
    let all = shot::Entity::find()
        .filter(shot::Column::AlbumId.is_in(albums.iter().map(|a| a.id)))
        .all(&s.db)
        .await?;
    let rows = albums.into_iter().map(|a| WaitRow {
        count: all.iter().filter(|x| x.album_id == a.id).count(),
        group: names.get(&a.group_id).cloned().unwrap_or_default(),
        id: a.id,
        group_id: a.group_id,
        day: a.day,
        who: a.who,
    });
    Ok(Json(rows.filter(|r| r.count > 0).collect()))
}

/// Lavhalar tagidagi yozuv. `kids` va `who` bo'sh yoki yangi qatordan boshlanadi. Izoh 600 belgidan oshmaydi, shuning uchun 1024 ga sig'adi.
pub(crate) fn caption(kids: &str, place: &str, who: &str, note: &str) -> String {
    let note = if note.is_empty() {
        String::new()
    } else {
        format!("\n{}", quote(note))
    };
    format!("{BOLD}🖼 Darsdan lavhalar{kids}\n📚 {place}{who}{note}")
}
/// O'qituvchi saqlagan lavhalarni yubora oladigan xodimlarga ko'rsatadi: albom, keyin ochish tugmasi.
pub async fn tell(db: &DatabaseConnection, bot: &Bot, now: DateTime<Utc>) -> Result<(), Fail> {
    let wait = album::Entity::find()
        .filter(album::Column::Tell.eq(true))
        .order_by_asc(album::Column::SavedAt);
    for a in wait.all(db).await? {
        let own = shot::Entity::find().filter(shot::Column::AlbumId.eq(a.id));
        let own = own.order_by_asc(shot::Column::Id).all(db).await?;
        if own
            .iter()
            .any(|x| x.file_id.is_none() && x.error.is_empty())
        {
            continue;
        }
        // Avval belgilanadi: dastur shu payt o'chsa, xabar ikki marta bormaydi, lavha saytda baribir turadi.
        let told = async |tell: bool| {
            album::Entity::update_many()
                .col_expr(album::Column::Tell, Expr::value(tell))
                .filter(album::Column::Id.eq(a.id))
                .filter(album::Column::SavedAt.eq(a.saved_at))
                .exec(db)
                .await
        };
        told(false).await?;
        let mut reached = false;
        let media: Vec<_> = own
            .into_iter()
            .filter_map(|x| {
                x.file_id.map(|file_id| notice::Media {
                    video: x.video,
                    file_id,
                })
            })
            .collect();
        let group = study_group::Entity::find_by_id(a.group_id).one(db).await?;
        let Some(group) = group.filter(|_| !media.is_empty()) else {
            continue;
        };
        let title = format!("{}, {}", group.name, day_text(a.day));
        let text = caption("", &title, "", &a.note);
        let ask = format!(
            "{BOLD}🔔 Yangi lavhalar tekshiruvingizni kutyapti\n\n👤 {}\n📚 {title}\n🖼 {} ta rasm va video\n\n⏳ Ota-onalarga hali yuborilmagan. Ko'rib chiqing, kerak bo'lsa o'zgartiring, keyin yuboring.",
            a.who,
            media.len()
        );
        let path = format!("/davomat?guruh={}&qism=lavha&kun={}", a.group_id, a.day);
        for to in readers(db, group.branch_id).await? {
            let sent = match notice::show(bot, || notice::plain(to, now), &media, &text).await {
                Ok(()) => {
                    let open = bot.open("Lavhalarni ochish", &path);
                    notice::send(bot, to, &ask, &[], open, now).await
                }
                e => e,
            };
            match sent {
                Err(Fail::Refused(why)) => notice::refused(db, to, &why).await?,
                // Hali hech kimga yetmagan: keyingi aylanishda qaytadan.
                Err(e) if !reached => {
                    told(true).await?;
                    return Err(e);
                }
                Err(e) => tracing::warn!("lavha xabari ketmadi: {e:?}"),
                Ok(()) => reached = true,
            }
        }
    }
    Ok(())
}
/// Shu filialning lavhalarini yubora oladigan, davomat sahifasi ochiq xodimlarning Telegram'i.
async fn readers(db: &DatabaseConnection, branch: i64) -> Result<Vec<i64>, DbErr> {
    let roles = role::Entity::find().all(db).await?;
    let fit = |r: &&role::Model| {
        let can = parse_can(&r.can);
        let sees = |a| can.get(&a).is_some_and(|v| *v >= 1);
        match r.key.as_deref() {
            Some("owner") => true,
            Some("teacher") => false,
            _ => sees(Area::Xabarlar) && sees(Area::Davomat),
        }
    };
    let people = staff::Entity::find()
        .filter(staff::Column::RoleId.is_in(roles.iter().filter(fit).map(|r| r.id)))
        .filter(staff::Column::ArchivedAt.is_null())
        .all(db)
        .await?;
    let mut chats = vec![];
    for p in people {
        if p.branch_id.is_none_or(|b| b == branch) {
            chats.extend(notice::staff_chats(db, p.id).await?);
        }
    }
    Ok(chats)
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
