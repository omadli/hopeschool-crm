//! O'quvchilar, guruhdagi o'qishi, izohlar va daftardan ko'chirish (Excel).
use std::collections::{BTreeMap, BTreeSet};

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, DatabaseTransaction, ExprTrait, JoinType, QueryOrder, QuerySelect,
    QueryTrait, TransactionTrait, entity::prelude::*, sea_query::SelectStatement,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, Archive, ErrorBody,
    audit::{self, Kind, PAGE, diff, has, same},
    auth::{Area, Me, parse_phone},
    clean,
    entity::{chat, enroll, relative, student, student_note, study_group},
    family,
    groups::{self, Side, close_or_reopen},
    lead,
    money::{Settle, pair, settle},
    relief,
    timetable::{day_text, today},
};

// --- kim kimni ko'radi ---
/// Shu guruhlarda o'qigan o'quvchilar id'si, ichki so'rov uchun.
fn enrolled(groups: SelectStatement, only: Condition) -> SelectStatement {
    enroll::Entity::find()
        .select_only()
        .column(enroll::Column::StudentId)
        .filter(enroll::Column::GroupId.in_subquery(groups))
        .filter(only)
        .into_query()
}
fn everyone() -> SelectStatement {
    let all = enroll::Entity::find().select_only();
    all.column(enroll::Column::StudentId).into_query()
}
/// O'quvchi ko'rinadigan guruh orqali ko'rinadi. Guruhsizini o'qituvchidan boshqa hamma ko'radi.
pub(crate) fn scope(me: &Me) -> Condition {
    let mine = enrolled(groups::visible(me), Condition::all());
    if !me.is_teacher() && me.branch_id.is_none() {
        return Condition::all();
    }
    let c = Condition::any().add(student::Column::Id.in_subquery(mine));
    if me.is_teacher() {
        return c;
    }
    c.add(student::Column::Id.not_in_subquery(everyone()))
}
pub async fn find(txn: &DatabaseTransaction, me: &Me, id: i64) -> Result<student::Model, ApiError> {
    student::Entity::find_by_id(id)
        .filter(scope(me))
        .one(txn)
        .await?
        .ok_or(ApiError::NotFound)
}
pub(crate) async fn live(
    txn: &DatabaseTransaction,
    me: &Me,
    id: i64,
) -> Result<student::Model, ApiError> {
    let s = find(txn, me, id).await?;
    if s.archived_at.is_some() {
        return Err(ApiError::Conflict("O'quvchi arxivda"));
    }
    Ok(s)
}

