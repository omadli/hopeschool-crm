//! Guruhlar, haftalik jadval va dars ko'chirish. Hisob-kitob `timetable` da, bu yerda baza va ruxsat.
use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{Months, NaiveDate, Utc};
use sea_orm::QueryTrait;
use sea_orm::{
    ActiveValue::Set, Condition, DatabaseTransaction, ExprTrait, QueryOrder, QuerySelect,
    TransactionTrait, entity::prelude::*, sea_query::SelectStatement,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, Archive, ErrorBody,
    audit::{self, Kind, diff},
    auth::{Area, Me},
    clean,
    entity::{
        branch, course, enroll, group_plan, holiday, lesson, lesson_change, lesson_move, mark,
        photo, role, room, setting, staff, student, study_group,
    },
    letter,
    money::{Settle, first, settle},
    panel::money,
    timetable::{
        Busy, Class, Held, MoveError, Plan, Slot, Table, WEEK, day_text, long_day, plus, tashkent,
        today, valid_time,
    },
};

// --- kim nimani ko'radi ---
/// Xodimga ko'rinadigan guruhlar: o'qituvchiga o'ziniki (qaysi filialda bo'lsa ham), filial xodimiga
/// o'z filialiniki.
pub fn scope(me: &Me) -> Condition {
    let c = Condition::all();
    if me.is_teacher() {
        return c.add(study_group::Column::TeacherId.eq(me.staff_id));
    }
    match me.branch_id {
        Some(b) => c.add(study_group::Column::BranchId.eq(b)),
        None => c,
    }
}
/// `scope` bilan bir xil qoida, xotiradagi guruh uchun.
fn sees(me: &Me, c: &Class) -> bool {
    if me.is_teacher() {
        return c.teacher_id == me.staff_id;
    }
    me.branch_id.is_none_or(|b| b == c.branch_id)
}
/// Ko'rinadigan guruhlar id'si, ichki so'rov uchun.
pub fn visible(me: &Me) -> SelectStatement {
    study_group::Entity::find()
        .select_only()
        .column(study_group::Column::Id)
        .filter(scope(me))
        .into_query()
}
fn may_look(me: &Me) -> Result<(), ApiError> {
    let any = [
        Area::Guruhlar,
        Area::Oquvchilar,
        Area::Davomat,
        Area::Kochir,
    ];
    any.iter()
        .any(|a| me.can(*a, 1))
        .then_some(())
        .ok_or(ApiError::Forbidden)
}
pub async fn find(
    txn: &DatabaseTransaction,
    me: &Me,
    id: i64,
) -> Result<study_group::Model, ApiError> {
    study_group::Entity::find_by_id(id)
        .filter(scope(me))
        .one(txn)
        .await?
        .ok_or(ApiError::NotFound)
}
pub async fn live(
    txn: &DatabaseTransaction,
    me: &Me,
    id: i64,
) -> Result<study_group::Model, ApiError> {
    let g = find(txn, me, id).await?;
    if g.archived_at.is_some() {
        return Err(ApiError::Conflict("Guruh arxivda"));
    }
    Ok(g)
}

// --- jadvalni o'qish ---
/// Jadvalni o'zgartiruvchilar navbat bilan ishlaydi: ikki xodim bir xonani bir vaqtda band qila olmaydi.
/// Birinchi buyruq yozish bo'lgani uchun SQLite ham shu yerda kutadi.
pub async fn lock(db: &DatabaseConnection) -> Result<DatabaseTransaction, DbErr> {
    let txn = db.begin().await?;
    setting::Entity::update_many()
        .col_expr(setting::Column::Value, Expr::value(""))
        .filter(setting::Column::Key.eq("lock.schedule"))
        .exec(&txn)
        .await?;
    Ok(txn)
}
pub async fn load<C: ConnectionTrait>(db: &C) -> Result<Table, DbErr> {
    let mut table = load_since(db, today(), None).await?;
    let open: Vec<(i64, i64)> = enroll::Entity::find()
        .select_only()
        .column(enroll::Column::GroupId)
        .column(enroll::Column::StudentId)
        .filter(enroll::Column::ToDay.is_null())
        .into_tuple()
        .all(db)
        .await?;
    for (g, s) in open {
        table.members.entry(g).or_default().insert(s);
    }
    Ok(table)
}
/// Faqat ko'rsatish uchun: o'quvchilar to'qnashuvi (`kids`) kerak bo'lsa `load` olinadi.
/// `only`: o'tilgan darslar faqat shu guruhniki, boshqa guruh bilan solishtirib bo'lmaydi.
/// O'tilgan darslar `since` kunidan olinadi. Ko'chirishga oxirgi 14 kun kerak, shuncha doim bor.
pub async fn load_since<C: ConnectionTrait>(
    db: &C,
    since: NaiveDate,
    only: Option<i64>,
) -> Result<Table, DbErr> {
    let (today, now) = tashkent(Utc::now());
    let since = Ord::min(since, today - chrono::Days::new(14));
    let groups = study_group::Entity::find()
        .filter(study_group::Column::ArchivedAt.is_null())
        .order_by_asc(study_group::Column::Id)
        .all(db)
        .await?;
    let ids = || {
        study_group::Entity::find()
            .select_only()
            .column(study_group::Column::Id)
            .filter(study_group::Column::ArchivedAt.is_null())
            .into_query()
    };
    let mut plans: BTreeMap<i64, Vec<Plan>> = BTreeMap::new();
    let rows = group_plan::Entity::find()
        .filter(group_plan::Column::GroupId.in_subquery(ids()))
        .order_by_asc(group_plan::Column::FromDay);
    for p in rows.all(db).await? {
        plans.entry(p.group_id).or_default().push(p.into());
    }
    let mut rooms: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let rows = room::Entity::find()
        .filter(room::Column::ArchivedAt.is_null())
        .order_by_asc(room::Column::Id);
    for r in rows.all(db).await? {
        rooms.entry(r.branch_id).or_default().push(r.id);
    }
    let held = held(db, since, only).await?;
    Ok(Table {
        today,
        now,
        held,
        classes: groups
            .into_iter()
            .map(|g| Class {
                plans: plans.remove(&g.id).unwrap_or_default(),
                id: g.id,
                name: g.name,
                branch_id: g.branch_id,
                teacher_id: g.teacher_id,
            })
            .collect(),
        moves: lesson_move::Entity::find()
            .filter(lesson_move::Column::CancelledAt.is_null())
            .filter(lesson_move::Column::GroupId.in_subquery(ids()))
            .all(db)
            .await?,
        changes: lesson_change::Entity::find()
            .filter(lesson_change::Column::CancelledAt.is_null())
            .filter(lesson_change::Column::GroupId.in_subquery(ids()))
            .all(db)
            .await?,
        holidays: holiday::Entity::find()
            .filter(holiday::Column::ArchivedAt.is_null())
            .order_by_asc(holiday::Column::FromDay)
            .all(db)
            .await?,
        rooms,
        members: BTreeMap::new(),
    })
}
/// Belgi, baho yoki vazifa kiritilgan darslar. Hammasi olib tashlansa, dars yana oddiy bo'ladi.
async fn held<C: ConnectionTrait>(
    db: &C,
    since: NaiveDate,
    only: Option<i64>,
) -> Result<BTreeMap<(i64, NaiveDate), Held>, DbErr> {
    // Har darsga indeksdan bitta qarash: belgilar jadvali to'liq o'qilmaydi.
    let has = |only: Condition| {
        let own = Expr::col((mark::Entity, mark::Column::LessonId))
            .equals((lesson::Entity, lesson::Column::Id));
        let any = mark::Entity::find().select_only().expr(Expr::val(1));
        Expr::exists(any.filter(own).filter(only).into_query())
    };
    let came = Condition::all().add(mark::Column::Came.is_not_null());
    let graded = Condition::any()
        .add(mark::Column::Points.is_not_null())
        .add(mark::Column::Remark.ne(""));
    let own = Expr::col((photo::Entity, photo::Column::LessonId))
        .equals((lesson::Entity, lesson::Column::Id));
    let shot = photo::Entity::find().select_only().expr(Expr::val(1));
    let shot = Expr::exists(shot.filter(own).into_query());
    let rows = lesson::Entity::find()
        .expr_as(has(came), "came")
        .expr_as(has(graded).or(shot), "other")
        .filter(lesson::Column::Day.gte(since))
        .apply_if(only, |q, g| q.filter(lesson::Column::GroupId.eq(g)));
    #[derive(sea_orm::FromQueryResult)]
    struct Row {
        #[sea_orm(nested)]
        lesson: lesson::Model,
        came: bool,
        /// Baho, izoh yoki vazifa rasmi
        other: bool,
    }
    let rows = rows.into_model::<Row>().all(db).await?.into_iter();
    Ok(rows
        .filter(|r| r.came || r.other || !r.lesson.homework.is_empty())
        .map(
            |Row {
                 lesson: l, came, ..
             }| {
                let slot = Slot {
                    day: l.day,
                    start: l.start,
                    end: l.end,
                    room_id: l.room_id,
                };
                ((l.group_id, l.day), Held { slot, marked: came })
            },
        )
        .collect())
}
pub async fn taught_by<C: ConnectionTrait>(db: &C, staff: i64) -> Result<Option<String>, DbErr> {
    Ok(study_group::Entity::find()
        .filter(study_group::Column::TeacherId.eq(staff))
        .filter(study_group::Column::ArchivedAt.is_null())
        .one(db)
        .await?
        .map(|g| g.name))
}
/// Begona guruhning nomi aytilmaydi.
fn busy_text(me: &Me, b: Busy) -> String {
    match b {
        Busy::Room(c) if sees(me, c) => format!("Xona band: «{}»", c.name),
        Busy::Room(_) => "Xona band".into(),
        Busy::Teacher(c) if sees(me, c) => format!("O'qituvchi bu vaqtda «{}» guruhida", c.name),
        Busy::Teacher(_) => "O'qituvchi bu vaqtda band".into(),
    }
}
fn say(me: &Me, e: MoveError) -> String {
    match e {
        MoveError::Text(t) => t,
        MoveError::Busy(b) => busy_text(me, b),
    }
}

