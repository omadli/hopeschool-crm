//! Xodimlar, rollar va kirishlar tarixi. O'zgartirish faqat rahbarda: hech kim o'ziga huquq qo'sha olmaydi.
use std::collections::{BTreeMap, BTreeSet};

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, DatabaseTransaction, ExprTrait, QueryOrder, QuerySelect,
    QueryTrait, TransactionTrait, entity::prelude::*,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, Archive, ErrorBody,
    audit::{self, Kind, diff},
    auth::{self, Area, Can, Me, parse_can},
    clean,
    entity::{account, branch, login, role, session, staff},
    groups,
};

/// Nomi, uch darajalimi, o'qituvchida ham bormi.
fn about(area: Area) -> (&'static str, bool, bool) {
    match area {
        Area::Lidlar => ("Lidlar", true, false),
        Area::Marketing => ("Marketing", false, false),
        Area::Davomat => ("Davomat", true, true),
        Area::Oquvchilar => ("O'quvchilar", true, true),
        Area::Guruhlar => ("Guruhlar", true, false),
        Area::Oqituvchilar => ("O'qituvchilar", true, false),
        Area::Tolovlar => ("To'lovlar va qarz", true, false),
        Area::Kassa => ("Kassa", false, false),
        Area::Moliya => ("Kirim va chiqim", false, false),
        Area::Xabarlar => ("Xabar yuborish", false, true),
        Area::Sozlamalar => ("Sozlamalar va bot", false, false),
        Area::Tarix => ("Tarix va kirishlar", false, false),
        Area::Telefon => ("Telefonlar", false, true),
        Area::Maosh => ("Maoshlar", false, true),
        Area::Kochir => ("Dars ko'chirish", false, true),
        Area::Chegirma => ("Chegirma", false, false),
        Area::Muzlat => ("Muzlatish", false, false),
        Area::Arxiv => ("Arxiv", false, false),
        Area::Excel => ("Excel", false, true),
        Area::Topshir => ("Topshiriq berish", false, false),
    }
}
fn level(area: Area, n: u8) -> &'static str {
    match (about(area).1, n) {
        (_, 0) => "yo'q",
        (true, 1) => "ko'radi",
        (true, _) => "o'zgartiradi",
        (false, _) => "ha",
    }
}

// --- xodimlar ---
#[derive(Serialize, ToSchema)]
pub struct StaffRow {
    pub id: i64,
    pub name: String,
    pub phone: String,
    pub role_id: i64,
    pub branch_id: Option<i64>,
    pub telegram: bool,
    /// Hali birinchi parolini almashtirmagan
    pub must_change: bool,
    /// O'qituvchi lavhalarni ota-onalarga o'zi yuboradi
    pub shares: bool,
    pub archived: bool,
}
#[utoipa::path(get, path = "/api/staff", responses((status = 200, description = "Bajarildi", body = [StaffRow]), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn people(State(s): State<AppState>, me: Me) -> Result<Json<Vec<StaffRow>>, ApiError> {
    me.owner()?;
    let people = staff::Entity::find()
        .order_by_asc(staff::Column::Id)
        .all(&s.db)
        .await?;
    let mut accounts: BTreeMap<_, _> = account::Entity::find()
        .filter(account::Column::Id.is_in(people.iter().map(|p| p.account_id)))
        .all(&s.db)
        .await?
        .into_iter()
        .map(|a| (a.id, a))
        .collect();
    let rows = people.into_iter().filter_map(|p| {
        let a = accounts.remove(&p.account_id)?;
        Some(StaffRow {
            id: p.id,
            name: p.name,
            phone: a.phone,
            role_id: p.role_id,
            branch_id: p.branch_id,
            telegram: a.telegram_id.is_some(),
            must_change: a.must_change,
            shares: p.shares,
            archived: p.archived_at.is_some(),
        })
    });
    Ok(Json(rows.collect()))
}