// --- ro'yxat ---
#[derive(Clone, Copy, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Faol,
    Sinov,
    Ketgan,
    Guruhsiz,
    /// Faol yoki sinovda. Faqat filtr uchun
    Hozir,
}
#[derive(Deserialize, IntoParams)]
pub struct StudentFilter {
    /// Ism, raqam ko'rinadigan xodimga telefon ham
    pub q: Option<String>,
    #[param(inline)]
    pub status: Option<Status>,
    pub group: Option<i64>,
    pub teacher: Option<i64>,
    pub archived: Option<bool>,
    /// 1 dan boshlanadi
    pub page: Option<u64>,
}
#[derive(Serialize, ToSchema)]
pub struct EnrollRow {
    pub id: i64,
    pub group_id: i64,
    pub from: NaiveDate,
    /// Bo'sh: hozir o'qiyapti
    pub to: Option<NaiveDate>,
    pub trial: bool,
    /// Daftardan ko'chirilgan eski qarz. To'lovlarni ko'radigan xodimga
    pub opening_debt: Option<i64>,
    /// Hozirgi yoki kelgusi muzlatish
    pub pause: Option<relief::Pause>,
}
#[derive(Serialize, ToSchema)]
pub struct StudentRow {
    pub id: i64,
    pub name: String,
    /// 9 raqam. Telefon ruxsati bo'lmasa bo'sh
    pub phone: Option<String>,
    pub parent_name: String,
    pub parent_phone: Option<String>,
    /// O'zi va ota-onasi botga ulangan
    pub bot: bool,
    pub parent_bot: bool,
    pub status: Status,
    /// Faqat xodimga ko'rinadigan guruhlardagisi, yangisi oldinda
    pub enrolls: Vec<EnrollRow>,
    pub created_at: DateTime<Utc>,
    pub archived: bool,
}
#[derive(Serialize, ToSchema)]
pub struct Counts {
    pub all: u64,
    pub faol: u64,
    pub sinov: u64,
    pub ketgan: u64,
    pub guruhsiz: u64,
}
#[derive(Serialize, ToSchema)]
pub struct StudentPage {
    pub rows: Vec<StudentRow>,
    pub total: u64,
    pub pages: u64,
    /// Holat filtridan tashqari qolgan filtrlar bo'yicha
    pub counts: Counts,
}
fn by_status(status: Status, groups: &SelectStatement) -> Condition {
    use student::Column::Id;
    let of = |only: Condition| enrolled(groups.clone(), only);
    let open = || Condition::all().add(enroll::Column::ToDay.is_null());
    let real = || of(open().add(enroll::Column::Trial.eq(false)));
    let c = Condition::all();
    match status {
        Status::Hozir => c.add(Id.in_subquery(of(open()))),
        Status::Faol => c.add(Id.in_subquery(real())),
        Status::Sinov => c
            .add(Id.in_subquery(of(open())))
            .add(Id.not_in_subquery(real())),
        Status::Ketgan => c
            .add(Id.in_subquery(of(Condition::all())))
            .add(Id.not_in_subquery(of(open()))),
        Status::Guruhsiz => c.add(Id.not_in_subquery(everyone())),
    }
}
/// Shu o'quvchilar va ota-onalaridan botga ulanganlarining raqamlari.
async fn linked<C: ConnectionTrait>(
    db: &C,
    list: &[student::Model],
) -> Result<BTreeSet<String>, DbErr> {
    let parents = family::Parents::of(db, list.iter()).await?;
    let phones = list.iter().filter_map(|s| s.phone.as_ref());
    let rows = chat::Entity::find()
        .filter(chat::Column::Phone.is_in(phones.chain(parents.phones())))
        .filter(chat::Column::OffAt.is_null())
        .all(db)
        .await?;
    Ok(rows.into_iter().map(|c| c.phone).collect())
}
fn row(
    me: &Me,
    s: student::Model,
    enrolls: Vec<enroll::Model>,
    linked: &BTreeSet<String>,
    ice: &BTreeMap<i64, relief::Pause>,
) -> StudentRow {
    let open = || enrolls.iter().filter(|e| e.to_day.is_none());
    let status = if open().any(|e| !e.trial) {
        Status::Faol
    } else if open().next().is_some() {
        Status::Sinov
    } else if enrolls.is_empty() {
        Status::Guruhsiz
    } else {
        Status::Ketgan
    };
    let phones = me.can(Area::Telefon, 1);
    let money = me.can(Area::Tolovlar, 1);
    let bot = |p: &Option<String>| p.as_ref().is_some_and(|p| linked.contains(p));
    StudentRow {
        bot: bot(&s.phone),
        parent_bot: bot(&s.parent_phone),
        id: s.id,
        name: s.name,
        phone: s.phone.filter(|_| phones),
        parent_name: s.parent_name,
        parent_phone: s.parent_phone.filter(|_| phones),
        status,
        enrolls: enrolls
            .into_iter()
            .map(|e| EnrollRow {
                id: e.id,
                group_id: e.group_id,
                from: e.from_day,
                to: e.to_day,
                trial: e.trial,
                opening_debt: money.then_some(e.opening_debt),
                pause: ice.get(&e.id).filter(|_| e.to_day.is_none()).cloned(),
            })
            .collect(),
        created_at: s.created_at,
        archived: s.archived_at.is_some(),
    }
}
async fn enrolls_of<C: ConnectionTrait>(
    db: &C,
    me: &Me,
    ids: Vec<i64>,
) -> Result<BTreeMap<i64, Vec<enroll::Model>>, DbErr> {
    let mut map: BTreeMap<i64, Vec<enroll::Model>> = BTreeMap::new();
    let rows = enroll::Entity::find()
        .filter(enroll::Column::StudentId.is_in(ids))
        .filter(enroll::Column::GroupId.in_subquery(groups::visible(me)))
        .order_by_desc(enroll::Column::Id);
    for e in rows.all(db).await? {
        map.entry(e.student_id).or_default().push(e);
    }
    Ok(map)
}