// --- o'qituvchilar ro'yxati ---
#[derive(Serialize, ToSchema)]
pub struct TeacherRow {
    pub id: i64,
    pub name: String,
    pub branch_id: Option<i64>,
    /// O'qituvchi rolida. Boshqa xodim ham guruh o'qitishi mumkin.
    pub teacher: bool,
}
#[utoipa::path(get, path = "/api/teachers", responses((status = 200, description = "Bajarildi", body = [TeacherRow]), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn teachers(
    State(s): State<AppState>,
    me: Me,
) -> Result<Json<Vec<TeacherRow>>, ApiError> {
    if me.is_teacher() {
        return Err(ApiError::Forbidden);
    }
    may_look(&me)?;
    let key = role::Entity::find()
        .filter(role::Column::Key.eq("teacher"))
        .one(&s.db)
        .await?
        .map(|r| r.id);
    let rows = staff::Entity::find()
        .filter(staff::Column::ArchivedAt.is_null())
        .order_by_asc(staff::Column::Name)
        .all(&s.db)
        .await?;
    let near = rows
        .into_iter()
        .filter(|t| me.branch_id.is_none() || t.branch_id.is_none() || t.branch_id == me.branch_id);
    Ok(Json(
        near.map(|t| TeacherRow {
            teacher: Some(t.role_id) == key,
            id: t.id,
            name: t.name,
            branch_id: t.branch_id,
        })
        .collect(),
    ))
}

// --- guruhlar ---
#[derive(Clone, Serialize, ToSchema)]
pub struct PlanRow {
    pub from: NaiveDate,
    /// 1 dushanba … 7 yakshanba
    pub days: Vec<u8>,
    pub start: String,
    pub end: String,
    pub room_id: i64,
    pub room: String,
}
#[derive(Serialize, ToSchema)]
pub struct GroupRow {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub course_id: Option<i64>,
    pub branch_id: i64,
    pub teacher_id: i64,
    pub teacher: String,
    /// Guruh yoki to'lovlarni ko'radigan xodimga
    pub price: Option<i64>,
    pub capacity: i32,
    /// Baho necha balli
    pub scale: i32,
    /// Bugungi jadval, hali boshlanmagan bo'lsa birinchisi
    pub plan: PlanRow,
    /// Oldinda turgan yangi jadval
    pub next: Option<PlanRow>,
    pub members: i64,
    pub trials: i64,
    pub archived: bool,
}
fn digits(days: &str) -> Vec<u8> {
    days.bytes().map(|b| b - b'0').collect()
}
#[utoipa::path(get, path = "/api/groups", responses((status = 200, description = "Bajarildi", body = [GroupRow]), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn groups(State(s): State<AppState>, me: Me) -> Result<Json<Vec<GroupRow>>, ApiError> {
    // To'lov va qarz yonida guruhning nomi turadi.
    if !me.can(Area::Tolovlar, 1) {
        may_look(&me)?;
    }
    let list = study_group::Entity::find()
        .filter(scope(&me))
        .order_by_asc(study_group::Column::Name)
        .all(&s.db)
        .await?;
    let names: BTreeMap<i64, String> = staff::Entity::find()
        .select_only()
        .columns([staff::Column::Id, staff::Column::Name])
        .into_tuple::<(i64, String)>()
        .all(&s.db)
        .await?
        .into_iter()
        .collect();
    let rooms = room_names(&s.db).await?;
    let mut plans: BTreeMap<i64, Vec<group_plan::Model>> = BTreeMap::new();
    let rows = group_plan::Entity::find()
        .filter(group_plan::Column::GroupId.in_subquery(visible(&me)))
        .order_by_asc(group_plan::Column::FromDay);
    for p in rows.all(&s.db).await? {
        plans.entry(p.group_id).or_default().push(p);
    }
    let counts: Vec<(i64, bool, i64)> = enroll::Entity::find()
        .select_only()
        .column(enroll::Column::GroupId)
        .column(enroll::Column::Trial)
        .column_as(enroll::Column::Id.count(), "n")
        .filter(enroll::Column::ToDay.is_null())
        .filter(enroll::Column::GroupId.in_subquery(visible(&me)))
        .group_by(enroll::Column::GroupId)
        .group_by(enroll::Column::Trial)
        .into_tuple()
        .all(&s.db)
        .await?;
    let count = |id: i64, trial: Option<bool>| {
        let of = counts.iter().filter(|c| c.0 == id);
        of.filter(|c| trial.is_none_or(|t| t == c.1))
            .map(|c| c.2)
            .sum()
    };
    let money = me.can(Area::Guruhlar, 1) || me.can(Area::Tolovlar, 1);
    let now = today();
    let rows = list.into_iter().filter_map(|g| {
        let all = plans.remove(&g.id)?;
        let row = |p: &group_plan::Model| PlanRow {
            from: p.from_day,
            days: digits(&p.days),
            start: p.start.clone(),
            end: p.end.clone(),
            room_id: p.room_id,
            room: rooms.get(&p.room_id).cloned().unwrap_or_default(),
        };
        let i = all.iter().rposition(|p| p.from_day <= now).unwrap_or(0);
        Some(GroupRow {
            plan: row(&all[i]),
            next: all.get(i + 1).map(row),
            members: count(g.id, None),
            trials: count(g.id, Some(true)),
            teacher: names.get(&g.teacher_id).cloned().unwrap_or_default(),
            id: g.id,
            name: g.name,
            color: g.color,
            course_id: g.course_id,
            scale: g.scale,
            branch_id: g.branch_id,
            teacher_id: g.teacher_id,
            price: money.then_some(g.price),
            capacity: g.capacity,
            archived: g.archived_at.is_some(),
        })
    });
    Ok(Json(rows.collect()))
}
pub async fn room_names<C: ConnectionTrait>(db: &C) -> Result<BTreeMap<i64, String>, DbErr> {
    let all = room::Entity::find().all(db).await?;
    Ok(all.into_iter().map(|r| (r.id, r.name)).collect())
}

#[derive(Clone, Deserialize, ToSchema)]
pub struct PlanForm {
    /// Yangi jadval qaysi kundan
    pub from: NaiveDate,
    pub days: Vec<u8>,
    pub start: String,
    pub end: String,
    pub room_id: i64,
}
impl PlanForm {
    fn check(&self) -> Result<Plan, ApiError> {
        let mut days = self.days.clone();
        days.sort();
        days.dedup();
        if days.is_empty() || days.iter().any(|d| !(1..=7).contains(d)) {
            return Err(ApiError::Invalid("Kamida bitta dars kunini tanlang"));
        }
        check_time(&self.start, &self.end)?;
        Ok(Plan {
            from: self.from,
            days: days.iter().map(u8::to_string).collect(),
            start: self.start.clone(),
            end: self.end.clone(),
            room_id: self.room_id,
        })
    }
}
fn check_time(start: &str, end: &str) -> Result<(), ApiError> {
    if !valid_time(start) || !valid_time(end) {
        return Err(ApiError::Invalid("Vaqtni to'liq yozing"));
    }
    if end <= start {
        return Err(ApiError::Invalid(
            "Tugash vaqti boshlanishidan keyin bo'lsin",
        ));
    }
    Ok(())
}
/// "Du, Cho, Ju 09:00–10:30, 1-xona"
fn plan_text(p: &Plan, rooms: &BTreeMap<i64, String>) -> String {
    let days: Vec<_> = digits(&p.days)
        .iter()
        .map(|d| WEEK[*d as usize - 1])
        .collect();
    let room = rooms.get(&p.room_id).map_or("", String::as_str);
    format!("{} {}–{}, {room}", days.join(", "), p.start, p.end)
}