#[derive(Deserialize, ToSchema)]
pub struct StaffForm {
    pub name: String,
    pub phone: String,
    pub role_id: i64,
    /// Bo'sh: hamma filial
    pub branch_id: Option<i64>,
    /// Yangi xodimda majburiy. Tahrirlashda berilsa, parol yangilanadi va xodim qayta kiradi.
    pub password: Option<String>,
    #[serde(default)]
    pub shares: bool,
}
struct Place {
    role: role::Model,
    branch: Option<branch::Model>,
    shares: bool,
}
impl Place {
    fn owner(&self) -> bool {
        self.role.key.as_deref() == Some("owner")
    }
    fn branch_name(&self) -> &str {
        self.branch.as_ref().map_or("Hamma filial", |b| &b.name)
    }
}
fn yes(x: bool) -> &'static str {
    if x { "ha" } else { "yo'q" }
}
async fn place(txn: &DatabaseTransaction, form: &StaffForm) -> Result<Place, ApiError> {
    let role = role::Entity::find_by_id(form.role_id)
        .filter(role::Column::ArchivedAt.is_null())
        .one(txn)
        .await?
        .ok_or(ApiError::Invalid("Rolini tanlang"))?;
    let branch = match form.branch_id {
        Some(id) => Some(
            branch::Entity::find_by_id(id)
                .filter(branch::Column::ArchivedAt.is_null())
                .one(txn)
                .await?
                .ok_or(ApiError::Invalid("Filial topilmadi"))?,
        ),
        None => None,
    };
    // Boshqa rolda bu ruxsat "Xabar yuborish" bilan birga yuradi.
    let shares = form.shares && role.key.as_deref() == Some("teacher");
    let place = Place {
        role,
        branch,
        shares,
    };
    if place.owner() && place.branch.is_some() {
        return Err(ApiError::Invalid("Rahbar hamma filialni ko'radi"));
    }
    Ok(place)
}
/// `id` dan tashqari yana bitta faol rahbar bo'lsin. Rol qatori qulflanadi: ikki rahbar bir-birini
/// bir vaqtda olib tashlay olmaydi.
async fn keep_owner(txn: &DatabaseTransaction, id: i64) -> Result<(), ApiError> {
    let role = role::Entity::find()
        .filter(role::Column::Key.eq("owner"))
        .lock_exclusive()
        .one(txn)
        .await?
        .ok_or(ApiError::NotFound)?;
    let others = staff::Entity::find()
        .filter(staff::Column::RoleId.eq(role.id))
        .filter(staff::Column::ArchivedAt.is_null())
        .filter(staff::Column::Id.ne(id))
        .count(txn)
        .await?;
    if others == 0 {
        return Err(ApiError::Conflict("Kamida bitta rahbar qolishi kerak"));
    }
    Ok(())
}
async fn find(txn: &DatabaseTransaction, id: i64) -> Result<staff::Model, ApiError> {
    staff::Entity::find_by_id(id)
        .one(txn)
        .await?
        .ok_or(ApiError::NotFound)
}