#[utoipa::path(get, path = "/api/students", params(StudentFilter), responses((status = 200, description = "Bajarildi", body = StudentPage), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn students(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<StudentFilter>,
) -> Result<Json<StudentPage>, ApiError> {
    me.need(Area::Oquvchilar, 1)?;
    let near = study_group::Entity::find()
        .select_only()
        .column(study_group::Column::Id)
        .filter(groups::scope(&me))
        .apply_if(f.group, |q, g| q.filter(study_group::Column::Id.eq(g)))
        .apply_if(f.teacher, |q, t| {
            q.filter(study_group::Column::TeacherId.eq(t))
        })
        .into_query();
    let mut base = student::Entity::find()
        .filter(scope(&me))
        .filter(if f.archived == Some(true) {
            student::Column::ArchivedAt.is_not_null()
        } else {
            student::Column::ArchivedAt.is_null()
        });
    if f.group.is_some() || f.teacher.is_some() {
        let any = enrolled(near.clone(), Condition::all());
        base = base.filter(student::Column::Id.in_subquery(any));
    }
    if let Some(text) = f.q.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        let mut any = Condition::any()
            .add(has(student::Column::Name, text))
            .add(has(student::Column::ParentName, text));
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        let short = digits.strip_prefix("998").filter(|d| d.len() == 9);
        let digits = short.unwrap_or(&digits);
        // Ruxsati yo'q xodim qidiruv orqali ham raqam egasini bilib ololmaydi.
        if digits.len() >= 3 && me.can(Area::Telefon, 1) {
            any = any
                .add(student::Column::Phone.contains(digits))
                .add(student::Column::ParentPhone.contains(digits))
                .add(family::by_relative(
                    relative::Column::Phone.contains(digits),
                ));
        }
        base = base.filter(any);
    }
    // Har o'quvchining holati bir marta topiladi, hamma son shundan: 2 faol, 1 sinov, 0 ketgan.
    let now = || enroll::Column::ToDay.is_null();
    let level = Expr::case(now().and(enroll::Column::Trial.eq(false)), 2)
        .case(now(), 1)
        .finally(0);
    let levels = enroll::Entity::find()
        .select_only()
        .column(enroll::Column::StudentId)
        .expr_as(level.max(), "level")
        .filter(enroll::Column::GroupId.in_subquery(near.clone()))
        .group_by(enroll::Column::StudentId)
        .into_query();
    let level = || Expr::col(("e", "level"));
    let count = |only: Expr| Expr::expr(Expr::case(only, 1)).count();
    let none = level()
        .is_null()
        .and(student::Column::Id.not_in_subquery(everyone()));
    let mut sums = base
        .clone()
        .select_only()
        .expr(student::Column::Id.count())
        .expr(count(level().eq(2)))
        .expr(count(level().eq(1)))
        .expr(count(level().eq(0)))
        .expr(count(none));
    QuerySelect::query(&mut sums).join_subquery(
        JoinType::LeftJoin,
        levels,
        "e",
        Expr::col(("e", "student_id")).equals((student::Entity, student::Column::Id)),
    );
    let (all, faol, sinov, ketgan, guruhsiz) = sums
        .into_tuple::<(i64, i64, i64, i64, i64)>()
        .one(&s.db)
        .await?
        .unwrap_or_default();
    let counts = Counts {
        all: all as u64,
        faol: faol as u64,
        sinov: sinov as u64,
        ketgan: ketgan as u64,
        guruhsiz: guruhsiz as u64,
    };
    let total = match f.status {
        None => counts.all,
        Some(Status::Hozir) => counts.faol + counts.sinov,
        Some(Status::Faol) => counts.faol,
        Some(Status::Sinov) => counts.sinov,
        Some(Status::Ketgan) => counts.ketgan,
        Some(Status::Guruhsiz) => counts.guruhsiz,
    };
    let list = base
        .apply_if(f.status, |q, v| q.filter(by_status(v, &near)))
        .order_by_asc(student::Column::Name)
        .order_by_asc(student::Column::Id)
        .paginate(&s.db, PAGE)
        .fetch_page(audit::nth(f.page))
        .await?;
    let mut enrolls = enrolls_of(&s.db, &me, list.iter().map(|x| x.id).collect()).await?;
    let linked = linked(&s.db, &list).await?;
    let ice = relief::pauses(&s.db).await?;
    let rows = list.into_iter().map(|x| {
        let mine = enrolls.remove(&x.id).unwrap_or_default();
        row(&me, x, mine, &linked, &ice)
    });
    Ok(Json(StudentPage {
        rows: rows.collect(),
        total,
        pages: total.div_ceil(PAGE),
        counts,
    }))
}

#[derive(Serialize, ToSchema)]
pub struct NoteRow {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub who: String,
    pub text: String,
}
#[derive(Serialize, ToSchema)]
pub struct RelativeRow {
    pub id: i64,
    pub name: String,
    /// Telefon ruxsati bo'lmasa bo'sh
    pub phone: Option<String>,
    pub bot: bool,
}
#[derive(Serialize, ToSchema)]
pub struct StudentFull {
    #[serde(flatten)]
    pub student: StudentRow,
    pub relatives: Vec<RelativeRow>,
    pub notes: Vec<NoteRow>,
}
#[utoipa::path(get, path = "/api/students/{id}", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = StudentFull), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn student_one(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<Json<StudentFull>, ApiError> {
    me.need(Area::Oquvchilar, 1)?;
    let txn = s.db.begin().await?;
    let found = find(&txn, &me, id).await?;
    let mine = enrolls_of(&txn, &me, vec![id]).await?.remove(&id);
    let linked = linked(&txn, std::slice::from_ref(&found)).await?;
    let ice = relief::pauses(&txn).await?;
    let notes = student_note::Entity::find()
        .filter(student_note::Column::StudentId.eq(id))
        .order_by_desc(student_note::Column::Id)
        .all(&txn)
        .await?;
    let kin = relative::Entity::find()
        .filter(relative::Column::StudentId.eq(id))
        .order_by_asc(relative::Column::Id)
        .all(&txn)
        .await?;
    let phones = me.can(Area::Telefon, 1);
    let kin = kin.into_iter().map(|r| RelativeRow {
        id: r.id,
        name: r.name,
        bot: linked.contains(&r.phone),
        phone: Some(r.phone).filter(|_| phones),
    });
    Ok(Json(StudentFull {
        relatives: kin.collect(),
        student: row(&me, found, mine.unwrap_or_default(), &linked, &ice),
        notes: notes
            .into_iter()
            .map(|n| NoteRow {
                id: n.id,
                at: n.at,
                who: n.who,
                text: n.text,
            })
            .collect(),
    }))
}