#[derive(Deserialize, ToSchema)]
pub struct GroupForm {
    pub name: String,
    pub course_id: Option<i64>,
    /// Keyin o'zgarmaydi
    pub branch_id: i64,
    pub teacher_id: i64,
    pub price: i64,
    pub capacity: i32,
    pub plan: PlanForm,
    /// Yangi narx shu oydan. Aks holda keyingi oydan
    #[serde(default)]
    pub reprice: bool,
}
const COLORS: [&str; 7] = [
    "#2257b3", "#0b7285", "#6741d9", "#a34700", "#1d7a4f", "#a61e4d", "#495057",
];
struct Checked {
    name: String,
    teacher: String,
    course: String,
    plan: Plan,
}
async fn check(
    txn: &DatabaseTransaction,
    me: &Me,
    form: &GroupForm,
    id: i64,
) -> Result<Checked, ApiError> {
    me.need(Area::Guruhlar, 2)?;
    let name = clean(&form.name, 60, "Guruh nomini yozing")?;
    if !(0..=100_000_000).contains(&form.price) {
        return Err(ApiError::Invalid("Narxni to'g'ri yozing"));
    }
    if !(1..=200).contains(&form.capacity) {
        return Err(ApiError::Invalid("O'rinlar soni 1 dan 200 gacha bo'lsin"));
    }
    if me.branch_id.is_some_and(|b| b != form.branch_id) {
        return Err(ApiError::Invalid("Faqat o'z filialingizda guruh ochasiz"));
    }
    let branch =
        branch::Entity::find_by_id(form.branch_id).filter(branch::Column::ArchivedAt.is_null());
    if branch.count(txn).await? == 0 {
        return Err(ApiError::Invalid("Filialni tanlang"));
    }
    let teacher = staff::Entity::find_by_id(form.teacher_id)
        .filter(staff::Column::ArchivedAt.is_null())
        .one(txn)
        .await?
        .ok_or(ApiError::Invalid("O'qituvchini tanlang"))?;
    let course = match form.course_id {
        Some(c) => {
            course::Entity::find_by_id(c)
                .one(txn)
                .await?
                .ok_or(ApiError::Invalid("Kurs topilmadi"))?
                .name
        }
        None => String::new(),
    };
    let taken = study_group::Entity::find()
        .filter(study_group::Column::ArchivedAt.is_null())
        .filter(study_group::Column::BranchId.eq(form.branch_id))
        .filter(study_group::Column::Id.ne(id))
        .filter(audit::same(study_group::Column::Name, &name));
    if taken.count(txn).await? > 0 {
        return Err(ApiError::Conflict("Bu filialda shunday nomli guruh bor"));
    }
    let plan = form.plan.check()?;
    Ok(Checked {
        name,
        teacher: teacher.name,
        course,
        plan,
    })
}
fn check_room(t: &Table, branch: i64, room: i64) -> Result<(), ApiError> {
    let known = t.rooms.get(&branch).is_some_and(|r| r.contains(&room));
    known
        .then_some(())
        .ok_or(ApiError::Invalid("Xonani tanlang"))
}
async fn insert_plan(txn: &DatabaseTransaction, group: i64, p: &Plan) -> Result<(), DbErr> {
    group_plan::Entity::insert(group_plan::ActiveModel {
        group_id: Set(group),
        from_day: Set(p.from),
        days: Set(p.days.clone()),
        start: Set(p.start.clone()),
        end: Set(p.end.clone()),
        room_id: Set(p.room_id),
        ..Default::default()
    })
    .exec(txn)
    .await?;
    Ok(())
}

#[utoipa::path(post, path = "/api/groups", request_body = GroupForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_group(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<GroupForm>,
) -> Result<Json<i64>, ApiError> {
    me.need(Area::Guruhlar, 2)?;
    let txn = lock(&s.db).await?;
    let c = check(&txn, &me, &form, 0).await?;
    let t = load(&txn).await?;
    // Daftardagi guruh oldin boshlangan bo'lishi mumkin.
    if c.plan.from < t.today - chrono::Days::new(1100) || c.plan.from > plus(t.today, 366) {
        return Err(ApiError::Invalid("Boshlanish kunini tekshiring"));
    }
    check_room(&t, form.branch_id, c.plan.room_id)?;
    let new = Class {
        id: 0,
        name: c.name.clone(),
        branch_id: form.branch_id,
        teacher_id: form.teacher_id,
        plans: vec![c.plan.clone()],
    };
    if let Some(b) = t.clash(&new, t.today) {
        return Err(ApiError::Refused(busy_text(&me, b)));
    }
    let color = COLORS[study_group::Entity::find().count(&txn).await? as usize % COLORS.len()];
    let id = study_group::Entity::insert(study_group::ActiveModel {
        name: Set(c.name.clone()),
        course_id: Set(form.course_id),
        branch_id: Set(form.branch_id),
        teacher_id: Set(form.teacher_id),
        color: Set(color.into()),
        price: Set(form.price),
        capacity: Set(form.capacity),
        created_at: Set(Utc::now()),
        ..Default::default()
    })
    .exec(&txn)
    .await?
    .last_insert_id;
    insert_plan(&txn, id, &c.plan).await?;
    let changes = vec![
        format!("O'qituvchi: {}", c.teacher),
        format!("Jadval: {}", plan_text(&c.plan, &room_names(&txn).await?)),
        format!("Narxi: {} so'm", money(form.price)),
    ];
    let what = format!("Guruh: {}", c.name);
    audit::write(&txn, Some(&me), Kind::Add, what, changes).await?;
    txn.commit().await?;
    Ok(Json(id))
}

#[utoipa::path(put, path = "/api/groups/{id}", params(("id" = i64, Path)), request_body = GroupForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_group(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<GroupForm>,
) -> Result<(), ApiError> {
    me.need(Area::Guruhlar, 2)?;
    let txn = lock(&s.db).await?;
    let old = live(&txn, &me, id).await?;
    if old.branch_id != form.branch_id {
        return Err(ApiError::Invalid("Guruhning filiali o'zgarmaydi"));
    }
    let c = check(&txn, &me, &form, id).await?;
    let mut t = load(&txn).await?;
    let old_teacher = staff::Entity::find_by_id(old.teacher_id).one(&txn).await?;
    let old_course = match old.course_id {
        Some(x) => course::Entity::find_by_id(x).one(&txn).await?,
        None => None,
    };
    let mut changes = diff([
        ("Nomi", &old.name, &c.name),
        (
            "O'qituvchi",
            old_teacher.as_ref().map_or("", |x| &x.name),
            &c.teacher,
        ),
        (
            "Kurs",
            old_course.as_ref().map_or("", |x| &x.name),
            &c.course,
        ),
        ("Narxi", &money(old.price), &money(form.price)),
        (
            "O'rinlar",
            &old.capacity.to_string(),
            &form.capacity.to_string(),
        ),
    ]);
    // Forma ochiq turganda jadval o'zgarmagan bo'lsa, versiya ham ochilmaydi.
    let last = t.class(id).and_then(|x| x.plans.last());
    if !last.is_some_and(|p| p.same(&c.plan)) {
        // Yangi jadvalni yangi o'qituvchi o'tadi: bandlik ham, xabar ham unga qarab.
        if let Some(x) = t.classes.iter_mut().find(|x| x.id == id) {
            x.teacher_id = form.teacher_id;
        }
        changes.push(change_plan(&txn, &me, &mut t, id, c.plan).await?);
    }
    if old.teacher_id != form.teacher_id {
        let mut new = t.class(id).ok_or(ApiError::NotFound)?.clone();
        new.teacher_id = form.teacher_id;
        if let Some(b) = t.clash(&new, t.today) {
            return Err(ApiError::Refused(busy_text(&me, b)));
        }
    }
    if form.reprice {
        changes.push("Narxi shu oy hisobiga ham qo'yildi".into());
    }
    if changes.is_empty() {
        return Ok(());
    }
    let what = format!("Guruh: {}", c.name);
    let mut row: study_group::ActiveModel = old.into();
    row.name = Set(c.name);
    row.course_id = Set(form.course_id);
    row.teacher_id = Set(form.teacher_id);
    row.price = Set(form.price);
    row.capacity = Set(form.capacity);
    study_group::Entity::update(row).exec(&txn).await?;
    if form.reprice {
        let all = Condition::all().add(enroll::Column::GroupId.eq(id));
        settle(&txn, all, Settle::Reprice).await?;
    }
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}