#[utoipa::path(post, path = "/api/staff", request_body = StaffForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_staff(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<StaffForm>,
) -> Result<Json<i64>, ApiError> {
    me.owner()?;
    let name = clean(&form.name, 80, "Ismini yozing")?;
    let phone = auth::parse_phone(&form.phone)?;
    let password = form.password.clone().unwrap_or_default();
    auth::check_password(&password)?;
    let hashed = auth::hash(password).await;
    let txn = s.db.begin().await?;
    let place = place(&txn, &form).await?;
    let id = add(&txn, &phone, name.clone(), &place, hashed, true).await?;
    let what = format!("Xodim: {name}");
    let changes = vec![
        format!("Roli: {}", place.role.name),
        format!("Filiali: {}", place.branch_name()),
    ];
    audit::write(&txn, Some(&me), Kind::Add, what, changes).await?;
    txn.commit().await?;
    Ok(Json(id))
}
async fn add(
    txn: &DatabaseTransaction,
    phone: &str,
    name: String,
    place: &Place,
    hashed: String,
    must_change: bool,
) -> Result<i64, ApiError> {
    let known = account::Entity::find()
        .filter(account::Column::Phone.eq(phone))
        .one(txn)
        .await?;
    let account_id = match known {
        Some(a) => {
            let taken = staff::Entity::find().filter(staff::Column::AccountId.eq(a.id));
            if let Some(p) = taken.one(txn).await? {
                return Err(ApiError::Conflict(if p.archived_at.is_some() {
                    "Bu raqamli xodim arxivda bor, o'sha yerdan qaytaring"
                } else {
                    "Bu raqam boshqa xodimda bor"
                }));
            }
            auth::set_password(txn, a.id, hashed, must_change).await?;
            // Ota-ona sifatida ochiq turgan kirishlar xodim huquqini olib qolmasin.
            auth::end_sessions(txn, a.id, None).await?;
            a.id
        }
        None => {
            account::Entity::insert(account::ActiveModel {
                phone: Set(phone.into()),
                password_hash: Set(Some(hashed)),
                must_change: Set(must_change),
                created_at: Set(Utc::now()),
                ..Default::default()
            })
            .exec(txn)
            .await?
            .last_insert_id
        }
    };
    Ok(staff::Entity::insert(staff::ActiveModel {
        account_id: Set(account_id),
        role_id: Set(place.role.id),
        branch_id: Set(place.branch.as_ref().map(|b| b.id)),
        shares: Set(place.shares),
        name: Set(name),
        created_at: Set(Utc::now()),
        ..Default::default()
    })
    .exec(txn)
    .await?
    .last_insert_id)
}

#[utoipa::path(put, path = "/api/staff/{id}", params(("id" = i64, Path)), request_body = StaffForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_staff(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<StaffForm>,
) -> Result<(), ApiError> {
    me.owner()?;
    let name = clean(&form.name, 80, "Ismini yozing")?;
    let phone = auth::parse_phone(&form.phone)?;
    let password = form.password.clone().filter(|p| !p.is_empty());
    if id == me.staff_id && password.is_some() {
        return Err(ApiError::Invalid("O'z parolingizni profildan almashtiring"));
    }
    let hashed = match password {
        Some(p) => {
            auth::check_password(&p)?;
            Some(auth::hash(p).await)
        }
        None => None,
    };
    let txn = s.db.begin().await?;
    let old = find(&txn, id).await?;
    let new = place(&txn, &form).await?;
    let old_role = role::Entity::find_by_id(old.role_id).one(&txn).await?;
    let old_role = old_role.ok_or(ApiError::NotFound)?;
    if old_role.key.as_deref() == Some("owner") && !new.owner() {
        keep_owner(&txn, id).await?;
    }
    let old_branch = match old.branch_id {
        Some(b) => branch::Entity::find_by_id(b).one(&txn).await?,
        None => None,
    };
    let account = account::Entity::find_by_id(old.account_id)
        .one(&txn)
        .await?
        .ok_or(ApiError::NotFound)?;
    let mut changes = diff([
        ("Ismi", &old.name, &name),
        ("Roli", &old_role.name, &new.role.name),
        (
            "Filiali",
            old_branch.as_ref().map_or("Hamma filial", |b| &b.name),
            new.branch_name(),
        ),
        ("Lavhalarni o'zi yuboradi", yes(old.shares), yes(new.shares)),
    ]);
    if account.phone != phone {
        let taken = account::Entity::find().filter(account::Column::Phone.eq(&phone));
        if taken.count(&txn).await? > 0 {
            return Err(ApiError::Conflict("Bu raqam tizimda bor"));
        }
        account::Entity::update_many()
            .col_expr(account::Column::Phone, Expr::value(phone))
            .filter(account::Column::Id.eq(account.id))
            .exec(&txn)
            .await?;
        changes.push("Telefoni o'zgardi".into());
    }
    let out = old.role_id != new.role.id || hashed.is_some();
    if let Some(h) = hashed {
        auth::set_password(&txn, account.id, h, true).await?;
        changes.push("Paroli yangilandi".into());
    }
    if out {
        auth::end_sessions(&txn, account.id, Some(me.session_id)).await?;
    }
    let what = format!("Xodim: {name}");
    let mut row: staff::ActiveModel = old.into();
    row.name = Set(name);
    row.role_id = Set(new.role.id);
    row.branch_id = Set(form.branch_id);
    row.shares = Set(new.shares);
    staff::Entity::update(row).exec(&txn).await?;
    if !changes.is_empty() {
        audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    }
    Ok(txn.commit().await?)
}

