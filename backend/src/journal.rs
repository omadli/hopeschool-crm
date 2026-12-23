//! Dars jurnali: davomat, baho, uyga vazifa va ketma-ket dars qoldirganlar.
use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Days, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, DatabaseTransaction, QueryOrder, QuerySelect, QueryTrait,
    TransactionTrait, entity::prelude::*, sea_query::OnConflict,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind, diff},
    auth::{Area, Me},
    clean,
    entity::{enroll, lesson, mark, mark::Came, setting, student, student_note, study_group},
    groups::{self, Range},
    students,
    timetable::{day_text, tashkent, today},
};

/// Shu kuni guruhda bo'lganlar. `to_day` oxirgi kuni.
fn on_day(day: NaiveDate) -> Condition {
    between(day, day)
}
fn between(from: NaiveDate, to: NaiveDate) -> Condition {
    let open = Condition::any()
        .add(enroll::Column::ToDay.is_null())
        .add(enroll::Column::ToDay.gte(from));
    Condition::all()
        .add(enroll::Column::FromDay.lte(to))
        .add(open)
}
async fn names<C: ConnectionTrait>(
    db: &C,
    enrolls: &[enroll::Model],
) -> Result<BTreeMap<i64, student::Model>, DbErr> {
    let ids = enrolls.iter().map(|e| e.student_id);
    let rows = student::Entity::find()
        .filter(student::Column::Id.is_in(ids))
        .all(db)
        .await?;
    Ok(rows.into_iter().map(|s| (s.id, s)).collect())
}

// --- jurnalni o'qish ---
#[derive(Serialize, ToSchema)]
pub struct JournalDay {
    pub day: NaiveDate,
    pub start: String,
    pub end: String,
    pub room: String,
    /// Ko'chirilgan bo'lsa, asl kuni
    pub moved_from: Option<NaiveDate>,
    pub homework: String,
}
#[derive(Serialize, ToSchema)]
pub struct Pupil {
    pub enroll_id: i64,
    pub student_id: i64,
    pub name: String,
    pub from: NaiveDate,
    pub to: Option<NaiveDate>,
    pub trial: bool,
}
#[derive(Serialize, ToSchema)]
pub struct MarkRow {
    pub enroll_id: i64,
    pub day: NaiveDate,
    pub came: Option<Came>,
    pub reason: String,
    pub grade: Option<i32>,
    pub remark: String,
}
#[derive(Serialize, ToSchema)]
pub struct Journal {
    pub today: NaiveDate,
    /// Muddat ichidagi darslar, kelgusilari ham
    pub days: Vec<JournalDay>,
    pub pupils: Vec<Pupil>,
    pub marks: Vec<MarkRow>,
}
#[utoipa::path(get, path = "/api/groups/{id}/journal", params(("id" = i64, Path), Range), responses((status = 200, description = "Bajarildi", body = Journal), (status = 404, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn journal(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Query(r): Query<Range>,
) -> Result<Json<Journal>, ApiError> {
    me.need(Area::Davomat, 1)?;
    let days = r.days()?;
    let txn = s.db.begin().await?;
    groups::find(&txn, &me, id).await?;
    let t = groups::load_since(&txn, r.from).await?;
    let rooms = groups::room_names(&txn).await?;
    let lessons = lesson::Entity::find()
        .filter(lesson::Column::GroupId.eq(id))
        .filter(lesson::Column::Day.between(r.from, r.to))
        .all(&txn)
        .await?;
    let by_day: BTreeMap<NaiveDate, &lesson::Model> = lessons.iter().map(|l| (l.day, l)).collect();
    let days = days.into_iter().filter_map(|day| {
        // Arxivdagi guruhning faqat o'tilgan darslari bor.
        let slot = match t.class(id) {
            Some(c) => t.lesson(c, day)?,
            None => t.held.get(&(id, day))?.slot.clone(),
        };
        let moved = t.move_to(id, day).map(|m| m.from_day);
        Some(JournalDay {
            day,
            room: rooms.get(&slot.room_id).cloned().unwrap_or_default(),
            start: slot.start,
            end: slot.end,
            moved_from: moved.filter(|d| *d != day),
            homework: by_day
                .get(&day)
                .map(|l| l.homework.clone())
                .unwrap_or_default(),
        })
    });
    let days = days.collect();
    let enrolls = enroll::Entity::find()
        .filter(enroll::Column::GroupId.eq(id))
        .filter(between(r.from, r.to))
        .all(&txn)
        .await?;
    let kids = names(&txn, &enrolls).await?;
    let mut pupils: Vec<Pupil> = enrolls
        .into_iter()
        .map(|e| Pupil {
            enroll_id: e.id,
            student_id: e.student_id,
            name: kids
                .get(&e.student_id)
                .map(|s| s.name.clone())
                .unwrap_or_default(),
            from: e.from_day,
            to: e.to_day,
            trial: e.trial,
        })
        .collect();
    pupils.sort_by(|a, b| (&a.name, a.enroll_id).cmp(&(&b.name, b.enroll_id)));
    let day_of: BTreeMap<i64, NaiveDate> = lessons.iter().map(|l| (l.id, l.day)).collect();
    let marks = mark::Entity::find()
        .filter(mark::Column::LessonId.is_in(day_of.keys().copied()))
        .all(&txn)
        .await?;
    Ok(Json(Journal {
        today: t.today,
        days,
        pupils,
        marks: marks
            .into_iter()
            .map(|m| MarkRow {
                enroll_id: m.enroll_id,
                day: day_of[&m.lesson_id],
                came: m.came,
                reason: m.reason,
                grade: m.grade,
                remark: m.remark,
            })
            .collect(),
    }))
}