/// Doimiy jadvalni `plan.from` dan o'zgartiradi. Undan oldingi darslar joyida qoladi.
async fn change_plan(
    txn: &DatabaseTransaction,
    me: &Me,
    t: &mut Table,
    id: i64,
    plan: Plan,
) -> Result<String, ApiError> {
    let mut class = t.class(id).ok_or(ApiError::NotFound)?.clone();
    check_room(t, class.branch_id, plan.room_id)?;
    if plan.from > plus(t.today, 366) {
        return Err(ApiError::Invalid("Boshlanish kunini tekshiring"));
    }
    if let Some(e) = t.plan_error(id, &plan) {
        return Err(ApiError::Refused(e));
    }
    let before = class.plan_on(plan.from).or(class.plans.first()).cloned();
    let from = plan.from;
    class.set_plan(plan.clone());
    // Yangi jadvaldan keyingi ko'chirishlar ma'nosini yo'qotadi.
    let dropped =
        |m: &lesson_move::Model| m.group_id == id && m.from_day >= from && m.to_day >= from;
    t.moves.retain(|m| !dropped(m));
    if let Some(b) = t.clash(&class, from) {
        return Err(ApiError::Refused(busy_text(me, b)));
    }
    lesson_move::Entity::update_many()
        .col_expr(lesson_move::Column::CancelledAt, Expr::value(Utc::now()))
        .filter(lesson_move::Column::GroupId.eq(id))
        .filter(lesson_move::Column::CancelledAt.is_null())
        .filter(lesson_move::Column::FromDay.gte(from))
        .filter(lesson_move::Column::ToDay.gte(from))
        .exec(txn)
        .await?;
    group_plan::Entity::delete_many()
        .filter(group_plan::Column::GroupId.eq(id))
        .filter(group_plan::Column::FromDay.gte(from))
        .exec(txn)
        .await?;
    if class.plans.iter().any(|p| p.from == from) {
        insert_plan(txn, id, &plan).await?;
    }
    if let Some(c) = t.classes.iter_mut().find(|c| c.id == id) {
        *c = class;
    }
    // Yangi jadvalda dars bo'lmaydigan kunning bekor qilingani ham kerak emas.
    if let Some(c) = t.class(id) {
        let own = |x: &&lesson_change::Model| !x.extra && x.group_id == id && x.day >= from;
        let idle = t.changes.iter().filter(own);
        let idle: Vec<i64> = idle
            .filter(|x| t.set(c, x.day).is_none())
            .map(|x| x.id)
            .collect();
        end_changes(txn, &idle).await?;
        t.changes.retain(|x| !idle.contains(&x.id));
    }
    let rooms = room_names(txn).await?;
    let before = before.map_or(String::new(), |p| plan_text(&p, &rooms));
    if let Some(c) = t.class(id) {
        let title = format!("Dars jadvali o'zgardi: {}", c.name);
        let news = format!("{}dan: {}", day_text(from), plan_text(&plan, &rooms));
        letter::announce(txn, me, (id, c.teacher_id), title, vec![news]).await?;
    }
    let all = Condition::all().add(enroll::Column::GroupId.eq(id));
    settle(txn, all, Settle::Again).await?;
    Ok(format!(
        "Jadval {}dan: {before} → {}",
        day_text(from),
        plan_text(&plan, &rooms)
    ))
}
#[utoipa::path(put, path = "/api/groups/{id}/plan", params(("id" = i64, Path)), request_body = PlanForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_plan(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<PlanForm>,
) -> Result<(), ApiError> {
    me.need(Area::Guruhlar, 2)?;
    let plan = form.check()?;
    let txn = lock(&s.db).await?;
    let g = live(&txn, &me, id).await?;
    let mut t = load(&txn).await?;
    let last = t.class(id).and_then(|x| x.plans.last());
    if last.is_some_and(|p| p.same(&plan) && p.from <= plan.from) {
        return Err(ApiError::Conflict("Jadval o'zgarmadi"));
    }
    let change = change_plan(&txn, &me, &mut t, id, plan).await?;
    let what = format!("Guruh: {}", g.name);
    audit::write(&txn, Some(&me), Kind::Edit, what, vec![change]).await?;
    Ok(txn.commit().await?)
}

#[utoipa::path(post, path = "/api/groups/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn archive_group(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.need(Area::Guruhlar, 2)?;
    me.need(Area::Arxiv, 1)?;
    let txn = lock(&s.db).await?;
    let g = find(&txn, &me, id).await?;
    if g.archived_at.is_some() == a.archived {
        return Ok(());
    }
    let what = format!("Guruh: {}", g.name);
    let name = g.name.clone();
    let mut row: study_group::ActiveModel = g.clone().into();
    row.archived_at = Set(a.archived.then(Utc::now));
    study_group::Entity::update(row).exec(&txn).await?;
    if !a.archived {
        // Turgan vaqtida joyini boshqa guruh egallagan yoki o'qituvchisi ketgan bo'lishi mumkin.
        let alive = |n: u64| n > 0;
        let teacher = staff::Entity::find_by_id(g.teacher_id)
            .filter(staff::Column::ArchivedAt.is_null())
            .count(&txn);
        let branch = branch::Entity::find_by_id(g.branch_id)
            .filter(branch::Column::ArchivedAt.is_null())
            .count(&txn);
        if !alive(teacher.await?) || !alive(branch.await?) {
            return Err(ApiError::Conflict(
                "Avval o'qituvchisi va filialini arxivdan qaytaring",
            ));
        }
        let taken = study_group::Entity::find()
            .filter(study_group::Column::ArchivedAt.is_null())
            .filter(study_group::Column::BranchId.eq(g.branch_id))
            .filter(study_group::Column::Id.ne(id))
            .filter(audit::same(study_group::Column::Name, &name));
        if taken.count(&txn).await? > 0 {
            return Err(ApiError::Conflict("Bu filialda shunday nomli guruh bor"));
        }
        let t = load(&txn).await?;
        let class = t.class(id).ok_or(ApiError::NotFound)?;
        if let Some(b) = t.clash(class, t.today) {
            return Err(ApiError::Refused(format!(
                "Qaytarib bo'lmaydi. {}",
                busy_text(&me, b)
            )));
        }
    }
    let n = close_or_reopen(&txn, &me, Side::Group(id), a.archived).await?;
    let changes = match n {
        0 => vec![],
        n if a.archived => vec![format!("{n} o'quvchining o'qishi tugadi")],
        n => vec![format!("{n} o'quvchi qaytdi")],
    };
    audit::write(&txn, Some(&me), Kind::archived(a.archived), what, changes).await?;
    Ok(txn.commit().await?)
}