#[utoipa::path(post, path = "/api/staff/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn archive_staff(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.owner()?;
    if id == me.staff_id {
        return Err(ApiError::Conflict("O'zingizni arxivga sola olmaysiz"));
    }
    let txn = groups::lock(&s.db).await?;
    let person = find(&txn, id).await?;
    if person.archived_at.is_some() == a.archived {
        return Ok(());
    }
    if a.archived {
        if let Some(g) = groups::taught_by(&txn, id).await? {
            return Err(ApiError::Refused(format!(
                "«{g}» guruhini o'qitadi, avval boshqa o'qituvchiga bering"
            )));
        }
        auth::end_sessions(&txn, person.account_id, None).await?;
    } else {
        // Uning roli yoki filiali arxivga ketgan bo'lishi mumkin.
        let form = StaffForm {
            name: String::new(),
            phone: String::new(),
            role_id: person.role_id,
            branch_id: person.branch_id,
            password: None,
            shares: false,
        };
        place(&txn, &form)
            .await
            .map_err(|_| ApiError::Conflict("Avval roli va filialini arxivdan qaytaring"))?;
    }
    // Ota-ona bo'lib ochiq turgan kirish qaytarilganda xodimnikiga aylanmasin, xodimniki ham aksincha.
    auth::end_sessions(&txn, person.account_id, None).await?;
    let what = format!("Xodim: {}", person.name);
    let mut row: staff::ActiveModel = person.into();
    row.archived_at = Set(a.archived.then(Utc::now));
    staff::Entity::update(row).exec(&txn).await?;
    audit::write(&txn, Some(&me), Kind::archived(a.archived), what, vec![]).await?;
    Ok(txn.commit().await?)
}

/// Serverdagi buyruq: birinchi rahbar yoki parolini unutgan rahbar.
pub async fn rescue_owner(
    db: &DatabaseConnection,
    name: &str,
    phone: &str,
    password: String,
) -> Result<(), ApiError> {
    let phone = auth::parse_phone(phone)?;
    let name = clean(name, 80, "Ismini yozing")?;
    auth::check_password(&password)?;
    let hashed = auth::hash(password).await;
    let txn = db.begin().await?;
    let role = role::Entity::find()
        .filter(role::Column::Key.eq("owner"))
        .one(&txn)
        .await?
        .ok_or(ApiError::NotFound)?;
    let known = account::Entity::find()
        .filter(account::Column::Phone.eq(&phone))
        .one(&txn)
        .await?;
    let person = match &known {
        Some(a) => {
            staff::Entity::find()
                .filter(staff::Column::AccountId.eq(a.id))
                .one(&txn)
                .await?
        }
        None => None,
    };
    if let Some(p) = person {
        auth::set_password(&txn, p.account_id, hashed, false).await?;
        auth::end_sessions(&txn, p.account_id, None).await?;
        let mut row: staff::ActiveModel = p.into();
        row.role_id = Set(role.id);
        row.branch_id = Set(None);
        row.archived_at = Set(None);
        staff::Entity::update(row).exec(&txn).await?;
    } else {
        let place = Place {
            role,
            branch: None,
            shares: false,
        };
        add(&txn, &phone, name.clone(), &place, hashed, false).await?;
    }
    let what = format!("Rahbar serverdan qo'yildi: {name}");
    audit::write(&txn, None, Kind::Add, what, vec![]).await?;
    Ok(txn.commit().await?)
}

