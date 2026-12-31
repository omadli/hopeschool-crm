//! Markaz ma'lumoti, filiallar va sozlanadigan ro'yxatlar.
use std::collections::{BTreeMap, BTreeSet};

use axum::{
    Json,
    extract::{Path, State},
};
use chrono::Utc;
use sea_orm::{
    ActiveValue::Set, DatabaseConnection, DatabaseTransaction, QueryOrder, TransactionTrait,
    entity::prelude::*, sea_query::OnConflict,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, Archive, ErrorBody,
    audit::{self, Kind, diff},
    auth::{Area, Me},
    clean,
    entity::{branch, list_item, room, setting, staff, study_group},
    groups,
};

// --- markaz ---
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(default)]
pub struct Center {
    pub name: String,
    pub phone: String,
    pub phone2: String,
    pub hours: String,
    pub site: String,
    pub channel: String,
    pub group: String,
    /// blue | teal | violet | pink
    pub color: String,
    /// Shuncha darsga kelgach, mas'ulga «qabul qilasizmi» eslatmasi tushadi
    pub trial_lessons: u8,
}
impl Default for Center {
    fn default() -> Self {
        let empty = String::new;
        Self {
            name: "Hope School".into(),
            phone: empty(),
            phone2: empty(),
            hours: empty(),
            site: empty(),
            channel: empty(),
            group: empty(),
            color: "blue".into(),
            trial_lessons: 3,
        }
    }
}
pub(crate) async fn load_center<C: ConnectionTrait>(db: &C) -> Result<Center, DbErr> {
    let row = setting::Entity::find_by_id("center").one(db).await?;
    Ok(row
        .and_then(|r| serde_json::from_str(&r.value).ok())
        .unwrap_or_default())
}

/// Ochiq: kirish sahifasi ham nomi va rangini ko'rsatadi.
#[utoipa::path(get, path = "/api/center", responses((status = 200, description = "Bajarildi", body = Center)))]
pub async fn center(State(s): State<AppState>) -> Result<Json<Center>, ApiError> {
    Ok(Json(load_center(&s.db).await?))
}

/// Havola bosiladi, shuning uchun `javascript:` kabi manzil o'tmasin.
pub(crate) fn link(text: &str) -> Result<String, ApiError> {
    let text = text.trim();
    if text.is_empty() || (text.starts_with("https://") && text.len() <= 300) {
        return Ok(text.into());
    }
    Err(ApiError::Invalid("Havola https:// bilan boshlansin"))
}
fn phone(text: &str) -> Result<String, ApiError> {
    if text.trim().is_empty() {
        return Ok(String::new());
    }
    crate::auth::parse_phone(text)
}

#[utoipa::path(put, path = "/api/center", request_body = Center, responses((status = 200, description = "Bajarildi"), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_center(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<Center>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    if !["blue", "teal", "violet", "pink"].contains(&form.color.as_str()) {
        return Err(ApiError::Invalid("Rangni ro'yxatdan tanlang"));
    }
    if !(1..=30).contains(&form.trial_lessons) {
        return Err(ApiError::Invalid("Sinov darslari 1 dan 30 gacha bo'ladi"));
    }
    let new = Center {
        name: clean(&form.name, 60, "Markaz nomini yozing")?,
        phone: phone(&form.phone)?,
        phone2: phone(&form.phone2)?,
        hours: form.hours.trim().chars().take(100).collect(),
        site: link(&form.site)?,
        channel: link(&form.channel)?,
        group: link(&form.group)?,
        color: form.color,
        trial_lessons: form.trial_lessons,
    };
    let txn = s.db.begin().await?;
    let old = load_center(&txn).await?;
    let changes = diff([
        ("Nomi", &old.name, &new.name),
        ("Telefon", &old.phone, &new.phone),
        ("Ikkinchi telefon", &old.phone2, &new.phone2),
        ("Ish vaqti", &old.hours, &new.hours),
        ("Sayt", &old.site, &new.site),
        ("Kanal", &old.channel, &new.channel),
        ("Guruh", &old.group, &new.group),
        (
            "Asosiy rang",
            color_name(&old.color),
            color_name(&new.color),
        ),
        (
            "Sinov darslari soni",
            &old.trial_lessons.to_string(),
            &new.trial_lessons.to_string(),
        ),
    ]);
    if changes.is_empty() {
        return Ok(());
    }
    setting::Entity::insert(setting::ActiveModel {
        key: Set("center".into()),
        value: Set(serde_json::to_string(&new).expect("JSON")),
    })
    .on_conflict(
        OnConflict::column(setting::Column::Key)
            .update_column(setting::Column::Value)
            .to_owned(),
    )
    .exec_without_returning(&txn)
    .await?;
    audit::write(
        &txn,
        Some(&me),
        Kind::Edit,
        "Markaz sozlamalari".into(),
        changes,
    )
    .await?;
    Ok(txn.commit().await?)
}