#[derive(Clone, Copy)]
pub enum Side {
    Group(i64),
    Student(i64),
}
/// Arxivga solinsa, ochiq o'qishlar bugun tugaydi. Shu kuniyoq qaytarilsa davom etadi, keyinroq
/// qaytarilsa bugundan yangidan boshlanadi: oradagi oylar qarz bo'lmaydi.
pub async fn close_or_reopen(
    txn: &DatabaseTransaction,
    me: &Me,
    side: Side,
    close: bool,
) -> Result<usize, ApiError> {
    let now = today();
    let (mine, tag) = match side {
        Side::Group(id) => (enroll::Column::GroupId.eq(id), "group"),
        Side::Student(id) => (enroll::Column::StudentId.eq(id), "student"),
    };
    let all = Condition::all().add(mine.clone());
    if close {
        let n = enroll::Entity::update_many()
            .col_expr(enroll::Column::ToDay, Expr::value(now))
            .col_expr(enroll::Column::ClosedBy, Expr::value(tag))
            .filter(mine)
            .filter(enroll::Column::ToDay.is_null())
            .exec(txn)
            .await?;
        settle(txn, all, Settle::Again).await?;
        crate::lead::follow(txn, me).await?;
        return Ok(n.rows_affected as usize);
    }
    let closed = enroll::Entity::find()
        .filter(mine)
        .filter(enroll::Column::ClosedBy.eq(tag))
        .all(txn)
        .await?;
    let mut n = 0;
    for e in closed {
        let ready = match side {
            Side::Group(_) => {
                student::Entity::find_by_id(e.student_id)
                    .filter(student::Column::ArchivedAt.is_null())
                    .count(txn)
                    .await?
            }
            Side::Student(_) => {
                study_group::Entity::find_by_id(e.group_id)
                    .filter(study_group::Column::ArchivedAt.is_null())
                    .count(txn)
                    .await?
            }
        } > 0;
        let open = enroll::Entity::find()
            .filter(enroll::Column::StudentId.eq(e.student_id))
            .filter(enroll::Column::GroupId.eq(e.group_id))
            .filter(enroll::Column::ToDay.is_null())
            .count(txn)
            .await?
            > 0;
        let mut row: enroll::ActiveModel = e.clone().into();
        row.closed_by = Set(None);
        let back = ready && !open;
        if back && e.to_day == Some(now) {
            row.to_day = Set(None);
        }
        enroll::Entity::update(row).exec(txn).await?;
        if back && e.to_day != Some(now) {
            enroll::Entity::insert(enroll::ActiveModel {
                student_id: Set(e.student_id),
                group_id: Set(e.group_id),
                from_day: Set(now),
                trial: Set(e.trial),
                opening_debt: Set(0),
                who: Set(me.name.clone()),
                ..Default::default()
            })
            .exec(txn)
            .await?;
        }
        n += usize::from(back);
    }
    settle(txn, all, Settle::Again).await?;
    crate::lead::follow(txn, me).await?;
    Ok(n)
}

// --- haftalik jadval ---
#[derive(Deserialize, IntoParams)]
pub struct Range {
    pub from: NaiveDate,
    /// Ko'pi bilan 62 kun
    pub to: NaiveDate,
    pub group: Option<i64>,
}
impl Range {
    pub fn days(&self) -> Result<Vec<NaiveDate>, ApiError> {
        if self.to < self.from || self.to > plus(self.from, 62) {
            return Err(ApiError::Invalid("Muddat ko'pi bilan 2 oy bo'lsin"));
        }
        let all = self.from.iter_days();
        Ok(all.take_while(|d| *d <= self.to).collect())
    }
}
#[derive(Serialize, ToSchema)]
pub struct Lesson {
    pub group_id: i64,
    #[serde(flatten)]
    pub slot: Slot,
    pub room: String,
    pub can_move: bool,
    /// Davomat kiritilgan
    pub marked: bool,
    pub moved: Option<Moved>,
    /// Jadvaldan tashqari qo'yilgan
    pub extra: Option<Why>,
}
#[derive(Serialize, ToSchema)]
pub struct Why {
    pub reason: String,
    pub who: String,
}
/// Bekor qilingan dars.
#[derive(Serialize, ToSchema)]
pub struct Cancelled {
    pub id: i64,
    pub group_id: i64,
    #[serde(flatten)]
    pub slot: Slot,
    pub room: String,
    #[serde(flatten)]
    pub why: Why,
    /// Tiklashga nima xalaqit beradi
    pub stuck: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub struct Moved {
    pub id: i64,
    pub from: NaiveDate,
    pub reason: String,
    pub who: String,
    /// O'z vaqtiga qaytarishga nima xalaqit beradi
    pub stuck: Option<String>,
}
/// Eski kunida ko'rinadigan iz: dars qaysi kunga ketgan.
#[derive(Serialize, ToSchema)]
pub struct Gone {
    pub group_id: i64,
    pub day: NaiveDate,
    pub to: NaiveDate,
}
#[derive(Serialize, ToSchema)]
pub struct HolidayRow {
    pub id: i64,
    pub name: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub archived: bool,
}
impl From<holiday::Model> for HolidayRow {
    fn from(h: holiday::Model) -> Self {
        Self {
            id: h.id,
            name: h.name,
            from: h.from_day,
            to: h.to_day,
            archived: h.archived_at.is_some(),
        }
    }
}
#[derive(Serialize, ToSchema)]
pub struct Schedule {
    /// Toshkent vaqti bo'yicha
    pub today: NaiveDate,
    pub lessons: Vec<Lesson>,
    pub gone: Vec<Gone>,
    pub cancelled: Vec<Cancelled>,
    pub holidays: Vec<HolidayRow>,
}
#[utoipa::path(get, path = "/api/schedule", params(Range), responses((status = 200, description = "Bajarildi", body = Schedule), (status = 403, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn schedule(
    State(s): State<AppState>,
    me: Me,
    Query(r): Query<Range>,
) -> Result<Json<Schedule>, ApiError> {
    may_look(&me)?;
    let days = r.days()?;
    let t = load_since(&s.db, r.from, None).await?;
    let rooms = room_names(&s.db).await?;
    let mine: Vec<&Class> = t
        .classes
        .iter()
        .filter(|c| r.group.is_none_or(|g| g == c.id))
        .filter(|c| sees(&me, c))
        .collect();
    let mut lessons = vec![];
    let mut gone = vec![];
    let mut cancelled = vec![];
    for day in &days {
        for c in &mine {
            if let Some(slot) = t.lesson(c, *day) {
                let moved = t.move_to(c.id, *day).map(|m| Moved {
                    id: m.id,
                    from: m.from_day,
                    reason: m.reason.clone(),
                    who: m.who.clone(),
                    stuck: t.undo_error(m).map(|e| say(&me, e)),
                });
                lessons.push(Lesson {
                    group_id: c.id,
                    room: rooms.get(&slot.room_id).cloned().unwrap_or_default(),
                    can_move: t.can_move(c, *day),
                    marked: t.held.get(&(c.id, *day)).is_some_and(|h| h.marked),
                    extra: t.extra(c.id, *day).map(|x| Why {
                        reason: x.reason.clone(),
                        who: x.who.clone(),
                    }),
                    slot,
                    moved,
                });
            } else if let Some(x) = t.off(c.id, *day).filter(|_| t.holiday(*day).is_none()) {
                cancelled.push(Cancelled {
                    id: x.id,
                    group_id: c.id,
                    room: rooms.get(&x.room_id).cloned().unwrap_or_default(),
                    slot: Slot {
                        day: x.day,
                        start: x.start.clone(),
                        end: x.end.clone(),
                        room_id: x.room_id,
                    },
                    why: Why {
                        reason: x.reason.clone(),
                        who: x.who.clone(),
                    },
                    stuck: t.restore_error(x).map(|e| say(&me, e)),
                });
            }
            if let Some(m) = t.move_from(c.id, *day).filter(|m| m.to_day != *day) {
                gone.push(Gone {
                    group_id: c.id,
                    day: *day,
                    to: m.to_day,
                });
            }
        }
    }
    lessons.sort_by(|a, b| (a.slot.day, &a.slot.start).cmp(&(b.slot.day, &b.slot.start)));
    let holidays = t.holidays.iter();
    Ok(Json(Schedule {
        today: t.today,
        lessons,
        gone,
        cancelled,
        holidays: holidays
            .filter(|h| h.from_day <= r.to && h.to_day >= r.from)
            .cloned()
            .map(Into::into)
            .collect(),
    }))
}