// --- rollar ---
#[derive(Serialize, ToSchema)]
pub struct RoleRow {
    pub id: i64,
    /// owner | teacher
    pub key: Option<String>,
    pub name: String,
    pub note: String,
    #[schema(inline)]
    pub can: Can,
    pub archived: bool,
}
#[utoipa::path(get, path = "/api/roles", responses((status = 200, description = "Bajarildi", body = [RoleRow]), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn roles(State(s): State<AppState>, me: Me) -> Result<Json<Vec<RoleRow>>, ApiError> {
    me.owner()?;
    let rows = role::Entity::find()
        .order_by_asc(role::Column::Id)
        .all(&s.db)
        .await?
        .into_iter()
        .map(|r| RoleRow {
            can: parse_can(&r.can),
            id: r.id,
            key: r.key,
            name: r.name,
            note: r.note,
            archived: r.archived_at.is_some(),
        });
    Ok(Json(rows.collect()))
}

#[derive(Deserialize, ToSchema)]
pub struct RoleForm {
    pub name: String,
    pub note: String,
    #[schema(inline)]
    pub can: Can,
}
/// Bo'sh (0) ruxsatlar yozilmaydi, bo'limda yo'q daraja qabul qilinmaydi.
fn check_can(can: &Can, teacher: bool) -> Result<Can, ApiError> {
    let mut out = Can::new();
    for (&area, &n) in can {
        let (_, three, for_teacher) = about(area);
        if n > 2 || (n == 1 && !three) || (n > 0 && teacher && !for_teacher) {
            return Err(ApiError::Invalid("Bunday ruxsat yo'q"));
        }
        if n > 0 {
            out.insert(area, n);
        }
    }
    Ok(out)
}
async fn free_role_name(txn: &DatabaseTransaction, name: &str, id: i64) -> Result<(), ApiError> {
    let taken = role::Entity::find()
        .filter(role::Column::ArchivedAt.is_null())
        .filter(role::Column::Id.ne(id))
        .filter(audit::same(role::Column::Name, name))
        .count(txn)
        .await?;
    if taken > 0 {
        return Err(ApiError::Conflict("Bunday rol bor"));
    }
    Ok(())
}
async fn find_role(txn: &DatabaseTransaction, id: i64) -> Result<role::Model, ApiError> {
    let role = role::Entity::find_by_id(id)
        .one(txn)
        .await?
        .ok_or(ApiError::NotFound)?;
    if role.key.as_deref() == Some("owner") {
        return Err(ApiError::Conflict("Rahbar roli o'zgarmaydi"));
    }
    Ok(role)
}

#[utoipa::path(post, path = "/api/roles", request_body = RoleForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_role(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<RoleForm>,
) -> Result<Json<i64>, ApiError> {
    me.owner()?;
    let name = clean(&form.name, 60, "Nomini yozing")?;
    let can = check_can(&form.can, false)?;
    let txn = s.db.begin().await?;
    free_role_name(&txn, &name, 0).await?;
    let id = role::Entity::insert(role::ActiveModel {
        name: Set(name.clone()),
        note: Set(form.note.trim().chars().take(200).collect()),
        can: Set(serde_json::to_string(&can).expect("JSON")),
        ..Default::default()
    })
    .exec(&txn)
    .await?
    .last_insert_id;
    let changes = can_diff(&Can::new(), &can);
    audit::write(&txn, Some(&me), Kind::Add, format!("Rol: {name}"), changes).await?;
    txn.commit().await?;
    Ok(Json(id))
}
fn can_diff(old: &Can, new: &Can) -> Vec<String> {
    let areas: BTreeSet<Area> = old.keys().chain(new.keys()).copied().collect();
    let at = |c: &Can, a| c.get(&a).copied().unwrap_or(0);
    areas
        .into_iter()
        .filter(|a| at(old, *a) != at(new, *a))
        .map(|a| {
            let (from, to) = (level(a, at(old, a)), level(a, at(new, a)));
            format!("{}: {from} → {to}", about(a).0)
        })
        .collect()
}