// --- raqam bo'yicha topish ---
#[derive(Deserialize, ToSchema)]
pub struct LookupForm {
    /// To'liq raqam
    pub phone: String,
}
#[derive(Serialize, ToSchema)]
pub struct Found {
    pub id: i64,
    pub name: String,
    pub archived: bool,
    /// Shu xodimga ko'rinadigan, hozir o'qiyotgan guruhlari
    pub groups: Vec<i64>,
}
fn by_phone(phone: &str) -> Condition {
    Condition::any()
        .add(student::Column::Phone.eq(phone))
        .add(student::Column::ParentPhone.eq(phone))
        .add(family::by_relative(relative::Column::Phone.eq(phone)))
}
/// Shu raqamlardan biri yozilgan o'quvchi: boshqa filialniki bo'lsa ham topiladi, begonaniki topilmaydi.
pub(crate) async fn with_phone(
    txn: &DatabaseTransaction,
    id: i64,
    phones: impl Iterator<Item = &String>,
) -> Result<student::Model, ApiError> {
    let any = phones.fold(Condition::any(), |c, p| c.add(by_phone(p)));
    let found = student::Entity::find_by_id(id).filter(any).one(txn).await?;
    found.ok_or(ApiError::NotFound)
}
/// Raqamni to'liq bilgan xodimga faqat ism aytiladi, boshqa filial o'quvchisi bo'lsa ham:
/// bitta bola ikki marta yozilib qolmaydi.
#[utoipa::path(post, path = "/api/students/lookup", request_body = LookupForm, responses((status = 200, description = "Bajarildi", body = [Found]), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn lookup(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<LookupForm>,
) -> Result<Json<Vec<Found>>, ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    let list = student::Entity::find()
        .filter(by_phone(&parse_phone(&form.phone)?))
        .order_by_asc(student::Column::Id)
        .limit(20)
        .all(&s.db)
        .await?;
    let mut enrolls = enrolls_of(&s.db, &me, list.iter().map(|x| x.id).collect()).await?;
    let found = list.into_iter().map(|x| {
        let mine = enrolls.remove(&x.id).unwrap_or_default();
        let open = mine.into_iter().filter(|e| e.to_day.is_none());
        Found {
            id: x.id,
            name: x.name,
            archived: x.archived_at.is_some(),
            groups: open.map(|e| e.group_id).collect(),
        }
    });
    Ok(Json(found.collect()))
}

// --- qo'shish va tahrirlash ---
#[derive(Clone, Deserialize, ToSchema)]
pub struct StudentForm {
    pub name: String,
    /// O'zining yoki ota-onasining raqami bo'lishi shart
    pub phone: String,
    pub parent_name: String,
    pub parent_phone: String,
}
struct Person {
    name: String,
    phone: Option<String>,
    parent_name: String,
    parent_phone: Option<String>,
}
impl StudentForm {
    fn check(&self) -> Result<Person, ApiError> {
        let phone = |text: &str| match text.trim() {
            "" => Ok(None),
            t => parse_phone(t).map(Some),
        };
        let person = Person {
            name: clean(&self.name, 80, "Ism-familiyani yozing")?,
            phone: phone(&self.phone)?,
            parent_name: self.parent_name.trim().into(),
            parent_phone: phone(&self.parent_phone)?,
        };
        if person.parent_name.chars().count() > 80 {
            return Err(ApiError::Invalid("Matn juda uzun"));
        }
        Ok(person)
    }
}
impl Person {
    fn reachable(&self) -> Result<(), ApiError> {
        (self.phone.is_some() || self.parent_phone.is_some())
            .then_some(())
            .ok_or(ApiError::Invalid(
                "O'quvchi yoki ota-onasining raqamini yozing",
            ))
    }
    /// Shu ism va shu raqam bilan allaqachon bormi. Aka-uka bitta raqamda bo'lishi mumkin.
    async fn known(&self, txn: &DatabaseTransaction) -> Result<Option<student::Model>, DbErr> {
        let phones = [&self.phone, &self.parent_phone].into_iter().flatten();
        let any = phones.fold(Condition::any(), |c, p| c.add(by_phone(p)));
        student::Entity::find()
            .filter(same(student::Column::Name, &self.name))
            .filter(any)
            .order_by_asc(student::Column::Id)
            .one(txn)
            .await
    }
    async fn insert(&self, txn: &DatabaseTransaction) -> Result<i64, DbErr> {
        let new = student::ActiveModel {
            name: Set(self.name.clone()),
            phone: Set(self.phone.clone()),
            parent_name: Set(self.parent_name.clone()),
            parent_phone: Set(self.parent_phone.clone()),
            created_at: Set(Utc::now()),
            ..Default::default()
        };
        let done = student::Entity::insert(new).exec(txn).await?;
        Ok(done.last_insert_id)
    }
}

