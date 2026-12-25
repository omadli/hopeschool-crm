//! hopeschool.uz bilan aloqa: arizalar saytdan keladi, kurs va aloqa ma'lumotini sayt shu yerdan oladi.
//! Sayt har so'rovni umumiy kalit bilan imzolaydi va javob olmasa qayta yuboradi.
use axum::{Json, body::Bytes, extract::State, http::HeaderMap};
use chrono::{DateTime, Utc};
use hmac::{Hmac, KeyInit, Mac};
use sea_orm::{ActiveValue::Set, QueryOrder, entity::prelude::*};
use serde::{Deserialize, Serialize};
use sha2::Sha256;
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, ErrorBody,
    auth::parse_phone,
    entity::{branch, course, site_lead},
    groups, lead, settings,
    telegram::same,
};

#[derive(Deserialize, ToSchema)]
pub struct SiteLead {
    /// Arizaning saytdagi raqami va vaqti: shu bilan ikkinchi marta yozilmaydi.
    /// Sayt bazasi tiklansa raqam takrorlanadi, vaqti esa yo'q.
    pub id: String,
    pub name: String,
    pub phone: String,
    #[serde(default)]
    pub note: String,
    /// Kurs va manba nomi: ikki tizimda raqami har xil
    #[serde(default)]
    pub course: String,
    #[serde(default)]
    pub source: String,
    #[serde(default)]
    pub source_name: String,
    #[serde(default)]
    pub ad: String,
    /// Ariza qoldirilgan payt, unix soniya: kechikib kelsa ham asl sanasi turadi
    pub at: i64,
}
/// `X-Imzo: <unix vaqt>.<hmac-sha256(kalit, "vaqt.tana")>`. Besh daqiqadan keyin eskiradi.
fn signed(key: &str, given: &str, body: &[u8], now: i64) -> bool {
    let Some((at, sign)) = given.split_once('.') else {
        return false;
    };
    if !at
        .parse::<i64>()
        .is_ok_and(|t| (now - 300..=now + 300).contains(&t))
    {
        return false;
    }
    let mac = Hmac::<Sha256>::new_from_slice(key.as_bytes()).expect("har qanday uzunlik");
    let own = mac.chain_update(at).chain_update(b".").chain_update(body);
    let own = own.finalize().into_bytes();
    let own: String = own.iter().map(|b| format!("{b:02x}")).collect();
    same(sign.as_bytes(), own.as_bytes())
}
fn check(s: &AppState, headers: &HeaderMap, body: &[u8]) -> Result<(), ApiError> {
    let given = headers.get("x-imzo").and_then(|v| v.to_str().ok());
    let now = Utc::now().timestamp();
    match s.site_key.as_deref().zip(given) {
        Some((key, given)) if signed(key, given, body, now) => Ok(()),
        _ => Err(ApiError::Forbidden),
    }
}
fn cut(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}
/// Saytda ʻ, CRM'da oddiy ' yoziladi.
fn plain(name: &str) -> String {
    name.trim()
        .to_lowercase()
        .replace(['ʻ', 'ʼ', '‘', '’', '`'], "'")
}