#[utoipa::path(put, path = "/api/roles/{id}", params(("id" = i64, Path)), request_body = RoleForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_role(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<RoleForm>,
) -> Result<(), ApiError> {
    me.owner()?;
    let name = clean(&form.name, 60, "Nomini yozing")?;
    let note: String = form.note.trim().chars().take(200).collect();
    let txn = s.db.begin().await?;
    let old = find_role(&txn, id).await?;
    let can = check_can(&form.can, old.key.as_deref() == Some("teacher"))?;
    free_role_name(&txn, &name, id).await?;
    let mut changes = diff([("Nomi", &old.name, &name), ("Izohi", &old.note, &note)]);
    changes.extend(can_diff(&parse_can(&old.can), &can));
    let what = format!("Rol: {name}");
    let mut row: role::ActiveModel = old.into();
    row.name = Set(name);
    row.note = Set(note);
    row.can = Set(serde_json::to_string(&can).expect("JSON"));
    role::Entity::update(row).exec(&txn).await?;
    if !changes.is_empty() {
        audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    }
    Ok(txn.commit().await?)
}

#[utoipa::path(post, path = "/api/roles/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn archive_role(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.owner()?;
    let txn = s.db.begin().await?;
    let role = find_role(&txn, id).await?;
    if role.key.is_some() {
        return Err(ApiError::Conflict("Asosiy rol arxivlanmaydi"));
    }
    if role.archived_at.is_some() == a.archived {
        return Ok(());
    }
    if a.archived {
        let busy = staff::Entity::find()
            .filter(staff::Column::RoleId.eq(id))
            .filter(staff::Column::ArchivedAt.is_null());
        if busy.count(&txn).await? > 0 {
            return Err(ApiError::Conflict(
                "Bu rolda xodim bor, avval unga boshqa rol bering",
            ));
        }
    } else {
        free_role_name(&txn, &role.name, id).await?;
    }
    let what = format!("Rol: {}", role.name);
    let mut row: role::ActiveModel = role.into();
    row.archived_at = Set(a.archived.then(Utc::now));
    role::Entity::update(row).exec(&txn).await?;
    audit::write(&txn, Some(&me), Kind::archived(a.archived), what, vec![]).await?;
    Ok(txn.commit().await?)
}