#[derive(Deserialize, ToSchema)]
pub struct NewStudent {
    #[serde(flatten)]
    pub student: StudentForm,
    /// O'qituvchi uchun majburiy: aks holda o'quvchini o'zi ham ko'rmaydi
    pub group_id: Option<i64>,
    pub trial: bool,
}
#[utoipa::path(post, path = "/api/students", request_body = NewStudent, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_student(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<NewStudent>,
) -> Result<Json<i64>, ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    let person = form.student.check()?;
    person.reachable()?;
    if me.is_teacher() && form.group_id.is_none() {
        return Err(ApiError::Invalid("Guruhni tanlang"));
    }
    // Navbat: ikki xodim bitta bolani bir vaqtda ikki marta yozmaydi.
    let txn = groups::lock(&s.db).await?;
    if let Some(old) = person.known(&txn).await? {
        return Err(ApiError::Conflict(if old.archived_at.is_some() {
            "Bu o'quvchi arxivda bor, uni qaytaring"
        } else {
            "Bu o'quvchi tizimda bor"
        }));
    }
    let id = person.insert(&txn).await?;
    let mut changes = vec![];
    if let Some(g) = form.group_id {
        changes.push(join(&txn, &me, id, g, form.trial, 0).await?);
    }
    let what = format!("O'quvchi: {}", person.name);
    audit::write(&txn, Some(&me), Kind::Add, what, changes).await?;
    txn.commit().await?;
    Ok(Json(id))
}

#[utoipa::path(put, path = "/api/students/{id}", params(("id" = i64, Path)), request_body = StudentForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_student(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<StudentForm>,
) -> Result<(), ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    let txn = groups::lock(&s.db).await?;
    let old = live(&txn, &me, id).await?;
    let mut new = form.check()?;
    // Raqamni ko'rmaydigan xodim uni bilmasdan o'chirib yubormaydi.
    if !me.can(Area::Telefon, 1) {
        new.phone = old.phone.clone();
        new.parent_phone = old.parent_phone.clone();
    }
    new.reachable()?;
    if new.known(&txn).await?.is_some_and(|x| x.id != id) {
        return Err(ApiError::Conflict("Bunday o'quvchi tizimda bor"));
    }
    let mut changes = diff([
        ("Ismi", &old.name, &new.name),
        ("Ota-onasi", &old.parent_name, &new.parent_name),
    ]);
    if old.phone != new.phone {
        changes.push("Telefoni o'zgardi".into());
    }
    if old.parent_phone != new.parent_phone {
        changes.push("Ota-ona telefoni o'zgardi".into());
    }
    if changes.is_empty() {
        return Ok(());
    }
    let what = format!("O'quvchi: {}", new.name);
    let mut row: student::ActiveModel = old.into();
    row.name = Set(new.name);
    row.phone = Set(new.phone);
    row.parent_name = Set(new.parent_name);
    row.parent_phone = Set(new.parent_phone);
    student::Entity::update(row).exec(&txn).await?;
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}

#[utoipa::path(post, path = "/api/students/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn archive_student(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    me.need(Area::Arxiv, 1)?;
    let txn = groups::lock(&s.db).await?;
    let old = find(&txn, &me, id).await?;
    if old.archived_at.is_some() == a.archived {
        return Ok(());
    }
    let elsewhere = enroll::Entity::find()
        .filter(enroll::Column::StudentId.eq(id))
        .filter(enroll::Column::ToDay.is_null())
        .filter(enroll::Column::GroupId.not_in_subquery(groups::visible(&me)));
    if a.archived && elsewhere.count(&txn).await? > 0 {
        return Err(ApiError::Conflict(
            "Boshqa filialda ham o'qiydi, faqat o'z guruhingizdan chiqaring",
        ));
    }
    let what = format!("O'quvchi: {}", old.name);
    let mut row: student::ActiveModel = old.into();
    row.archived_at = Set(a.archived.then(Utc::now));
    student::Entity::update(row).exec(&txn).await?;
    let n = close_or_reopen(&txn, &me, Side::Student(id), a.archived).await?;
    let changes = match n {
        0 => vec![],
        n if a.archived => vec![format!("{n} ta guruhdan chiqdi")],
        n => vec![format!("{n} ta guruhiga qaytdi")],
    };
    audit::write(&txn, Some(&me), Kind::archived(a.archived), what, changes).await?;
    Ok(txn.commit().await?)
}

// --- yaqinlari ---
#[derive(Deserialize, ToSchema)]
pub struct RelativeForm {
    /// Kimi: "Buvisi", "Akasi Jasur"
    pub name: String,
    pub phone: String,
}
/// Yana bir yaqini: ota-ona oladigan xabarlarni oladi, kabinetga ham kira oladi.
#[utoipa::path(post, path = "/api/students/{id}/relatives", params(("id" = i64, Path)), request_body = RelativeForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn add_relative(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<RelativeForm>,
) -> Result<(), ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    me.need(Area::Telefon, 1)?;
    let name = clean(&form.name, 60, "Kimi ekanini yozing")?;
    let phone = parse_phone(&form.phone)?;
    let txn = groups::lock(&s.db).await?;
    let kid = live(&txn, &me, id).await?;
    let own = relative::Entity::find()
        .filter(relative::Column::StudentId.eq(id))
        .all(&txn)
        .await?;
    let main = [&kid.phone, &kid.parent_phone];
    if main.contains(&&Some(phone.clone())) || own.iter().any(|r| r.phone == phone) {
        return Err(ApiError::Conflict("Bu raqam shu o'quvchida bor"));
    }
    if own.len() >= 6 {
        return Err(ApiError::Conflict("Ko'pi bilan 6 ta yaqini yoziladi"));
    }
    let changes = vec![format!("Yaqini qo'shildi: {name}")];
    relative::Entity::insert(relative::ActiveModel {
        student_id: Set(id),
        name: Set(name),
        phone: Set(phone),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    let what = format!("O'quvchi: {}", kid.name);
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}
/// Shu zahoti xabar olmaydi va kabinetda bu o'quvchini ko'rmaydi.
#[utoipa::path(post, path = "/api/relatives/{id}/remove", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn remove_relative(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    me.need(Area::Telefon, 1)?;
    let txn = groups::lock(&s.db).await?;
    let row = relative::Entity::find_by_id(id).one(&txn).await?;
    let row = row.ok_or(ApiError::NotFound)?;
    let kid = live(&txn, &me, row.student_id).await?;
    relative::Entity::delete_by_id(id).exec(&txn).await?;
    let what = format!("O'quvchi: {}", kid.name);
    let changes = vec![format!("Yaqini olib tashlandi: {}", row.name)];
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}