#[utoipa::path(post, path = "/api/open/site", request_body = SiteLead, responses((status = 200, description = "Yozildi yoki oldin yozilgan"), (status = 403, description = "Imzo noto'g'ri", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn from_site(
    State(s): State<AppState>,
    headers: HeaderMap,
    body: Bytes,
) -> Result<(), ApiError> {
    check(&s, &headers, &body)?;
    let f: SiteLead =
        serde_json::from_slice(&body).map_err(|_| ApiError::Invalid("Ariza tushunarsiz"))?;
    let phone = parse_phone(&f.phone)?;
    if f.id.is_empty() || f.id.len() > 64 {
        return Err(ApiError::Invalid("Ariza raqami noto'g'ri"));
    }

    let at = DateTime::from_timestamp(f.at, 0).filter(|at| at.timestamp() > 0);
    let at = at.ok_or(ApiError::Invalid("Ariza vaqti noto'g'ri"))?;

    let txn = groups::lock(&s.db).await?;
    let seen = site_lead::Entity::find().filter(site_lead::Column::SiteId.eq(f.id.as_str()));
    if seen.count(&txn).await? > 0 {
        return Ok(());
    }
    let author = lead::owner(&txn).await?;
    let author_id = author.ok_or(ApiError::Conflict("CRM'da hali rahbar yo'q"))?;
    // Topilmagan nom yo'qolmaydi: lid tarixiga yoziladi.
    let mut told = vec![];
    let courses = course::Entity::find().filter(course::Column::ArchivedAt.is_null());
    let mut courses = courses.all(&txn).await?.into_iter();
    let course = courses.find(|c| plain(&c.name) == plain(&f.course));
    if !f.course.trim().is_empty() {
        told.push(format!("Kursi: {}", cut(&f.course, 140)));
    }
    let sources = lead::items(&txn, "sources").await?;
    let source = sources
        .iter()
        .filter(|x| x.archived_at.is_none())
        .find(|x| {
            x.key.as_deref() == Some(f.source.as_str()) || plain(&x.name) == plain(&f.source_name)
        });
    if source.is_none() && !f.source_name.trim().is_empty() {
        told.push(format!("Manbasi: {}", cut(&f.source_name, 80)));
    }
    if !f.ad.trim().is_empty() {
        told.push(format!("Reklama: {}", cut(&f.ad, 60)));
    }
    let came = lead::Came {
        title: "hopeschool.uz".into(),
        name: Some(cut(&f.name, 80))
            .filter(|n| !n.is_empty())
            .unwrap_or_else(|| "Ismsiz".into()),
        phone,
        parent_name: String::new(),
        parent_phone: None,
        note: cut(&f.note, 1000),
        told,
        course_id: course.map(|c| c.id),
        branch_id: None,
        source_id: source.map(|x| x.id),
        said_source: None,
        stage_id: None,
        staff_id: None,
        mins: 0,
        merge: true,
        at: at.min(Utc::now()),
        author_id,
    };
    let lead_id = lead::receive(&txn, came).await?;
    site_lead::Entity::insert(site_lead::ActiveModel {
        site_id: Set(f.id),
        lead_id: Set(lead_id),
        at: Set(Utc::now()),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    Ok(txn.commit().await?)
}

#[derive(Serialize, ToSchema)]
pub struct SiteCourse {
    pub id: i64,
    pub name: String,
    pub price: Option<i64>,
    /// Arxivdagi yoki saytdan olingan kurs ham boradi: sayt uni yashirishi kerak
    pub shown: bool,
}
#[derive(Serialize, ToSchema)]
pub struct SiteBranch {
    pub id: i64,
    pub name: String,
    pub address: String,
    pub map_url: String,
}
/// Saytda ko'rinadigan ma'lumot. Ichki izohlar va xonalar bu yerga qo'shilmaydi.
#[derive(Serialize, ToSchema)]
pub struct SiteInfo {
    pub phone: String,
    pub phone2: String,
    pub hours: String,
    pub channel: String,
    pub group: String,
    pub courses: Vec<SiteCourse>,
    pub branches: Vec<SiteBranch>,
}
#[utoipa::path(get, path = "/api/open/site", responses((status = 200, description = "Bajarildi", body = SiteInfo), (status = 403, description = "Imzo noto'g'ri", body = ErrorBody)))]
pub async fn for_site(
    State(s): State<AppState>,
    headers: HeaderMap,
) -> Result<Json<SiteInfo>, ApiError> {
    check(&s, &headers, b"")?;
    let c = settings::load_center(&s.db).await?;
    let courses = course::Entity::find().order_by_asc(course::Column::Id);
    let courses = courses.all(&s.db).await?.into_iter();
    let branches = branch::Entity::find()
        .filter(branch::Column::ArchivedAt.is_null())
        .order_by_asc(branch::Column::Id);
    let branches = branches.all(&s.db).await?.into_iter();
    Ok(Json(SiteInfo {
        phone: c.phone,
        phone2: c.phone2,
        hours: c.hours,
        channel: c.channel,
        group: c.group,
        courses: courses
            .map(|c| SiteCourse {
                shown: c.on_site && c.archived_at.is_none(),
                id: c.id,
                name: c.name,
                price: c.price,
            })
            .collect(),
        branches: branches
            .map(|b| SiteBranch {
                id: b.id,
                name: b.name,
                address: b.address,
                map_url: b.map_url,
            })
            .collect(),
    }))
}