// --- dars ko'chirish ---
#[derive(Clone, Deserialize, ToSchema)]
pub struct MoveItem {
    /// Ko'chadigan darsning hozirgi kuni
    pub from: NaiveDate,
    #[serde(flatten)]
    pub to: Slot,
}
#[derive(Deserialize, ToSchema)]
pub struct MoveForm {
    pub items: Vec<MoveItem>,
    pub reason: String,
    /// Faqat tekshiradi, saqlamaydi
    pub dry: bool,
}
#[derive(Serialize, ToSchema)]
pub struct MoveCheck {
    pub error: Option<String>,
    /// Shu vaqtda boshqa guruhda darsi bor o'quvchilar
    pub kids: usize,
}
#[utoipa::path(post, path = "/api/groups/{id}/moves", params(("id" = i64, Path)), request_body = MoveForm, responses((status = 200, description = "Bajarildi", body = [MoveCheck]), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn move_lessons(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<MoveForm>,
) -> Result<Json<Vec<MoveCheck>>, ApiError> {
    me.need(Area::Kochir, 2)?;
    if form.items.is_empty() || form.items.len() > 62 {
        return Err(ApiError::Invalid("Ko'chiriladigan darsni tanlang"));
    }
    let reason: String = form.reason.trim().chars().take(200).collect();
    // Tekshirish navbat kutmaydi va hech narsa yozmaydi.
    let txn = if form.dry {
        s.db.begin().await?
    } else {
        lock(&s.db).await?
    };
    let g = live(&txn, &me, id).await?;
    let rooms = room_names(&txn).await?;
    let mut t = load(&txn).await?;
    let c = t.class(id).ok_or(ApiError::NotFound)?.clone();
    let (mut checks, mut changes, mut news) = (vec![], vec![], vec![]);
    for item in &form.items {
        let to = &item.to;
        let error = if check_time(&to.start, &to.end).is_err() {
            Some("Tugash vaqti boshlanishidan keyin bo'lsin".into())
        } else if check_room(&t, c.branch_id, to.room_id).is_err() {
            Some("Xonani tanlang".into())
        } else {
            t.move_error(&c, item.from, to).map(|e| say(&me, e))
        };
        if let (Some(e), false) = (&error, form.dry) {
            return Err(ApiError::Refused(e.clone()));
        }
        let kids = t.kids(&c, to);
        if error.is_none() {
            let was = t.lesson(&c, item.from).ok_or(ApiError::NotFound)?;
            let text = |s: &Slot| {
                let room = rooms.get(&s.room_id).map_or("", String::as_str);
                format!("{} {}, {room}", day_text(s.day), s.start)
            };
            changes.push(format!("Dars: {} → {}", text(&was), text(to)));
            let room = rooms.get(&to.room_id).map_or("", String::as_str);
            news.push(format!(
                "{} {} o'rniga {}, soat {}–{}, {room}",
                day_text(was.day),
                was.start,
                long_day(to.day),
                to.start,
                to.end
            ));
            apply(&txn, &me, &mut t, &c, item, &reason, form.dry).await?;
        }
        checks.push(MoveCheck { error, kids });
    }
    if form.dry {
        return Ok(Json(checks));
    }
    if !reason.is_empty() {
        changes.push(format!("Sababi: {reason}"));
    }
    let what = format!("Dars ko'chirildi: {}", g.name);
    letter::announce(&txn, &me, (id, g.teacher_id), what.clone(), news).await?;
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    txn.commit().await?;
    Ok(Json(checks))
}
/// Ko'chirilgan dars yana ko'chirilsa, o'sha yozuv yangilanadi. O'z vaqtiga tushsa, bekor bo'ladi.
async fn apply(
    txn: &DatabaseTransaction,
    me: &Me,
    t: &mut Table,
    c: &Class,
    item: &MoveItem,
    reason: &str,
    dry: bool,
) -> Result<(), ApiError> {
    let to = &item.to;
    // Qo'shimcha darsning o'zi suriladi: qaytadigan "o'z vaqti" yo'q.
    let mut extra = t.changes.iter_mut().filter(|x| x.extra);
    if let Some(x) = extra.find(|x| x.group_id == c.id && x.day == item.from) {
        (x.day, x.start, x.end, x.room_id) = (to.day, to.start.clone(), to.end.clone(), to.room_id);
        if !dry {
            let row = lesson_change::ActiveModel {
                id: sea_orm::ActiveValue::Unchanged(x.id),
                day: Set(x.day),
                start: Set(x.start.clone()),
                end: Set(x.end.clone()),
                room_id: Set(x.room_id),
                ..Default::default()
            };
            lesson_change::Entity::update(row).exec(txn).await?;
        }
        return Ok(());
    }
    let old = t.move_to(c.id, item.from).cloned();
    let home = old.as_ref().is_some_and(|m| {
        let plan = c.plan_on(m.from_day);
        m.from_day == to.day
            && plan
                .is_some_and(|p| (&p.start, &p.end, p.room_id) == (&to.start, &to.end, to.room_id))
    });
    let mut row = lesson_move::Model {
        id: old.as_ref().map_or(0, |m| m.id),
        group_id: c.id,
        from_day: old.as_ref().map_or(item.from, |m| m.from_day),
        to_day: to.day,
        start: to.start.clone(),
        end: to.end.clone(),
        room_id: to.room_id,
        reason: reason.into(),
        who: me.name.clone(),
        at: Utc::now(),
        cancelled_at: home.then(Utc::now),
    };
    if !dry {
        let mut active = lesson_move::ActiveModel::from(row.clone());
        if row.id > 0 {
            active = active.reset_all();
            active.id = sea_orm::ActiveValue::Unchanged(row.id);
            lesson_move::Entity::update(active).exec(txn).await?;
        } else {
            active.id = sea_orm::ActiveValue::NotSet;
            active = active.reset_all();
            row.id = lesson_move::Entity::insert(active)
                .exec(txn)
                .await?
                .last_insert_id;
        }
    }
    if let Some(m) = old {
        t.moves.retain(|x| x.id != m.id || x.to_day != m.to_day);
    }
    if !home {
        t.moves.push(row);
    }
    Ok(())
}

#[utoipa::path(post, path = "/api/moves/{id}/undo", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn undo_move(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    me.need(Area::Kochir, 2)?;
    let txn = lock(&s.db).await?;
    let t = load(&txn).await?;
    let m = t.moves.iter().find(|m| m.id == id);
    let m = m.ok_or(ApiError::NotFound)?;
    let g = live(&txn, &me, m.group_id).await?;
    let class = t.class(g.id).ok_or(ApiError::NotFound)?;
    if !t.can_move(class, m.to_day) {
        return Err(ApiError::Conflict("Bu darsni endi o'zgartirib bo'lmaydi"));
    }
    if let Some(e) = t.undo_error(m) {
        return Err(ApiError::Refused(say(&me, e)));
    }
    lesson_move::Entity::update_many()
        .col_expr(lesson_move::Column::CancelledAt, Expr::value(Utc::now()))
        .filter(lesson_move::Column::Id.eq(id))
        .exec(&txn)
        .await?;
    let change = format!(
        "Dars {}dan {}ga, o'z vaqtiga qaytdi",
        day_text(m.to_day),
        day_text(m.from_day)
    );
    let start = class.plan_on(m.from_day).map_or("", |p| p.start.as_str());
    let news = format!("{}, soat {start} da bo'ladi", long_day(m.from_day));
    let title = format!("Dars o'z vaqtiga qaytdi: {}", g.name);
    letter::announce(&txn, &me, (g.id, g.teacher_id), title, vec![news]).await?;
    let what = format!("Dars ko'chirildi: {}", g.name);
    audit::write(&txn, Some(&me), Kind::Edit, what, vec![change]).await?;
    Ok(txn.commit().await?)
}