#[derive(Deserialize, ToSchema)]
pub struct NoteForm {
    pub text: String,
}
#[utoipa::path(post, path = "/api/students/{id}/notes", params(("id" = i64, Path)), request_body = NoteForm, responses((status = 200, description = "Bajarildi"), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn add_note(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<NoteForm>,
) -> Result<(), ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    let text = clean(&form.text, 1000, "Izoh yozing")?;
    let txn = s.db.begin().await?;
    let found = find(&txn, &me, id).await?;
    student_note::Entity::insert(student_note::ActiveModel {
        student_id: Set(id),
        at: Set(Utc::now()),
        who: Set(me.name.clone()),
        text: Set(text),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    let what = format!("O'quvchi: {}", found.name);
    let changes = vec!["Izoh qo'shildi".into()];
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}

// --- guruhdagi o'qishi ---
/// Guruhga yozadi, tarix uchun matn qaytaradi. `groups::lock` ichida chaqiriladi.
async fn join(
    txn: &DatabaseTransaction,
    me: &Me,
    student: i64,
    group: i64,
    trial: bool,
    debt: i64,
) -> Result<String, ApiError> {
    let g = groups::find(txn, me, group)
        .await
        .map_err(|_| ApiError::Invalid("Guruhni tanlang"))?;
    if g.archived_at.is_some() {
        return Err(ApiError::Conflict("Guruh arxivda"));
    }
    let open = enroll::Entity::find()
        .filter(enroll::Column::StudentId.eq(student))
        .filter(enroll::Column::GroupId.eq(group))
        .filter(enroll::Column::ToDay.is_null());
    if open.count(txn).await? > 0 {
        return Err(ApiError::Conflict("O'quvchi shu guruhda o'qiyapti"));
    }
    enroll::Entity::insert(enroll::ActiveModel {
        student_id: Set(student),
        group_id: Set(group),
        from_day: Set(today()),
        trial: Set(trial),
        opening_debt: Set(debt),
        who: Set(me.name.clone()),
        ..Default::default()
    })
    .exec(txn)
    .await?;
    settle(txn, pair(student, group), Settle::Again).await?;
    let how = if trial { ", sinov darsidan" } else { "" };
    Ok(format!("«{}» guruhiga qo'shildi{how}", g.name))
}
#[derive(Deserialize, ToSchema)]
pub struct EnrollForm {
    pub group_id: i64,
    pub trial: bool,
    /// Boshqa filial yoki guruh o'quvchisini raqamini bilgan xodimgina qo'shadi
    pub phone: Option<String>,
}
#[utoipa::path(post, path = "/api/students/{id}/enrolls", params(("id" = i64, Path)), request_body = EnrollForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn enroll_student(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<EnrollForm>,
) -> Result<(), ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    let txn = groups::lock(&s.db).await?;
    let found = match &form.phone {
        Some(p) => student::Entity::find_by_id(id)
            .filter(by_phone(&parse_phone(p)?))
            .one(&txn)
            .await?
            .ok_or(ApiError::NotFound)?,
        None => find(&txn, &me, id).await?,
    };
    if found.archived_at.is_some() {
        return Err(ApiError::Conflict("O'quvchi arxivda, avval uni qaytaring"));
    }
    let change = join(&txn, &me, id, form.group_id, form.trial, 0).await?;
    lead::follow(&txn, &me).await?;
    let what = format!("O'quvchi: {}", found.name);
    audit::write(&txn, Some(&me), Kind::Edit, what, vec![change]).await?;
    Ok(txn.commit().await?)
}