// --- yozish ---
/// Jadval qulfi ostida: belgi qo'yilayotgan darsni shu payt hech kim ko'chira olmaydi.
struct Open {
    txn: DatabaseTransaction,
    group: study_group::Model,
    lesson: lesson::Model,
}
async fn open(db: &DatabaseConnection, me: &Me, id: i64, day: NaiveDate) -> Result<Open, ApiError> {
    me.need(Area::Davomat, 2)?;
    if day > today() {
        return Err(ApiError::Invalid("Bu dars hali bo'lmagan"));
    }
    let txn = groups::lock(db).await?;
    let group = groups::live(&txn, me, id).await?;
    let t = groups::load_since(&txn, day).await?;
    let class = t.class(id).ok_or(ApiError::NotFound)?;
    let slot = t
        .lesson(class, day)
        .ok_or(ApiError::Conflict("Bu kuni guruhda dars yo'q"))?;
    let known = lesson::Entity::find()
        .filter(lesson::Column::GroupId.eq(id))
        .filter(lesson::Column::Day.eq(day))
        .one(&txn)
        .await?;
    let lesson = match known {
        Some(l) if t.held.contains_key(&(id, day)) => l,
        old => {
            // Belgilari olib tashlangan darsning vaqti eskirgan bo'lishi mumkin, qayta yoziladi.
            let mut row = lesson::ActiveModel {
                group_id: Set(id),
                day: Set(day),
                start: Set(slot.start),
                end: Set(slot.end),
                room_id: Set(slot.room_id),
                teacher_id: Set(group.teacher_id),
                homework: Set(String::new()),
                ..Default::default()
            };
            if let Some(l) = old {
                row.id = sea_orm::ActiveValue::Unchanged(l.id);
                row.update(&txn).await?
            } else {
                row.insert(&txn).await?
            }
        }
    };
    Ok(Open { txn, group, lesson })
}
impl Open {
    /// Belgi birinchi marta qo'yilganda kim qo'ygani uning o'zida turadi, tarixga faqat tuzatish yoziladi.
    async fn done(self, me: &Me, changes: Vec<String>) -> Result<(), ApiError> {
        if !changes.is_empty() {
            let day = day_text(self.lesson.day);
            let what = format!("Jurnal tuzatildi: {}, {day}", self.group.name);
            audit::write(&self.txn, Some(me), Kind::Edit, what, changes).await?;
        }
        Ok(self.txn.commit().await?)
    }
    /// So'ralgan o'quvchilar va ularning shu darsdagi belgisi.
    async fn pupils(
        &self,
        ids: Vec<i64>,
    ) -> Result<BTreeMap<i64, (String, Option<mark::Model>)>, ApiError> {
        let enrolls = enroll::Entity::find()
            .filter(enroll::Column::Id.is_in(ids.iter().copied()))
            .filter(enroll::Column::GroupId.eq(self.group.id))
            .filter(on_day(self.lesson.day))
            .all(&self.txn)
            .await?;
        if ids.iter().any(|id| enrolls.iter().all(|e| e.id != *id)) {
            return Err(ApiError::Conflict("O'quvchi bu kuni guruhda bo'lmagan"));
        }
        let kids = names(&self.txn, &enrolls).await?;
        let marks = mark::Entity::find()
            .filter(mark::Column::LessonId.eq(self.lesson.id))
            .filter(mark::Column::EnrollId.is_in(ids))
            .all(&self.txn)
            .await?;
        let mut marks: BTreeMap<i64, _> = marks.into_iter().map(|m| (m.enroll_id, m)).collect();
        let row = |e: &enroll::Model| {
            let name = kids.get(&e.student_id).map(|s| s.name.clone());
            (e.id, (name.unwrap_or_default(), marks.remove(&e.id)))
        };
        Ok(enrolls.iter().map(row).collect())
    }
    async fn save(
        &self,
        me: &Me,
        enroll: i64,
        old: Option<&mark::Model>,
        edit: impl FnOnce(&mut mark::ActiveModel),
    ) -> Result<(), DbErr> {
        let mut row: mark::ActiveModel = match old {
            Some(m) => m.clone().into(),
            None => mark::ActiveModel {
                lesson_id: Set(self.lesson.id),
                enroll_id: Set(enroll),
                came: Set(None),
                reason: Set(String::new()),
                grade: Set(None),
                remark: Set(String::new()),
                ..Default::default()
            },
        };
        edit(&mut row);
        row.who = Set(me.name.clone());
        row.at = Set(Utc::now());
        row.save(&self.txn).await?;
        Ok(())
    }
}
fn came_text(came: Option<Came>, reason: &str) -> String {
    match came {
        None => "belgisiz".into(),
        Some(Came::Keldi) => "keldi".into(),
        Some(Came::Kechikdi) => "kechikdi".into(),
        Some(Came::Kelmadi) if reason.is_empty() => "kelmadi, sababsiz".into(),
        Some(Came::Kelmadi) => format!("kelmadi, sababi: {reason}"),
    }
}