// --- bekor qilish va qo'shimcha dars ---
async fn end_changes(txn: &DatabaseTransaction, ids: &[i64]) -> Result<(), DbErr> {
    lesson_change::Entity::update_many()
        .col_expr(
            lesson_change::Column::CancelledAt,
            Expr::value(Some(Utc::now())),
        )
        .filter(lesson_change::Column::Id.is_in(ids.iter().copied()))
        .exec(txn)
        .await?;
    Ok(())
}
fn new_change(
    me: &Me,
    group: i64,
    extra: bool,
    at: Slot,
    reason: &str,
) -> lesson_change::ActiveModel {
    lesson_change::ActiveModel {
        group_id: Set(group),
        day: Set(at.day),
        extra: Set(extra),
        start: Set(at.start),
        end: Set(at.end),
        room_id: Set(at.room_id),
        reason: Set(reason.into()),
        who: Set(me.name.clone()),
        at: Set(Utc::now()),
        ..Default::default()
    }
}
#[derive(Deserialize, ToSchema)]
pub struct OffForm {
    /// Bekor bo'ladigan dars kunlari
    pub days: Vec<NaiveDate>,
    pub reason: String,
}
/// Darslarni bekor qiladi. Qo'shimcha dars bo'lsa, u olib tashlanadi. Oylik to'lov o'zgarmaydi.
#[utoipa::path(post, path = "/api/groups/{id}/off", params(("id" = i64, Path)), request_body = OffForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn cancel_lessons(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<OffForm>,
) -> Result<(), ApiError> {
    me.need(Area::Kochir, 2)?;
    let days: std::collections::BTreeSet<_> = form.days.into_iter().collect();
    if days.is_empty() || days.len() > 62 {
        return Err(ApiError::Invalid("Bekor qilinadigan darsni tanlang"));
    }
    let reason: String = form.reason.trim().chars().take(200).collect();
    let txn = lock(&s.db).await?;
    let g = live(&txn, &me, id).await?;
    let t = load(&txn).await?;
    let c = t.class(id).ok_or(ApiError::NotFound)?;
    let (mut changes, mut news) = (vec![], vec![]);
    for day in days {
        let Some(at) = t.lesson(c, day).filter(|_| t.can_move(c, day)) else {
            return Err(ApiError::Refused(format!(
                "{} kungi darsni bekor qilib bo'lmaydi",
                day_text(day)
            )));
        };
        changes.push(format!("Dars: {} {}", day_text(day), at.start));
        // O'tib ketgan kunni tartibga solish hech kimni bezovta qilmaydi.
        if day >= t.today {
            news.push(format!(
                "{}, soat {}–{} dagi dars bo'lmaydi",
                long_day(day),
                at.start,
                at.end
            ));
        }
        match t.extra(id, day) {
            Some(x) => end_changes(&txn, &[x.id]).await?,
            None => {
                let row = new_change(&me, id, false, at, &reason);
                lesson_change::Entity::insert(row).exec(&txn).await?;
            }
        }
    }
    if !reason.is_empty() {
        changes.push(format!("Sababi: {reason}"));
    }
    let what = format!("Dars bekor qilindi: {}", g.name);
    if !news.is_empty() {
        letter::announce(&txn, &me, (id, g.teacher_id), what.clone(), news).await?;
    }
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}
#[utoipa::path(post, path = "/api/offs/{id}/undo", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn restore_lesson(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    me.need(Area::Kochir, 2)?;
    let txn = lock(&s.db).await?;
    let t = load(&txn).await?;
    let x = t.changes.iter().find(|x| x.id == id && !x.extra);
    let x = x.ok_or(ApiError::NotFound)?;
    let g = live(&txn, &me, x.group_id).await?;
    if let Some(e) = t.restore_error(x) {
        return Err(ApiError::Refused(say(&me, e)));
    }
    end_changes(&txn, &[id]).await?;
    let what = format!("Dars tiklandi: {}", g.name);
    let at = t.class(g.id).and_then(|c| t.set(c, x.day));
    if let Some(at) = at.filter(|at| at.day >= t.today) {
        let news = format!(
            "{}, soat {}–{} dagi dars bo'ladi",
            long_day(at.day),
            at.start,
            at.end
        );
        letter::announce(&txn, &me, (g.id, g.teacher_id), what.clone(), vec![news]).await?;
    }
    let change = format!("Dars: {} {}", day_text(x.day), x.start);
    audit::write(&txn, Some(&me), Kind::Edit, what, vec![change]).await?;
    Ok(txn.commit().await?)
}
#[derive(Deserialize, ToSchema)]
pub struct ExtraForm {
    #[serde(flatten)]
    pub at: Slot,
    pub reason: String,
    /// Faqat tekshiradi, saqlamaydi
    pub dry: bool,
}
/// Jadvaldan tashqari bitta dars.
#[utoipa::path(post, path = "/api/groups/{id}/extra", params(("id" = i64, Path)), request_body = ExtraForm, responses((status = 200, description = "Bajarildi", body = MoveCheck), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn add_lesson(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<ExtraForm>,
) -> Result<Json<MoveCheck>, ApiError> {
    me.need(Area::Kochir, 2)?;
    let at = form.at;
    check_time(&at.start, &at.end)?;
    let reason: String = form.reason.trim().chars().take(200).collect();
    // Tekshirish navbat kutmaydi va hech narsa yozmaydi.
    let txn = if form.dry {
        s.db.begin().await?
    } else {
        lock(&s.db).await?
    };
    let g = live(&txn, &me, id).await?;
    let t = load(&txn).await?;
    let c = t.class(id).ok_or(ApiError::NotFound)?;
    check_room(&t, c.branch_id, at.room_id)?;
    let error = t.place_error(c, None, &at).map(|e| say(&me, e));
    let kids = t.kids(c, &at);
    if form.dry {
        return Ok(Json(MoveCheck { error, kids }));
    }
    if let Some(e) = error {
        return Err(ApiError::Refused(e));
    }
    let rooms = room_names(&txn).await?;
    let room = rooms.get(&at.room_id).map_or("", String::as_str);
    let news = format!("{}, soat {}–{}, {room}", long_day(at.day), at.start, at.end);
    let mut changes = vec![format!("Dars: {} {}, {room}", day_text(at.day), at.start)];
    if !reason.is_empty() {
        changes.push(format!("Sababi: {reason}"));
    }
    lesson_change::Entity::insert(new_change(&me, id, true, at, &reason))
        .exec(&txn)
        .await?;
    let what = format!("Qo'shimcha dars: {}", g.name);
    letter::announce(&txn, &me, (id, g.teacher_id), what.clone(), vec![news]).await?;
    audit::write(&txn, Some(&me), Kind::Add, what, changes).await?;
    txn.commit().await?;
    Ok(Json(MoveCheck { error: None, kids }))
}

#[derive(Deserialize, IntoParams)]
pub struct FreeFor {
    /// Ko'chadigan dars kuni. Qo'shimcha dars uchun berilmaydi
    pub day: Option<NaiveDate>,
    pub start: String,
    pub end: String,
    pub room_id: i64,
}
/// O'qituvchi ham, xona ham bo'sh yaqin kunlar.
#[utoipa::path(get, path = "/api/groups/{id}/free", params(("id" = i64, Path), FreeFor), responses((status = 200, description = "Bajarildi", body = [NaiveDate]), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn free_days(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Query(q): Query<FreeFor>,
) -> Result<Json<Vec<NaiveDate>>, ApiError> {
    me.need(Area::Kochir, 2)?;
    check_time(&q.start, &q.end)?;
    let txn = s.db.begin().await?;
    live(&txn, &me, id).await?;
    let t = load(&txn).await?;
    let c = t.class(id).ok_or(ApiError::NotFound)?;
    let like = Slot {
        day: q.day.unwrap_or(t.today),
        start: q.start,
        end: q.end,
        room_id: q.room_id,
    };
    Ok(Json(t.free_days(c, q.day, &like)))
}

#[derive(Serialize, ToSchema)]
pub struct Suggestion {
    pub now: Slot,
    /// Bo'sh joy topilmasa, bo'sh
    pub to: Option<Slot>,
}
/// Muddat ichidagi har bir darsga eng yaqin bo'sh joy.
#[utoipa::path(get, path = "/api/groups/{id}/suggest", params(("id" = i64, Path), Range), responses((status = 200, description = "Bajarildi", body = [Suggestion]), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn suggest(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Query(r): Query<Range>,
) -> Result<Json<Vec<Suggestion>>, ApiError> {
    me.need(Area::Kochir, 2)?;
    let days = r.days()?;
    let txn = s.db.begin().await?;
    live(&txn, &me, id).await?;
    let t = load(&txn).await?;
    let c = t.class(id).ok_or(ApiError::NotFound)?;
    let mut taken = vec![];
    let mut out = vec![];
    for day in days.into_iter().filter(|d| t.can_move(c, *d)) {
        let to = t.free_slot(c, day, plus(r.to, 1), &taken);
        taken.extend(to.as_ref().map(|s| s.day));
        let now = t.lesson(c, day).ok_or(ApiError::NotFound)?;
        out.push(Suggestion { now, to });
    }
    Ok(Json(out))
}