// --- kirishlar tarixi ---
#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LoginState {
    Open,
    New,
    Failed,
}
#[derive(Clone, Copy, PartialEq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LoginHow {
    Password,
    Telegram,
}
#[derive(Clone, Copy, PartialEq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Gadget {
    Phone,
    Computer,
}
#[derive(Deserialize, IntoParams)]
pub struct LoginFilter {
    pub q: Option<String>,
    #[param(inline)]
    pub state: Option<LoginState>,
    #[param(inline)]
    pub how: Option<LoginHow>,
    #[param(inline)]
    pub gadget: Option<Gadget>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    pub page: Option<u64>,
}
#[derive(Serialize, ToSchema)]
pub struct LoginRow {
    pub id: i64,
    pub at: DateTime<Utc>,
    /// Raqam hech kimniki bo'lmasa, bo'sh
    pub who: Option<String>,
    /// Telefon ruxsati yo'q odamga berilmaydi
    pub phone: Option<String>,
    pub ok: bool,
    /// Urinishlar tugagani uchun rad etilgan
    pub limited: bool,
    /// Parolsiz, bot orqali kirgan
    pub telegram: bool,
    pub ip: String,
    pub agent: String,
    pub device: Option<String>,
    pub new_device: bool,
    /// Hozir ochiq bo'lsa, sessiya raqami
    pub session_id: Option<i64>,
}
#[derive(Serialize, ToSchema)]
pub struct LoginPage {
    pub rows: Vec<LoginRow>,
    pub total: u64,
    pub pages: u64,
}
#[utoipa::path(get, path = "/api/logins", params(LoginFilter), responses((status = 200, description = "Bajarildi", body = LoginPage), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn logins(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<LoginFilter>,
) -> Result<Json<LoginPage>, ApiError> {
    me.everywhere(Area::Tarix, 1)?;
    // Kerakli sessiyalar ichki so'rov bilan olinadi, ro'yxat xotiraga yig'ilmaydi.
    let open = session::Entity::find()
        .filter(session::Column::EndedAt.is_null())
        .filter(session::Column::ExpiresAt.gt(Utc::now()));
    let text = f.q.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let query = login::Entity::find()
        .apply_if(f.state, |q, v| match v {
            LoginState::Failed => q.filter(login::Column::Ok.eq(false)),
            LoginState::New => q.filter(login::Column::NewDevice.eq(true)),
            LoginState::Open => q.filter(
                login::Column::Id.in_subquery(
                    open.clone()
                        .select_only()
                        .column(session::Column::LoginId)
                        .into_query(),
                ),
            ),
        })
        .apply_if(f.how, |q, v| {
            let telegram = login::Column::How.eq(crate::auth::TELEGRAM);
            q.filter(if v == LoginHow::Telegram {
                telegram
            } else {
                telegram.not()
            })
        })
        .apply_if(f.gadget, |q, v| {
            let phone = ["iPhone", "iPad", "Android"].iter();
            let phone = phone.fold(Condition::any(), |c, x| {
                c.add(login::Column::Agent.contains(*x))
            });
            q.filter(if v == Gadget::Phone {
                phone
            } else {
                phone.not()
            })
        })
        .filter(audit::between(login::Column::At, f.from, f.to))
        .apply_if(text, |q, v| {
            // Xodim akkauntini ismidan, urinishni raqamidan topadi.
            let named = staff::Entity::find()
                .select_only()
                .column(staff::Column::AccountId)
                .filter(audit::has(staff::Column::Name, v))
                .into_query();
            let mut any = Condition::any()
                .add(login::Column::AccountId.in_subquery(named))
                .add(audit::has(login::Column::Ip, v))
                .add(audit::has(login::Column::Agent, v))
                .add(audit::has(login::Column::Device, v));
            let digits: String = v.chars().filter(char::is_ascii_digit).collect();
            if digits.len() >= 4 && me.can(Area::Telefon, 1) {
                any = any.add(audit::has(login::Column::Phone, &digits));
            }
            q.filter(any)
        });
    let pager = query
        .order_by_desc(login::Column::Id)
        .paginate(&s.db, audit::PAGE);
    let count = pager.num_items_and_pages().await?;
    let rows = pager
        .fetch_page(f.page.unwrap_or(1).saturating_sub(1))
        .await?;
    // Ism akkauntdan, kira olmagan urinishda raqamdan topiladi.
    let accounts = account::Entity::find()
        .filter(account::Column::Phone.is_in(rows.iter().map(|l| &l.phone)))
        .all(&s.db)
        .await?;
    let by_phone: BTreeMap<_, _> = accounts.into_iter().map(|a| (a.phone, a.id)).collect();
    let account_of = |l: &login::Model| l.account_id.or_else(|| by_phone.get(&l.phone).copied());
    let names: BTreeMap<_, _> = staff::Entity::find()
        .filter(staff::Column::AccountId.is_in(rows.iter().filter_map(account_of)))
        .all(&s.db)
        .await?
        .into_iter()
        .map(|p| (p.account_id, p.name))
        .collect();
    // Xodim bo'lmasa, ota-ona yoki o'quvchi: farzandining ismidan taniladi.
    let family = crate::family::names(&s.db, rows.iter().map(|l| l.phone.as_str())).await?;
    let live: BTreeMap<_, _> = open
        .filter(session::Column::LoginId.is_in(rows.iter().map(|l| l.id)))
        .all(&s.db)
        .await?
        .into_iter()
        .map(|x| (x.login_id, x.id))
        .collect();
    let phones = me.can(Area::Telefon, 1);
    let rows = rows
        .into_iter()
        .map(|l| LoginRow {
            who: account_of(&l)
                .and_then(|id| names.get(&id).cloned())
                .or_else(|| family.get(&l.phone).cloned()),
            session_id: live.get(&l.id).copied(),
            phone: phones.then_some(l.phone),
            id: l.id,
            at: l.at,
            ok: l.ok,
            limited: l.how == "cheklov",
            telegram: l.how == crate::auth::TELEGRAM,
            ip: l.ip,
            agent: l.agent,
            device: l.device,
            new_device: l.new_device,
        })
        .collect();
    Ok(Json(LoginPage {
        rows,
        total: count.number_of_items,
        pages: count.number_of_pages,
    }))
}