#[derive(Deserialize, ToSchema)]
pub struct MarkItem {
    pub enroll_id: i64,
    /// Bo'sh: belgi olib tashlanadi
    pub came: Option<Came>,
    /// Faqat kelmaganga
    pub reason: String,
}
#[derive(Deserialize, ToSchema)]
pub struct MarksForm {
    pub day: NaiveDate,
    pub items: Vec<MarkItem>,
}
#[utoipa::path(put, path = "/api/groups/{id}/marks", params(("id" = i64, Path)), request_body = MarksForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_marks(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<MarksForm>,
) -> Result<(), ApiError> {
    if form.items.is_empty() || form.items.len() > 300 {
        return Err(ApiError::Invalid("O'quvchini tanlang"));
    }
    let at = open(&s.db, &me, id, form.day).await?;
    let mut kids = at
        .pupils(form.items.iter().map(|i| i.enroll_id).collect())
        .await?;
    let mut changes = vec![];
    for item in form.items {
        // Bir o'quvchi ikki marta yuborilsa, birinchisi olinadi.
        let Some((name, old)) = kids.remove(&item.enroll_id) else {
            continue;
        };
        let away = item.came == Some(Came::Kelmadi);
        let reason: String = item.reason.trim().chars().take(200).collect();
        let reason = if away { reason } else { String::new() };
        let was = old
            .as_ref()
            .map_or((None, ""), |m| (m.came, m.reason.as_str()));
        if was == (item.came, reason.as_str()) {
            continue;
        }
        if was.0.is_some() {
            let (a, b) = (came_text(was.0, was.1), came_text(item.came, &reason));
            changes.push(format!("{name}: {a} → {b}"));
        }
        at.save(&me, item.enroll_id, old.as_ref(), |row| {
            row.came = Set(item.came);
            row.reason = Set(reason);
        })
        .await?;
    }
    at.done(&me, changes).await
}