/// O'qish, uning o'quvchisi va guruhi. Begonasi topilmaydi.
pub(crate) async fn find_enroll(
    txn: &DatabaseTransaction,
    me: &Me,
    id: i64,
) -> Result<(enroll::Model, student::Model, study_group::Model), ApiError> {
    let e = enroll::Entity::find_by_id(id)
        .one(txn)
        .await?
        .ok_or(ApiError::NotFound)?;
    let g = groups::find(txn, me, e.group_id).await?;
    let s = find(txn, me, e.student_id).await?;
    Ok((e, s, g))
}
/// Sinovdan keyin qabul qilish: undan oldingi darslar bepul qoladi.
#[utoipa::path(post, path = "/api/enrolls/{id}/accept", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn accept_trial(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    let txn = groups::lock(&s.db).await?;
    accept(&txn, &me, id).await?;
    Ok(txn.commit().await?)
}
/// `groups::lock` ichida. Lidi bo'lsa, u ham o'quvchi bosqichiga o'tadi.
pub(crate) async fn accept(txn: &DatabaseTransaction, me: &Me, id: i64) -> Result<(), ApiError> {
    let (e, person, g) = find_enroll(txn, me, id).await?;
    if !e.trial || e.to_day.is_some() {
        return Err(ApiError::Conflict("Bu o'quvchi sinovda emas"));
    }
    let mut row: enroll::ActiveModel = e.into();
    row.trial = Set(false);
    row.paid_from = Set(Some(today()));
    enroll::Entity::update(row).exec(txn).await?;
    settle(txn, pair(person.id, g.id), Settle::Again).await?;
    let what = format!("O'quvchi: {}", person.name);
    let change = format!("«{}» guruhiga sinovdan qabul qilindi", g.name);
    lead::accepted(txn, me, person.id, &change).await?;
    audit::write(txn, Some(me), Kind::Edit, what, vec![change]).await?;
    Ok(())
}
/// Rad etilgan lid sinovdagi guruhidan chiqadi.
pub(crate) async fn leave(txn: &DatabaseTransaction, me: &Me, id: i64) -> Result<(), ApiError> {
    let (e, person, g) = find_enroll(txn, me, id).await?;
    let mut row: enroll::ActiveModel = e.into();
    row.to_day = Set(Some(today()));
    row.closed_by = Set(None);
    enroll::Entity::update(row).exec(txn).await?;
    settle(txn, pair(person.id, g.id), Settle::Again).await?;
    let what = format!("O'quvchi: {}", person.name);
    let change = format!("«{}» guruhidan chiqdi, {}", g.name, day_text(today()));
    audit::write(txn, Some(me), Kind::Edit, what, vec![change]).await?;
    Ok(())
}
/// Lidni guruhga yozadi. O'quvchi kartasi bo'lsa o'shani oladi, bo'lmasa ochadi.
pub(crate) async fn admit(
    txn: &DatabaseTransaction,
    me: &Me,
    card: Option<student::Model>,
    form: StudentForm,
    group: i64,
    trial: bool,
) -> Result<(i64, String), ApiError> {
    let person = form.check()?;
    let card = match card {
        Some(c) => Some(c),
        None => person.known(txn).await?,
    };
    let (id, name, kind) = match card {
        Some(c) if c.archived_at.is_some() => {
            return Err(ApiError::Conflict("O'quvchi arxivda, avval uni qaytaring"));
        }
        Some(c) => (c.id, c.name, Kind::Edit),
        None => (person.insert(txn).await?, person.name.clone(), Kind::Add),
    };
    let change = join(txn, me, id, group, trial, 0).await?;
    let what = format!("O'quvchi: {name}");
    audit::write(txn, Some(me), kind, what, vec![change.clone()]).await?;
    Ok((id, change))
}

#[derive(Deserialize, ToSchema)]
pub struct LeaveForm {
    /// false: bugun xato chiqarilgan bo'lsa, qaytaradi
    pub left: bool,
}
#[utoipa::path(post, path = "/api/enrolls/{id}/leave", params(("id" = i64, Path)), request_body = LeaveForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn leave_group(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<LeaveForm>,
) -> Result<(), ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    if me.is_teacher() {
        return Err(ApiError::Forbidden);
    }
    let txn = groups::lock(&s.db).await?;
    let (e, person, g) = find_enroll(&txn, &me, id).await?;
    if e.to_day.is_some() == form.left {
        return Ok(());
    }
    if !form.left {
        if e.to_day != Some(today()) {
            return Err(ApiError::Conflict("Uni guruhga qaytadan qo'shing"));
        }
        let open = enroll::Entity::find()
            .filter(enroll::Column::StudentId.eq(e.student_id))
            .filter(enroll::Column::GroupId.eq(e.group_id))
            .filter(enroll::Column::ToDay.is_null());
        if person.archived_at.is_some() || g.archived_at.is_some() || open.count(&txn).await? > 0 {
            return Err(ApiError::Conflict("Uni guruhga qaytadan qo'shing"));
        }
    }
    let mut row: enroll::ActiveModel = e.into();
    row.to_day = Set(form.left.then(today));
    row.closed_by = Set(None);
    enroll::Entity::update(row).exec(&txn).await?;
    settle(&txn, pair(person.id, g.id), Settle::Again).await?;
    lead::follow(&txn, &me).await?;
    let what = format!("O'quvchi: {}", person.name);
    let change = if form.left {
        format!("«{}» guruhidan chiqdi, {}", g.name, day_text(today()))
    } else {
        format!("«{}» guruhiga qaytdi", g.name)
    };
    audit::write(&txn, Some(&me), Kind::Edit, what, vec![change]).await?;
    Ok(txn.commit().await?)
}