// --- filiallar ---
#[derive(Serialize, ToSchema)]
pub struct BranchRow {
    pub id: i64,
    pub name: String,
    pub address: String,
    pub map_url: String,
    pub rooms: Vec<RoomRow>,
    pub archived: bool,
}
#[derive(Clone, Serialize, Deserialize, ToSchema)]
pub struct RoomRow {
    /// Yangi xonada bo'sh
    pub id: Option<i64>,
    pub name: String,
}
/// Nomlar har joyda kerak, shuning uchun hamma xodim ko'radi.
#[utoipa::path(get, path = "/api/branches", responses((status = 200, description = "Bajarildi", body = [BranchRow])))]
pub async fn branches(State(s): State<AppState>, _: Me) -> Result<Json<Vec<BranchRow>>, ApiError> {
    let mut rooms: BTreeMap<i64, Vec<RoomRow>> = BTreeMap::new();
    let all = room::Entity::find()
        .filter(room::Column::ArchivedAt.is_null())
        .order_by_asc(room::Column::Id);
    for r in all.all(&s.db).await? {
        let (id, name) = (Some(r.id), r.name);
        rooms
            .entry(r.branch_id)
            .or_default()
            .push(RoomRow { id, name });
    }
    let rows = branch::Entity::find()
        .order_by_asc(branch::Column::Id)
        .all(&s.db)
        .await?
        .into_iter()
        .map(|b| BranchRow {
            rooms: rooms.remove(&b.id).unwrap_or_default(),
            id: b.id,
            name: b.name,
            address: b.address,
            map_url: b.map_url,
            archived: b.archived_at.is_some(),
        });
    Ok(Json(rows.collect()))
}

#[derive(Deserialize, ToSchema)]
pub struct BranchForm {
    pub name: String,
    pub address: String,
    pub map_url: String,
    /// Ro'yxatda qolmagan xona arxivga tushadi
    pub rooms: Vec<RoomRow>,
}
/// Xonalarni formaga tenglashtiradi. Dars rejalashtirilgan xona olib tashlanmaydi.
async fn save_rooms(
    txn: &DatabaseTransaction,
    branch_id: i64,
    form: &[RoomRow],
) -> Result<Vec<String>, ApiError> {
    if form.len() > 50 {
        return Err(ApiError::Invalid("Xonalar juda ko'p"));
    }
    let mut names = BTreeSet::new();
    let mut want = vec![];
    for r in form {
        let name = clean(&r.name, 40, "Xona nomini yozing")?;
        if !names.insert(name.to_lowercase()) {
            return Err(ApiError::Conflict("Ikkita xonaning nomi bir xil"));
        }
        want.push((r.id, name));
    }
    let old = room::Entity::find()
        .filter(room::Column::BranchId.eq(branch_id))
        .filter(room::Column::ArchivedAt.is_null())
        .all(txn)
        .await?;
    if want
        .iter()
        .any(|(id, _)| id.is_some_and(|id| !old.iter().any(|o| o.id == id)))
    {
        return Err(ApiError::Conflict("Xona topilmadi, sahifani yangilang"));
    }
    let gone = old
        .iter()
        .filter(|o| !want.iter().any(|w| w.0 == Some(o.id)));
    let mut changes = vec![];
    let table = groups::load(txn).await?;
    for r in gone {
        if let Some(name) = table.uses_room(r.id) {
            return Err(ApiError::Refused(format!(
                "«{}»da «{name}» guruhining darsi bor, avval uni boshqa xonaga o'tkazing",
                r.name
            )));
        }
        changes.push(format!("Xona olib tashlandi: {}", r.name));
        let mut row: room::ActiveModel = r.clone().into();
        row.archived_at = Set(Some(Utc::now()));
        room::Entity::update(row).exec(txn).await?;
    }
    for (id, name) in want {
        match old.iter().find(|o| Some(o.id) == id) {
            Some(o) if o.name == name => {}
            Some(o) => {
                changes.push(format!("Xona: {} → {name}", o.name));
                let mut row: room::ActiveModel = o.clone().into();
                row.name = Set(name);
                room::Entity::update(row).exec(txn).await?;
            }
            None => {
                changes.push(format!("Xona qo'shildi: {name}"));
                room::Entity::insert(room::ActiveModel {
                    branch_id: Set(branch_id),
                    name: Set(name),
                    ..Default::default()
                })
                .exec(txn)
                .await?;
            }
        }
    }
    Ok(changes)
}
async fn free_branch(txn: &DatabaseTransaction, name: &str, id: i64) -> Result<(), ApiError> {
    let taken = branch::Entity::find()
        .filter(branch::Column::ArchivedAt.is_null())
        .filter(branch::Column::Id.ne(id))
        .filter(audit::same(branch::Column::Name, name));
    if taken.count(txn).await? > 0 {
        return Err(ApiError::Conflict("Bunday filial bor"));
    }
    Ok(())
}
async fn find_branch(txn: &DatabaseTransaction, id: i64) -> Result<branch::Model, ApiError> {
    branch::Entity::find_by_id(id)
        .one(txn)
        .await?
        .ok_or(ApiError::NotFound)
}