#[derive(Deserialize, ToSchema)]
pub struct GradeForm {
    pub day: NaiveDate,
    pub enroll_id: i64,
    /// 2 dan 5 gacha. Bo'sh: baho olib tashlanadi
    pub grade: Option<i32>,
    pub remark: String,
}
#[utoipa::path(put, path = "/api/groups/{id}/grades", params(("id" = i64, Path)), request_body = GradeForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_grade(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<GradeForm>,
) -> Result<(), ApiError> {
    if form.grade.is_some_and(|g| !(2..=5).contains(&g)) {
        return Err(ApiError::Invalid("Baho 2 dan 5 gacha bo'ladi"));
    }
    let remark: String = form.remark.trim().chars().take(300).collect();
    let at = open(&s.db, &me, id, form.day).await?;
    let mut kids = at.pupils(vec![form.enroll_id]).await?;
    let (name, old) = kids.remove(&form.enroll_id).ok_or(ApiError::NotFound)?;
    let was = old
        .as_ref()
        .map_or((None, ""), |m| (m.grade, m.remark.as_str()));
    let away = old.as_ref().is_some_and(|m| m.came == Some(Came::Kelmadi));
    if away && form.grade.is_some() && form.grade != was.0 {
        return Err(ApiError::Conflict("Kelmagan o'quvchiga baho qo'yilmaydi"));
    }
    let mut changes = vec![];
    let text = |g: Option<i32>| g.map(|g| g.to_string()).unwrap_or_default();
    if was.0.is_some() {
        changes.extend(diff([(
            &format!("{name}, bahosi"),
            &text(was.0),
            &text(form.grade),
        )]));
    }
    if !was.1.is_empty() {
        changes.extend(diff([(&format!("{name}, izohi"), was.1, &remark)]));
    }
    at.save(&me, form.enroll_id, old.as_ref(), |row| {
        row.grade = Set(form.grade);
        row.remark = Set(remark);
    })
    .await?;
    at.done(&me, changes).await
}

#[derive(Deserialize, ToSchema)]
pub struct HomeworkForm {
    pub day: NaiveDate,
    pub text: String,
}
#[utoipa::path(put, path = "/api/groups/{id}/homework", params(("id" = i64, Path)), request_body = HomeworkForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_homework(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<HomeworkForm>,
) -> Result<(), ApiError> {
    let text = form.text.trim();
    if text.chars().count() > 2000 {
        return Err(ApiError::Invalid("Vazifa matni juda uzun"));
    }
    let at = open(&s.db, &me, id, form.day).await?;
    let old = at.lesson.homework.clone();
    let mut row: lesson::ActiveModel = at.lesson.clone().into();
    row.homework = Set(text.into());
    row.update(&at.txn).await?;
    let changes = if old.is_empty() {
        vec![]
    } else {
        diff([("Uyga vazifa", &old, text)])
    };
    at.done(&me, changes).await
}

// --- bitta o'quvchi ---
#[derive(Serialize, ToSchema)]
pub struct StudentMark {
    pub group_id: i64,
    #[serde(flatten)]
    pub mark: MarkRow,
}
/// Oxirgi 3 oylik belgilar, yangisi oldinda. Faqat xodimga ko'rinadigan guruhlardagisi.
#[utoipa::path(get, path = "/api/students/{id}/marks", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = [StudentMark]), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn student_marks(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<Json<Vec<StudentMark>>, ApiError> {
    me.need(Area::Davomat, 1)?;
    let txn = s.db.begin().await?;
    students::find(&txn, &me, id).await?;
    let mine = enroll::Entity::find()
        .select_only()
        .column(enroll::Column::Id)
        .filter(enroll::Column::StudentId.eq(id))
        .filter(enroll::Column::GroupId.in_subquery(groups::visible(&me)))
        .into_query();
    let mut rows = marks_since(&txn, mine, 92).await?;
    rows.sort_by_key(|(l, _)| std::cmp::Reverse((l.day, l.id)));
    let list = rows.into_iter().map(|(l, m)| StudentMark {
        group_id: l.group_id,
        mark: MarkRow {
            enroll_id: m.enroll_id,
            day: l.day,
            came: m.came,
            reason: m.reason,
            grade: m.grade,
            remark: m.remark,
        },
    });
    Ok(Json(list.collect()))
}
async fn marks_since<C: ConnectionTrait>(
    db: &C,
    enrolls: sea_orm::sea_query::SelectStatement,
    days: u64,
) -> Result<Vec<(lesson::Model, mark::Model)>, DbErr> {
    let recent = lesson::Entity::find().filter(lesson::Column::Day.gte(today() - Days::new(days)));
    let ids = recent.clone().select_only().column(lesson::Column::Id);
    let marks = mark::Entity::find()
        .filter(mark::Column::EnrollId.in_subquery(enrolls))
        .filter(mark::Column::LessonId.in_subquery(ids.into_query()))
        .all(db)
        .await?;
    let lessons = lesson::Entity::find()
        .filter(lesson::Column::Id.is_in(marks.iter().map(|m| m.lesson_id)))
        .all(db)
        .await?;
    let lessons: BTreeMap<i64, _> = lessons.into_iter().map(|l| (l.id, l)).collect();
    let pair = |m: mark::Model| Some((lessons.get(&m.lesson_id)?.clone(), m));
    Ok(marks.into_iter().filter_map(pair).collect())
}