// --- daftardan ko'chirish ---
#[derive(Deserialize, ToSchema)]
pub struct ImportRow {
    #[serde(flatten)]
    pub student: StudentForm,
    /// Guruh nomi, bo'sh bo'lishi mumkin
    pub group: String,
    /// Eski qarz, butun so'mda
    pub debt: i64,
}
#[derive(Deserialize, ToSchema)]
pub struct ImportForm {
    pub rows: Vec<ImportRow>,
    /// Faqat tekshiradi, saqlamaydi
    pub dry: bool,
}
#[derive(Clone, Copy, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ImportState {
    New,
    /// Tizimda bor, guruhga qo'shiladi
    Join,
    /// Hammasi bor, o'tkazib yuboriladi
    Skip,
    Error,
}
#[derive(Serialize, ToSchema)]
pub struct ImportCheck {
    pub state: ImportState,
    pub error: Option<String>,
}
/// Yo hammasi saqlanadi, yo hech biri. Bitta faylni qayta yuklasa, takror yozilmaydi.
#[utoipa::path(post, path = "/api/students/import", request_body = ImportForm, responses((status = 200, description = "Bajarildi", body = [ImportCheck]), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn import_students(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<ImportForm>,
) -> Result<Json<Vec<ImportCheck>>, ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    if me.is_teacher() {
        return Err(ApiError::Forbidden);
    }
    if form.rows.is_empty() || form.rows.len() > 1000 {
        return Err(ApiError::Invalid("Bir martada 1 dan 1000 gacha qator"));
    }
    let txn = groups::lock(&s.db).await?;
    let list = study_group::Entity::find()
        .filter(groups::scope(&me))
        .filter(study_group::Column::ArchivedAt.is_null())
        .all(&txn)
        .await?;
    let mut checks = vec![];
    for r in &form.rows {
        checks.push(match import_one(&txn, &me, &list, r).await {
            Ok(state) => ImportCheck { state, error: None },
            Err(e) => ImportCheck {
                state: ImportState::Error,
                error: Some(match e {
                    ApiError::Invalid(m) | ApiError::Conflict(m) => m.into(),
                    ApiError::Refused(m) => m,
                    other => return Err(other),
                }),
            },
        });
    }
    let n = |state| checks.iter().filter(|c| c.state == state).count();
    if form.dry {
        // Haqiqiy yozib ko'rildi, endi izsiz qaytariladi: tekshiruv saqlash bilan bir xil natija beradi.
        txn.rollback().await?;
        return Ok(Json(checks));
    }
    if n(ImportState::Error) > 0 {
        return Err(ApiError::Refused(format!(
            "{} ta qatorda xato bor, hech narsa saqlanmadi",
            n(ImportState::Error)
        )));
    }
    let changes = vec![format!(
        "{} ta yangi, {} ta guruhga qo'shildi",
        n(ImportState::New),
        n(ImportState::Join)
    )];
    let what = "O'quvchilar Excel'dan ko'chirildi".into();
    audit::write(&txn, Some(&me), Kind::Add, what, changes).await?;
    txn.commit().await?;
    Ok(Json(checks))
}
async fn import_one(
    txn: &DatabaseTransaction,
    me: &Me,
    groups: &[study_group::Model],
    r: &ImportRow,
) -> Result<ImportState, ApiError> {
    let person = r.student.check()?;
    person.reachable()?;
    let name = r.group.trim().to_lowercase();
    let mut same = groups.iter().filter(|g| g.name.to_lowercase() == name);
    let group = match (name.is_empty(), same.next(), same.next()) {
        (true, ..) => None,
        (_, Some(g), None) => Some(g.id),
        (_, None, _) => return Err(ApiError::Refused(format!("«{}» guruhi yo'q", r.group))),
        _ => return Err(ApiError::Conflict("Bu nomli guruh ikki filialda bor")),
    };
    if !(0..=100_000_000).contains(&r.debt) {
        return Err(ApiError::Invalid("Qarzni to'g'ri yozing"));
    }
    if r.debt > 0 {
        if group.is_none() {
            return Err(ApiError::Invalid("Qarz qaysi guruhniki, guruhini yozing"));
        }
        if !me.can(Area::Tolovlar, 2) {
            return Err(ApiError::Invalid("Qarz yozishga ruxsatingiz yo'q"));
        }
    }
    let (id, state) = match person.known(txn).await? {
        Some(old) if old.archived_at.is_some() => {
            return Err(ApiError::Conflict("Arxivda bor, avval uni qaytaring"));
        }
        Some(old) => (old.id, ImportState::Join),
        None => (person.insert(txn).await?, ImportState::New),
    };
    let Some(g) = group else {
        return Ok(match state {
            ImportState::Join => ImportState::Skip,
            other => other,
        });
    };
    // Shu guruhda oldin ham o'qigan bo'lsa, qayta yuklangan fayl uni tiriltirmaydi.
    let been = enroll::Entity::find()
        .filter(enroll::Column::StudentId.eq(id))
        .filter(enroll::Column::GroupId.eq(g));
    if been.count(txn).await? > 0 {
        return Ok(ImportState::Skip);
    }
    join(txn, me, id, g, false, r.debt).await?;
    Ok(state)
}