#[utoipa::path(post, path = "/api/branches", request_body = BranchForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_branch(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<BranchForm>,
) -> Result<Json<i64>, ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let name = clean(&form.name, 60, "Filial nomini yozing")?;
    let map_url = link(&form.map_url)?;
    let txn = groups::lock(&s.db).await?;
    free_branch(&txn, &name, 0).await?;
    let id = branch::Entity::insert(branch::ActiveModel {
        name: Set(name.clone()),
        address: Set(form.address.trim().chars().take(200).collect()),
        map_url: Set(map_url),
        ..Default::default()
    })
    .exec(&txn)
    .await?
    .last_insert_id;
    let rooms = save_rooms(&txn, id, &form.rooms).await?;
    audit::write(&txn, Some(&me), Kind::Add, format!("Filial: {name}"), rooms).await?;
    txn.commit().await?;
    Ok(Json(id))
}

#[utoipa::path(put, path = "/api/branches/{id}", params(("id" = i64, Path)), request_body = BranchForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_branch(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<BranchForm>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let name = clean(&form.name, 60, "Filial nomini yozing")?;
    let map_url = link(&form.map_url)?;
    let address: String = form.address.trim().chars().take(200).collect();
    let txn = groups::lock(&s.db).await?;
    let old = find_branch(&txn, id).await?;
    free_branch(&txn, &name, id).await?;
    let mut changes = diff([
        ("Nomi", &old.name, &name),
        ("Manzili", &old.address, &address),
        ("Xarita", &old.map_url, &map_url),
    ]);
    changes.extend(save_rooms(&txn, id, &form.rooms).await?);
    if changes.is_empty() {
        return Ok(());
    }
    audit::write(
        &txn,
        Some(&me),
        Kind::Edit,
        format!("Filial: {name}"),
        changes,
    )
    .await?;
    let mut row: branch::ActiveModel = old.into();
    row.name = Set(name);
    row.address = Set(address);
    row.map_url = Set(map_url);
    branch::Entity::update(row).exec(&txn).await?;
    Ok(txn.commit().await?)
}

#[utoipa::path(post, path = "/api/branches/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn archive_branch(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let txn = groups::lock(&s.db).await?;
    let row = find_branch(&txn, id).await?;
    if row.archived_at.is_some() == a.archived {
        return Ok(());
    }
    if a.archived {
        let busy = staff::Entity::find()
            .filter(staff::Column::BranchId.eq(id))
            .filter(staff::Column::ArchivedAt.is_null());
        if busy.count(&txn).await? > 0 {
            return Err(ApiError::Conflict(
                "Bu filialda xodim bor, avval uni boshqa filialga o'tkazing",
            ));
        }
        let busy = study_group::Entity::find()
            .filter(study_group::Column::BranchId.eq(id))
            .filter(study_group::Column::ArchivedAt.is_null());
        if busy.count(&txn).await? > 0 {
            return Err(ApiError::Conflict(
                "Bu filialda guruh bor, avval uni arxivga soling",
            ));
        }
    } else {
        free_branch(&txn, &row.name, id).await?;
    }
    let what = format!("Filial: {}", row.name);
    let mut row: branch::ActiveModel = row.into();
    row.archived_at = Set(a.archived.then(Utc::now));
    branch::Entity::update(row).exec(&txn).await?;
    audit::write(&txn, Some(&me), Kind::archived(a.archived), what, vec![]).await?;
    Ok(txn.commit().await?)
}