// --- ketma-ket dars qoldirganlar ---
const LIMIT: &str = "miss_limit";
async fn limit<C: ConnectionTrait>(db: &C) -> Result<usize, DbErr> {
    let row = setting::Entity::find_by_id(LIMIT).one(db).await?;
    Ok(row.and_then(|r| r.value.parse().ok()).unwrap_or(2))
}
#[derive(Serialize, ToSchema)]
pub struct Contact {
    pub at: DateTime<Utc>,
    pub who: String,
    pub text: String,
}
#[derive(Serialize, ToSchema)]
pub struct Risk {
    pub enroll_id: i64,
    pub student_id: i64,
    pub group_id: i64,
    pub name: String,
    pub parent_name: String,
    /// Telefon ruxsati bo'lmasa bo'sh
    pub phone: Option<String>,
    pub parent_phone: Option<String>,
    /// Ketma-ket nechta dars
    pub streak: usize,
    /// Shundan sababli
    pub excused: usize,
    /// Oxirgi kelgan kuni
    pub seen: Option<NaiveDate>,
    /// Oxirgi kelganidan keyingi bog'lanish
    pub contact: Option<Contact>,
}
#[derive(Serialize, ToSchema)]
pub struct Risks {
    pub limit: usize,
    /// Bog'lanilmaganlar oldinda, keyin ko'p qoldirganlar
    pub rows: Vec<Risk>,
}
/// Belgilar yangisidan eskisiga: (ketma-ket kelmagan, shundan sababli, oxirgi kelgan kuni).
fn streak(marks: &[(NaiveDate, Came, bool)]) -> (usize, usize, Option<NaiveDate>) {
    let away: Vec<_> = marks
        .iter()
        .take_while(|(_, c, _)| *c == Came::Kelmadi)
        .collect();
    let excused = away.iter().filter(|(_, _, why)| *why).count();
    (
        away.len(),
        excused,
        marks.get(away.len()).map(|(d, _, _)| *d),
    )
}
#[utoipa::path(get, path = "/api/risks", responses((status = 200, description = "Bajarildi", body = Risks), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn risks(State(s): State<AppState>, me: Me) -> Result<Json<Risks>, ApiError> {
    me.need(Area::Davomat, 1)?;
    let txn = s.db.begin().await?;
    let limit = limit(&txn).await?;
    let now = enroll::Entity::find()
        .filter(enroll::Column::ToDay.is_null())
        .filter(enroll::Column::GroupId.in_subquery(groups::visible(&me)));
    let ids = now.clone().select_only().column(enroll::Column::Id);
    let mut marks: BTreeMap<i64, Vec<(NaiveDate, Came, bool)>> = BTreeMap::new();
    for (l, m) in marks_since(&txn, ids.into_query(), 180).await? {
        if let Some(came) = m.came {
            let list = marks.entry(m.enroll_id).or_default();
            list.push((l.day, came, !m.reason.is_empty()));
        }
    }
    let mut found = BTreeMap::new();
    for (id, mut list) in marks {
        list.sort_by_key(|m| std::cmp::Reverse(m.0));
        let got = streak(&list);
        if got.0 >= limit {
            found.insert(id, got);
        }
    }
    let enrolls = now
        .filter(enroll::Column::Id.is_in(found.keys().copied()))
        .all(&txn)
        .await?;
    let kids = names(&txn, &enrolls).await?;
    let notes = student_note::Entity::find()
        .filter(student_note::Column::EnrollId.is_in(found.keys().copied()))
        .order_by_asc(student_note::Column::Id)
        .all(&txn)
        .await?;
    let phones = me.can(Area::Telefon, 1);
    let rows = enrolls.into_iter().filter_map(|e| {
        let kid = kids.get(&e.student_id)?.clone();
        let (streak, excused, seen) = found[&e.id];
        let contact = notes
            .iter()
            .rev()
            .find(|n| n.enroll_id == Some(e.id))
            .filter(|n| seen.is_none_or(|d| tashkent(n.at).0 > d))
            .map(|n| Contact {
                at: n.at,
                who: n.who.clone(),
                text: n.text.clone(),
            });
        Some(Risk {
            enroll_id: e.id,
            student_id: e.student_id,
            group_id: e.group_id,
            name: kid.name,
            parent_name: kid.parent_name,
            phone: kid.phone.filter(|_| phones),
            parent_phone: kid.parent_phone.filter(|_| phones),
            streak,
            excused,
            seen,
            contact,
        })
    });
    let mut rows: Vec<Risk> = rows.collect();
    rows.sort_by_key(|r| (r.contact.is_some(), std::cmp::Reverse(r.streak)));
    Ok(Json(Risks { limit, rows }))
}