// --- bayramlar ---
#[utoipa::path(get, path = "/api/holidays", responses((status = 200, description = "Bajarildi", body = [HolidayRow])))]
pub async fn holidays(State(s): State<AppState>, _: Me) -> Result<Json<Vec<HolidayRow>>, ApiError> {
    let rows = holiday::Entity::find()
        .order_by_asc(holiday::Column::FromDay)
        .all(&s.db)
        .await?;
    Ok(Json(rows.into_iter().map(Into::into).collect()))
}
#[derive(Deserialize, ToSchema)]
pub struct HolidayForm {
    pub name: String,
    pub from: NaiveDate,
    pub to: NaiveDate,
}
/// Shu oyning dars kunlari o'zgarsa, oy o'rtasida kelganlarning hisobi ham o'zgaradi.
async fn resettle(txn: &DatabaseTransaction, from: NaiveDate, to: NaiveDate) -> Result<(), DbErr> {
    let month = first(today());
    if from >= month + Months::new(1) || to < month {
        return Ok(());
    }
    settle(txn, Condition::all(), Settle::Again).await
}
/// Bayramga ko'chirilgan dars yo'qolib qolmasin.
fn no_moves(t: &Table, from: NaiveDate, to: NaiveDate) -> Result<(), ApiError> {
    let hit = t.moves.iter().find(|m| from <= m.to_day && m.to_day <= to);
    match hit.and_then(|m| Some((m, t.class(m.group_id)?))) {
        Some((m, c)) => Err(ApiError::Refused(format!(
            "{} kuniga «{}» darsi ko'chirilgan, avval uni boshqa kunga o'tkazing",
            day_text(m.to_day),
            c.name
        ))),
        None => {
            let mut extra = t.changes.iter().filter(|x| x.extra);
            let hit = extra.find(|x| from <= x.day && x.day <= to);
            match hit.and_then(|x| Some((x, t.class(x.group_id)?))) {
                Some((x, c)) => Err(ApiError::Refused(format!(
                    "{} kuniga «{}» qo'shimcha darsi qo'yilgan, avval uni boshqa kunga o'tkazing",
                    day_text(x.day),
                    c.name
                ))),
                None => Ok(()),
            }
        }
    }
}
#[utoipa::path(post, path = "/api/holidays", request_body = HolidayForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_holiday(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<HolidayForm>,
) -> Result<Json<i64>, ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let name = clean(&form.name, 60, "Bayram nomini yozing")?;
    if form.to < form.from || form.to > plus(form.from, 60) {
        return Err(ApiError::Invalid("Tugash kunini tekshiring"));
    }
    let txn = lock(&s.db).await?;
    let t = load(&txn).await?;
    if form.from < t.today {
        return Err(ApiError::Invalid("Bayram bugundan oldin boshlanmasin"));
    }
    no_moves(&t, form.from, form.to)?;
    let id = holiday::Entity::insert(holiday::ActiveModel {
        name: Set(name.clone()),
        from_day: Set(form.from),
        to_day: Set(form.to),
        ..Default::default()
    })
    .exec(&txn)
    .await?
    .last_insert_id;
    resettle(&txn, form.from, form.to).await?;
    let days = vec![format!("{} – {}", day_text(form.from), day_text(form.to))];
    audit::write(&txn, Some(&me), Kind::Add, format!("Bayram: {name}"), days).await?;
    txn.commit().await?;
    Ok(Json(id))
}
#[utoipa::path(post, path = "/api/holidays/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn archive_holiday(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let txn = lock(&s.db).await?;
    let h = holiday::Entity::find_by_id(id)
        .one(&txn)
        .await?
        .ok_or(ApiError::NotFound)?;
    if h.archived_at.is_some() == a.archived {
        return Ok(());
    }
    let t = load(&txn).await?;
    if a.archived {
        // Bayram uchun ko'chirilgan joyga boshqa dars tushgan bo'lishi mumkin.
        let mut free = Table {
            holidays: vec![],
            ..t
        };
        free.holidays = holiday::Entity::find()
            .filter(holiday::Column::ArchivedAt.is_null())
            .filter(holiday::Column::Id.ne(id))
            .all(&txn)
            .await?;
        let clash = free.classes.iter().find_map(|c| free.clash(c, free.today));
        if let Some(b) = clash {
            return Err(ApiError::Refused(busy_text(&me, b)));
        }
    } else {
        no_moves(&t, h.from_day, h.to_day)?;
    }
    let what = format!("Bayram: {}", h.name);
    let (from, to) = (h.from_day, h.to_day);
    let mut row: holiday::ActiveModel = h.into();
    row.archived_at = Set(a.archived.then(Utc::now));
    holiday::Entity::update(row).exec(&txn).await?;
    resettle(&txn, from, to).await?;
    audit::write(&txn, Some(&me), Kind::archived(a.archived), what, vec![]).await?;
    Ok(txn.commit().await?)
}

// --- kurslar ---
#[derive(Serialize, ToSchema)]
pub struct CourseRow {
    pub id: i64,
    pub name: String,
    pub note: String,
    pub price: Option<i64>,
    pub on_site: bool,
    pub archived: bool,
}
#[utoipa::path(get, path = "/api/courses", responses((status = 200, description = "Bajarildi", body = [CourseRow])))]
pub async fn courses(State(s): State<AppState>, _: Me) -> Result<Json<Vec<CourseRow>>, ApiError> {
    let rows = course::Entity::find()
        .order_by_asc(course::Column::Id)
        .all(&s.db)
        .await?
        .into_iter()
        .map(|c| CourseRow {
            id: c.id,
            name: c.name,
            note: c.note,
            price: c.price,
            on_site: c.on_site,
            archived: c.archived_at.is_some(),
        });
    Ok(Json(rows.collect()))
}
#[derive(Deserialize, ToSchema)]
pub struct CourseForm {
    pub name: String,
    pub note: String,
    /// Oyiga, yangi guruhga taklif qilinadi
    pub price: Option<i64>,
    /// hopeschool.uz saytida ko'rinsin
    #[serde(default = "yes")]
    pub on_site: bool,
}
fn yes() -> bool {
    true
}
async fn free_course(txn: &DatabaseTransaction, name: &str, id: i64) -> Result<(), ApiError> {
    let taken = course::Entity::find()
        .filter(course::Column::ArchivedAt.is_null())
        .filter(course::Column::Id.ne(id))
        .filter(audit::same(course::Column::Name, name));
    if taken.count(txn).await? > 0 {
        return Err(ApiError::Conflict("Bunday kurs bor"));
    }
    Ok(())
}
impl CourseForm {
    fn check(&self) -> Result<(String, String), ApiError> {
        if self.price.is_some_and(|p| !(0..=100_000_000).contains(&p)) {
            return Err(ApiError::Invalid("Narxni to'g'ri yozing"));
        }
        let note = self.note.trim().chars().take(500).collect();
        Ok((clean(&self.name, 60, "Kurs nomini yozing")?, note))
    }
}
#[utoipa::path(post, path = "/api/courses", request_body = CourseForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_course(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<CourseForm>,
) -> Result<Json<i64>, ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let (name, note) = form.check()?;
    let txn = s.db.begin().await?;
    free_course(&txn, &name, 0).await?;
    let id = course::Entity::insert(course::ActiveModel {
        name: Set(name.clone()),
        note: Set(note),
        price: Set(form.price),
        on_site: Set(form.on_site),
        ..Default::default()
    })
    .exec(&txn)
    .await?
    .last_insert_id;
    let what = format!("Kurs: {name}");
    audit::write(&txn, Some(&me), Kind::Add, what, vec![]).await?;
    txn.commit().await?;
    Ok(Json(id))
}
async fn find_course(txn: &DatabaseTransaction, id: i64) -> Result<course::Model, ApiError> {
    course::Entity::find_by_id(id)
        .one(txn)
        .await?
        .ok_or(ApiError::NotFound)
}
#[utoipa::path(put, path = "/api/courses/{id}", params(("id" = i64, Path)), request_body = CourseForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_course(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<CourseForm>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let (name, note) = form.check()?;
    let txn = s.db.begin().await?;
    let old = find_course(&txn, id).await?;
    free_course(&txn, &name, id).await?;
    let price = |p: Option<i64>| p.map_or(String::new(), money);
    let seen = |on: bool| String::from(if on { "ko'rinadi" } else { "ko'rinmaydi" });
    let changes = diff([
        ("Nomi", &old.name, &name),
        ("Izohi", &old.note, &note),
        ("Narxi", &price(old.price), &price(form.price)),
        ("Saytda", &seen(old.on_site), &seen(form.on_site)),
    ]);
    if changes.is_empty() {
        return Ok(());
    }
    let what = format!("Kurs: {name}");
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    let mut row: course::ActiveModel = old.into();
    row.name = Set(name);
    row.note = Set(note);
    row.price = Set(form.price);
    row.on_site = Set(form.on_site);
    course::Entity::update(row).exec(&txn).await?;
    Ok(txn.commit().await?)
}
#[utoipa::path(post, path = "/api/courses/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn archive_course(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    let txn = s.db.begin().await?;
    let row = find_course(&txn, id).await?;
    if row.archived_at.is_some() == a.archived {
        return Ok(());
    }
    if !a.archived {
        free_course(&txn, &row.name, id).await?;
    }
    let what = format!("Kurs: {}", row.name);
    let mut row: course::ActiveModel = row.into();
    row.archived_at = Set(a.archived.then(Utc::now));
    course::Entity::update(row).exec(&txn).await?;
    audit::write(&txn, Some(&me), Kind::archived(a.archived), what, vec![]).await?;
    Ok(txn.commit().await?)
}