// --- ro'yxatlar ---
#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum List {
    Stages,
    Sources,
    Tags,
    Calls,
    Rejects,
    Methods,
    Costs,
    Discounts,
    Pauses,
    Replies,
    Messages,
}
impl List {
    fn key(self) -> String {
        format!("{self:?}").to_lowercase()
    }
    fn title(self) -> &'static str {
        match self {
            Self::Stages => "Lid bosqichi",
            Self::Sources => "Lid manbasi",
            Self::Tags => "Teg",
            Self::Calls => "Qo'ng'iroq natijasi",
            Self::Rejects => "Rad etish sababi",
            Self::Methods => "To'lov turi",
            Self::Costs => "Xarajat turi",
            Self::Discounts => "Chegirma turi",
            Self::Pauses => "Muzlatish sababi",
            Self::Replies => "Lidga tayyor javob",
            Self::Messages => "Tayyor xabar",
        }
    }
}
#[derive(Serialize, ToSchema)]
pub struct ItemRow {
    pub id: i64,
    pub list: List,
    /// Dastur mantig'i bog'langan: arxivlanmaydi
    pub key: Option<String>,
    pub name: String,
    pub color: Option<String>,
    pub value: Option<i32>,
    pub archived: bool,
}
async fn load_items(db: &DatabaseConnection) -> Result<Vec<ItemRow>, DbErr> {
    let rows = list_item::Entity::find()
        .order_by_asc(list_item::Column::Position)
        .order_by_asc(list_item::Column::Id)
        .all(db)
        .await?;
    Ok(rows
        .into_iter()
        .filter_map(|i| {
            Some(ItemRow {
                list: serde_json::from_value(i.list.into()).ok()?,
                id: i.id,
                key: i.key,
                name: i.name,
                color: i.color,
                value: i.value,
                archived: i.archived_at.is_some(),
            })
        })
        .collect())
}
#[utoipa::path(get, path = "/api/lists", responses((status = 200, description = "Bajarildi", body = [ItemRow])))]
pub async fn lists(State(s): State<AppState>, _: Me) -> Result<Json<Vec<ItemRow>>, ApiError> {
    Ok(Json(load_items(&s.db).await?))
}

#[derive(Deserialize, ToSchema)]
pub struct ItemForm {
    pub list: List,
    pub name: String,
    pub color: Option<String>,
    /// Bosqichda necha kun turishi mumkin yoki chegirma foizi
    pub value: Option<i32>,
}
const COLORS: [&str; 10] = [
    "brand", "cyan", "teal", "green", "yellow", "orange", "red", "pink", "violet", "gray",
];
impl ItemForm {
    fn check(&self) -> Result<String, ApiError> {
        let value_ok = match self.list {
            List::Discounts => self.value.is_none_or(|v| (1..=100).contains(&v)),
            List::Stages => self.value.is_none_or(|v| (1..=365).contains(&v)),
            _ => self.value.is_none(),
        };
        if !value_ok {
            return Err(ApiError::Invalid("Son noto'g'ri"));
        }
        let color = self.color.as_deref();
        if color.is_some_and(|c| !COLORS.contains(&c)) {
            return Err(ApiError::Invalid("Rangni ro'yxatdan tanlang"));
        }
        let long = matches!(self.list, List::Replies | List::Messages);
        clean(&self.name, if long { 500 } else { 60 }, "Nomini yozing")
    }
}
async fn free_item(
    txn: &DatabaseTransaction,
    list: &str,
    name: &str,
    id: i64,
) -> Result<(), ApiError> {
    let taken = list_item::Entity::find()
        .filter(list_item::Column::List.eq(list))
        .filter(list_item::Column::ArchivedAt.is_null())
        .filter(list_item::Column::Id.ne(id))
        .filter(audit::same(list_item::Column::Name, name));
    if taken.count(txn).await? > 0 {
        return Err(ApiError::Conflict("Bunday nom bor"));
    }
    Ok(())
}
async fn find_item(txn: &DatabaseTransaction, id: i64) -> Result<list_item::Model, ApiError> {
    list_item::Entity::find_by_id(id)
        .one(txn)
        .await?
        .ok_or(ApiError::NotFound)
}