#[derive(Deserialize, ToSchema)]
pub struct LimitForm {
    /// 1 dan 10 gacha
    pub limit: usize,
}
#[utoipa::path(put, path = "/api/risks/limit", request_body = LimitForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_limit(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<LimitForm>,
) -> Result<(), ApiError> {
    me.need(Area::Sozlamalar, 2)?;
    if !(1..=10).contains(&form.limit) {
        return Err(ApiError::Invalid("1 dan 10 gacha son tanlang"));
    }
    let txn = s.db.begin().await?;
    let old = limit(&txn).await?.to_string();
    let new = form.limit.to_string();
    let changes = diff([("Nechta darsdan keyin", &old, &new)]);
    setting::Entity::insert(setting::ActiveModel {
        key: Set(LIMIT.into()),
        value: Set(new),
    })
    .on_conflict(
        OnConflict::column(setting::Column::Key)
            .update_column(setting::Column::Value)
            .to_owned(),
    )
    .exec_without_returning(&txn)
    .await?;
    if !changes.is_empty() {
        let what = "Dars qoldirganlar ro'yxati sozlandi".into();
        audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    }
    Ok(txn.commit().await?)
}

#[derive(Deserialize, ToSchema)]
pub struct ContactForm {
    pub text: String,
}
/// Bog'lanish natijasi o'quvchining izohlarida ham ko'rinadi.
#[utoipa::path(post, path = "/api/enrolls/{id}/contacts", params(("id" = i64, Path)), request_body = ContactForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn add_contact(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<ContactForm>,
) -> Result<(), ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    let text = clean(&form.text, 1000, "Natijasini yozing")?;
    let e = enroll::Entity::find_by_id(id)
        .filter(enroll::Column::GroupId.in_subquery(groups::visible(&me)))
        .one(&s.db)
        .await?
        .ok_or(ApiError::NotFound)?;
    student_note::Entity::insert(student_note::ActiveModel {
        student_id: Set(e.student_id),
        enroll_id: Set(Some(id)),
        at: Set(Utc::now()),
        who: Set(me.name.clone()),
        text: Set(text),
        ..Default::default()
    })
    .exec(&s.db)
    .await?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_only_the_last_run() {
        let d = |n| NaiveDate::from_ymd_opt(2027, 3, n).unwrap();
        use Came::*;
        let marks = [
            (d(9), Kelmadi, true),
            (d(7), Kelmadi, false),
            (d(5), Kechikdi, false),
            (d(3), Kelmadi, false),
        ];
        assert_eq!(streak(&marks), (2, 1, Some(d(5))));
        assert_eq!(streak(&marks[..2]), (2, 1, None));
        assert_eq!(streak(&marks[2..]), (0, 0, Some(d(5))));
        assert_eq!(streak(&[]), (0, 0, None));
    }
}