#[utoipa::path(post, path = "/api/lists", request_body = ItemForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_item(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<ItemForm>,
) -> Result<Json<i64>, ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let name = form.check()?;
    let list = form.list.key();
    let txn = s.db.begin().await?;
    free_item(&txn, &list, &name, 0).await?;
    let last = list_item::Entity::find()
        .filter(list_item::Column::List.eq(&list))
        .order_by_desc(list_item::Column::Position)
        .one(&txn)
        .await?;
    let id = list_item::Entity::insert(list_item::ActiveModel {
        list: Set(list),
        name: Set(name.clone()),
        color: Set(form.color),
        value: Set(form.value),
        position: Set(last.map_or(0, |i| i.position + 1)),
        ..Default::default()
    })
    .exec(&txn)
    .await?
    .last_insert_id;
    let what = format!("{}: {name}", form.list.title());
    audit::write(&txn, Some(&me), Kind::Add, what, vec![]).await?;
    txn.commit().await?;
    Ok(Json(id))
}

#[utoipa::path(put, path = "/api/lists/{id}", params(("id" = i64, Path)), request_body = ItemForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_item(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<ItemForm>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let name = form.check()?;
    let txn = s.db.begin().await?;
    let old = find_item(&txn, id).await?;
    if old.list != form.list.key() {
        return Err(ApiError::Invalid("Ro'yxatini almashtirib bo'lmaydi"));
    }
    free_item(&txn, &old.list, &name, id).await?;
    let number = |v: Option<i32>| v.map_or(String::new(), |v| v.to_string());
    let changes = diff([
        ("Nomi", &old.name, &name),
        (
            "Rangi",
            old.color.as_deref().unwrap_or(""),
            form.color.as_deref().unwrap_or(""),
        ),
        ("Qiymati", &number(old.value), &number(form.value)),
    ]);
    if changes.is_empty() {
        return Ok(());
    }
    let what = format!("{}: {name}", form.list.title());
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    let mut row: list_item::ActiveModel = old.into();
    row.name = Set(name);
    row.color = Set(form.color);
    row.value = Set(form.value);
    list_item::Entity::update(row).exec(&txn).await?;
    Ok(txn.commit().await?)
}

#[utoipa::path(post, path = "/api/lists/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn archive_item(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let txn = s.db.begin().await?;
    let item = find_item(&txn, id).await?;
    if item.archived_at.is_some() == a.archived {
        return Ok(());
    }
    if item.key.is_some() {
        return Err(ApiError::Conflict(
            "Bu yozuv tizimga kerak, faqat nomini o'zgartirsa bo'ladi",
        ));
    }
    if !a.archived {
        free_item(&txn, &item.list, &item.name, id).await?;
    }
    let list: List =
        serde_json::from_value(item.list.clone().into()).map_err(|_| ApiError::NotFound)?;
    let what = format!("{}: {}", list.title(), item.name);
    let mut row: list_item::ActiveModel = item.into();
    row.archived_at = Set(a.archived.then(Utc::now));
    list_item::Entity::update(row).exec(&txn).await?;
    audit::write(&txn, Some(&me), Kind::archived(a.archived), what, vec![]).await?;
    Ok(txn.commit().await?)
}

#[derive(Deserialize, ToSchema)]
pub struct ItemOrder {
    pub list: List,
    pub ids: Vec<i64>,
}
#[utoipa::path(post, path = "/api/lists/order", request_body = ItemOrder, responses((status = 200, description = "Bajarildi"), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn order_items(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<ItemOrder>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    if form.ids.len() > 200 {
        return Err(ApiError::Invalid("Ro'yxat juda uzun"));
    }
    let txn = s.db.begin().await?;
    for (i, id) in form.ids.iter().enumerate() {
        list_item::Entity::update_many()
            .col_expr(list_item::Column::Position, Expr::value(i as i32))
            .filter(list_item::Column::Id.eq(*id))
            .filter(list_item::Column::List.eq(form.list.key()))
            .exec(&txn)
            .await?;
    }
    let what = format!("{}: tartibi o'zgardi", form.list.title());
    audit::write(&txn, Some(&me), Kind::Edit, what, vec![]).await?;
    Ok(txn.commit().await?)
}

/// Tarixda rang kodi emas, ekrandagi nomi ko'rinadi.
fn color_name(code: &str) -> &str {
    match code {
        "blue" => "Ko'k",
        "teal" => "Yashil",
        "violet" => "Binafsha",
        "pink" => "Olcha",
        other => other,
    }
}
