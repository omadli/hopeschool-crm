//! Dars jurnali: davomat, baho, uyga vazifa va ketma-ket dars qoldirganlar.
use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Days, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set,
    Condition, DatabaseTransaction, ExprTrait, FromQueryResult, QueryOrder, QuerySelect,
    QueryTrait, TransactionTrait,
    entity::prelude::*,
    sea_query::{Func, OnConflict, Query as Sql},
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind, diff},
    auth::{Area, Me},
    clean,
    entity::{
        enroll, lesson, mark, mark::Came, pause, photo, setting, staff, student, student_note,
        study_group,
    },
    groups::{self, Range},
    notice, relief, students,
    timetable::{day_text, tashkent, today},
};

/// Shu kuni guruhda bo'lganlar, muzlatilgani kirmaydi. `to_day` oxirgi kuni.
pub(crate) fn on_day(day: NaiveDate) -> Condition {
    between(day, day).add(enroll::Column::Id.not_in_subquery(relief::frozen(day)))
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
    ids: impl Iterator<Item = i64>,
) -> Result<BTreeMap<i64, student::Model>, DbErr> {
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
    /// Davomati kiritilgan bo'lsa: darsni kim o'tgan, maoshi shunga yoziladi
    pub taught_by: Option<i64>,
    pub teacher: String,
    /// Vazifa rasmlari: /api/photos/{id}
    pub photos: Vec<i64>,
}
#[derive(Serialize, ToSchema)]
pub struct Pupil {
    pub enroll_id: i64,
    pub student_id: i64,
    pub name: String,
    pub from: NaiveDate,
    pub to: Option<NaiveDate>,
    pub trial: bool,
    /// Muzlatilgan kunlari
    pub pauses: Vec<relief::Pause>,
}
#[derive(Serialize, ToSchema)]
pub struct MarkRow {
    pub enroll_id: i64,
    pub day: NaiveDate,
    pub came: Option<Came>,
    pub reason: String,
    pub grade: Option<i32>,
    /// Baho necha balldan qo'yilgan
    pub out_of: i32,
    pub remark: String,
}
impl MarkRow {
    pub fn score(&self) -> Option<Score> {
        self.grade.map(|g| Score(g, self.out_of))
    }
}
/// Baho va u necha balldan ekani.
#[derive(Clone, Copy, PartialEq)]
pub struct Score(pub i32, pub i32);
impl std::fmt::Display for Score {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            Self(g, 5) => write!(f, "{g}"),
            Self(g, of) => write!(f, "{g} / {of}"),
        }
    }
}
impl Score {
    pub fn percent(self) -> i32 {
        self.0 * 100 / Ord::max(self.1, 1)
    }
    /// Rangi uchun 5 baholikdagi o'rni: 86, 71 va 56 foizdan.
    pub fn level(self) -> i32 {
        match (self.1, self.percent()) {
            (5, _) => self.0,
            (_, 86..) => 5,
            (_, 71..) => 4,
            (_, 56..) => 3,
            _ => 2,
        }
    }
    /// O'rtachasi. Guruhlarda tizim har xil bo'lsa foizda.
    pub fn mean(list: &[Self]) -> String {
        let n = list.len().max(1) as f64;
        let of = list.first().map_or(5, |s| s.1);
        if list.iter().any(|s| s.1 != of) {
            let sum: i32 = list.iter().map(|s| s.percent()).sum();
            return format!("{:.0}%", f64::from(sum) / n);
        }
        let mean = f64::from(list.iter().map(|s| s.0).sum::<i32>()) / n;
        match of {
            5 => format!("{mean:.1}"),
            _ => format!("{mean:.1} / {of}"),
        }
    }
}
#[test]
fn scores() {
    let s = |list: &[(i32, i32)]| {
        Score::mean(&list.iter().map(|x| Score(x.0, x.1)).collect::<Vec<_>>())
    };
    assert_eq!(s(&[(5, 5), (4, 5)]), "4.5");
    assert_eq!(s(&[(8, 10), (9, 10)]), "8.5 / 10");
    assert_eq!(s(&[(5, 5), (50, 100)]), "75%");
    assert_eq!(
        Score(4, 5).to_string() + &Score(8, 10).to_string(),
        "48 / 10"
    );
    let level = [(3, 5), (86, 100), (7, 10), (0, 10)].map(|x| Score(x.0, x.1).level());
    assert_eq!(level, [3, 5, 3, 2]);
}
impl From<mark::Model> for MarkRow {
    fn from(m: mark::Model) -> Self {
        Self {
            enroll_id: m.enroll_id,
            day: m.day,
            came: m.came,
            reason: m.reason,
            grade: m.points,
            out_of: m.out_of.unwrap_or(5),
            remark: m.remark,
        }
    }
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
    let t = groups::load_since(&txn, r.from, Some(id)).await?;
    let rooms = groups::room_names(&txn).await?;
    let lessons = lesson::Entity::find()
        .filter(lesson::Column::GroupId.eq(id))
        .filter(lesson::Column::Day.between(r.from, r.to))
        .all(&txn)
        .await?;
    let by_day: BTreeMap<NaiveDate, &lesson::Model> = lessons.iter().map(|l| (l.day, l)).collect();
    let staff: BTreeMap<i64, String> = staff::Entity::find()
        .filter(staff::Column::Id.is_in(lessons.iter().map(|l| l.teacher_id)))
        .all(&txn)
        .await?
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect();
    let shots: Vec<(i64, i64)> = photo::Entity::find()
        .select_only()
        .columns([photo::Column::Id, photo::Column::LessonId])
        .filter(photo::Column::LessonId.is_in(lessons.iter().map(|l| l.id)))
        .order_by_asc(photo::Column::Id)
        .into_tuple()
        .all(&txn)
        .await?;
    let days = days.into_iter().filter_map(|day| {
        // Arxivdagi guruhning faqat o'tilgan darslari bor.
        let slot = match t.class(id) {
            Some(c) => t.lesson(c, day)?,
            None => t.held.get(&(id, day))?.slot.clone(),
        };
        let moved = t.move_to(id, day).map(|m| m.from_day);
        let marked = t.held.get(&(id, day)).is_some_and(|h| h.marked);
        let by = by_day.get(&day).filter(|_| marked).map(|l| l.teacher_id);
        Some(JournalDay {
            day,
            room: rooms.get(&slot.room_id).cloned().unwrap_or_default(),
            start: slot.start,
            end: slot.end,
            moved_from: moved.filter(|d| *d != day),
            taught_by: by,
            teacher: by.and_then(|b| staff.get(&b).cloned()).unwrap_or_default(),
            homework: by_day
                .get(&day)
                .map(|l| l.homework.clone())
                .unwrap_or_default(),
            photos: by_day.get(&day).map_or(vec![], |l| {
                let own = shots.iter().filter(|p| p.1 == l.id);
                own.map(|p| p.0).collect()
            }),
        })
    });
    let days = days.collect();
    let enrolls = enroll::Entity::find()
        .filter(enroll::Column::GroupId.eq(id))
        .filter(between(r.from, r.to))
        .all(&txn)
        .await?;
    let kids = names(&txn, enrolls.iter().map(|e| e.student_id)).await?;
    let mut ice: BTreeMap<i64, Vec<relief::Pause>> = BTreeMap::new();
    let rows = pause::Entity::find()
        .filter(pause::Column::EnrollId.is_in(enrolls.iter().map(|e| e.id)))
        .filter(pause::Column::FromDay.lte(r.to))
        .filter(pause::Column::ToDay.gte(r.from));
    for p in rows.all(&txn).await? {
        ice.entry(p.enroll_id).or_default().push(p.into());
    }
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
            pauses: ice.remove(&e.id).unwrap_or_default(),
        })
        .collect();
    pupils.sort_by(|a, b| (&a.name, a.enroll_id).cmp(&(&b.name, b.enroll_id)));
    let marks = mark::Entity::find()
        .filter(mark::Column::LessonId.is_in(lessons.iter().map(|l| l.id)))
        .all(&txn)
        .await?;
    Ok(Json(Journal {
        today: t.today,
        days,
        pupils,
        marks: marks.into_iter().map(Into::into).collect(),
    }))
}

// --- yozish ---
/// Jadval qulfi ostida: belgi qo'yilayotgan darsni shu payt hech kim ko'chira olmaydi.
pub(crate) struct Open {
    pub txn: DatabaseTransaction,
    group: study_group::Model,
    pub lesson: lesson::Model,
}
pub(crate) async fn open(
    db: &DatabaseConnection,
    me: &Me,
    id: i64,
    day: NaiveDate,
) -> Result<Open, ApiError> {
    me.need(Area::Davomat, 2)?;
    if day > today() {
        return Err(ApiError::Invalid("Bu dars hali bo'lmagan"));
    }
    let txn = groups::lock(db).await?;
    let group = groups::live(&txn, me, id).await?;
    let t = groups::load_since(&txn, day, Some(id)).await?;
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
    /// Shu darsdagilarning ota-onasiga va o'ziga botdan xabar. `only` berilmasa, hammasiga.
    pub async fn tell(&self, kind: notice::Kind, only: Option<Vec<i64>>) -> Result<(), DbErr> {
        let mut enrolls = enroll::Entity::find()
            .filter(enroll::Column::GroupId.eq(self.group.id))
            .filter(on_day(self.lesson.day));
        if let Some(ids) = only {
            enrolls = enrolls.filter(enroll::Column::Id.is_in(ids));
        }
        let enrolls = enrolls.all(&self.txn).await?;
        notice::queue(&self.txn, &self.lesson, kind, enrolls).await
    }
    /// Belgi birinchi marta qo'yilganda kim qo'ygani uning o'zida turadi, tarixga faqat tuzatish yoziladi.
    pub async fn done(self, me: &Me, changes: Vec<String>) -> Result<(), ApiError> {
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
            return Err(ApiError::Conflict(
                "O'quvchi bu kuni guruhda bo'lmagan yoki muzlatilgan",
            ));
        }
        let kids = names(&self.txn, enrolls.iter().map(|e| e.student_id)).await?;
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
                day: Set(self.lesson.day),
                came: Set(None),
                reason: Set(String::new()),
                points: Set(None),
                out_of: Set(None),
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
    let (mut changes, mut touched) = (vec![], vec![]);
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
        touched.push(item.enroll_id);
    }
    crate::lead::tried(&at.txn, &touched).await?;
    at.tell(notice::Kind::Davomat, Some(touched)).await?;
    at.done(&me, changes).await
}

#[derive(Deserialize, ToSchema)]
pub struct GradeForm {
    pub day: NaiveDate,
    pub enroll_id: i64,
    /// 5 ballikda 2 dan 5 gacha, boshqasida 0 dan. Bo'sh: baho olib tashlanadi
    pub grade: Option<i32>,
    /// Ekranda ko'ringan tizim. Shu orada almashgan bo'lsa baho yozilmaydi
    pub out_of: Option<i32>,
    pub remark: String,
}
#[utoipa::path(put, path = "/api/groups/{id}/grades", params(("id" = i64, Path)), request_body = GradeForm, responses((status = 200, description = "Bajarildi"), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_grade(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<GradeForm>,
) -> Result<(), ApiError> {
    let remark: String = form.remark.trim().chars().take(300).collect();
    let at = open(&s.db, &me, id, form.day).await?;
    let mut kids = at.pupils(vec![form.enroll_id]).await?;
    let (name, old) = kids.remove(&form.enroll_id).ok_or(ApiError::NotFound)?;
    let was = old
        .as_ref()
        .map_or((None, ""), |m| (score(m), m.remark.as_str()));
    let scale = at.group.scale;
    let new = form.grade.map(|g| Score(g, form.out_of.unwrap_or(scale)));
    // Eski tizimdagi baho izohi tuzatilganda o'zicha qoladi, yangisi faqat hozirgi tizimda qo'yiladi.
    if let Some(Score(g, of)) = new.filter(|n| Some(*n) != was.0) {
        if of != scale {
            return Err(ApiError::Conflict(
                "Baho tizimi o'zgargan, sahifani yangilang",
            ));
        }
        if scale == 5 && !(2..=5).contains(&g) {
            return Err(ApiError::Invalid("Baho 2 dan 5 gacha bo'ladi"));
        }
        if !(0..=scale).contains(&g) {
            return Err(ApiError::Invalid("Baho eng yuqori balldan oshmasin"));
        }
    }
    let away = old.as_ref().is_some_and(|m| m.came == Some(Came::Kelmadi));
    if away && new.is_some() && new != was.0 {
        return Err(ApiError::Conflict("Kelmagan o'quvchiga baho qo'yilmaydi"));
    }
    let mut changes = vec![];
    let text = |g: Option<Score>| g.map(|g| g.to_string()).unwrap_or_default();
    if was.0.is_some() {
        changes.extend(diff([(
            &format!("{name}, bahosi"),
            &text(was.0),
            &text(new),
        )]));
    }
    if !was.1.is_empty() {
        changes.extend(diff([(&format!("{name}, izohi"), was.1, &remark)]));
    }
    at.save(&me, form.enroll_id, old.as_ref(), |row| {
        row.points = Set(new.map(|s| s.0));
        row.out_of = Set(new.map(|s| s.1));
        row.remark = Set(remark);
    })
    .await?;
    at.tell(notice::Kind::Dars, Some(vec![form.enroll_id]))
        .await?;
    at.done(&me, changes).await
}

fn score(m: &mark::Model) -> Option<Score> {
    Some(Score(m.points?, m.out_of.unwrap_or(5)))
}

#[derive(Deserialize, ToSchema)]
pub struct ScaleForm {
    pub scale: i32,
}
/// Baho tizimini guruhning o'qituvchisi o'zi tanlaydi. Oldingi baholar o'z tizimida qoladi.
#[utoipa::path(put, path = "/api/groups/{id}/scale", params(("id" = i64, Path)), request_body = ScaleForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_scale(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<ScaleForm>,
) -> Result<(), ApiError> {
    me.need(Area::Davomat, 2)?;
    if !(3..=100).contains(&form.scale) {
        return Err(ApiError::Invalid("Eng yuqori ball 3 dan 100 gacha bo'ladi"));
    }
    let txn = groups::lock(&s.db).await?;
    let g = groups::live(&txn, &me, id).await?;
    let say = |n: i32| format!("{n} ballik");
    let changes = diff([("Baho tizimi", &say(g.scale), &say(form.scale))]);
    if changes.is_empty() {
        return Ok(());
    }
    let what = format!("Guruh: {}", g.name);
    let mut row: study_group::ActiveModel = g.into();
    row.scale = Set(form.scale);
    row.update(&txn).await?;
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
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
    at.tell(notice::Kind::Dars, None).await?;
    let changes = if old.is_empty() {
        vec![]
    } else {
        diff([("Uyga vazifa", &old, text)])
    };
    at.done(&me, changes).await
}

#[derive(Deserialize, ToSchema)]
pub struct TaughtForm {
    pub day: NaiveDate,
    pub teacher_id: i64,
}
/// Darsni boshqa o'qituvchi o'tgan bo'lsa. Faqat davomatdan keyin: belgisiz darsning o'qituvchisini
/// `open` guruhnikidan qayta yozadi.
#[utoipa::path(put, path = "/api/groups/{id}/taught", params(("id" = i64, Path)), request_body = TaughtForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_taught(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<TaughtForm>,
) -> Result<(), ApiError> {
    me.need(Area::Guruhlar, 2)?;
    let at = open(&s.db, &me, id, form.day).await?;
    let marks = mark::Entity::find()
        .filter(mark::Column::LessonId.eq(at.lesson.id))
        .filter(mark::Column::Came.is_not_null());
    if marks.count(&at.txn).await? == 0 {
        return Err(ApiError::Conflict("Avval davomatni kiriting"));
    }
    let home = Condition::any()
        .add(staff::Column::BranchId.is_null())
        .add(staff::Column::BranchId.eq(at.group.branch_id));
    let new = staff::Entity::find_by_id(form.teacher_id)
        .filter(staff::Column::ArchivedAt.is_null())
        .filter(home)
        .one(&at.txn)
        .await?
        .ok_or(ApiError::Invalid("O'qituvchini tanlang"))?;
    let old = staff::Entity::find_by_id(at.lesson.teacher_id)
        .one(&at.txn)
        .await?;
    if new.id == at.lesson.teacher_id {
        return Ok(());
    }
    let mut row: lesson::ActiveModel = at.lesson.clone().into();
    row.teacher_id = Set(new.id);
    row.update(&at.txn).await?;
    let old = old.map(|p| p.name).unwrap_or_default();
    let changes = diff([("Darsni o'tgan", &old, &new.name)]);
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
    let mine: Vec<(i64, i64)> = enroll::Entity::find()
        .select_only()
        .columns([enroll::Column::Id, enroll::Column::GroupId])
        .filter(enroll::Column::StudentId.eq(id))
        .filter(enroll::Column::GroupId.in_subquery(groups::visible(&me)))
        .into_tuple()
        .all(&txn)
        .await?;
    let group_of: BTreeMap<i64, i64> = mine.into_iter().collect();
    let rows = mark::Entity::find()
        .filter(mark::Column::EnrollId.is_in(group_of.keys().copied()))
        .filter(mark::Column::Day.gte(today() - Days::new(92)))
        .order_by_desc(mark::Column::Day)
        .order_by_desc(mark::Column::Id)
        .all(&txn)
        .await?;
    let list = rows.into_iter().map(|m| StudentMark {
        group_id: group_of[&m.enroll_id],
        mark: m.into(),
    });
    Ok(Json(list.collect()))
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
/// Oxirgi kelganidan keyingi qoldirgan darslari.
#[derive(sea_orm::FromQueryResult)]
struct Streak {
    enroll_id: i64,
    student_id: i64,
    group_id: i64,
    seen: Option<NaiveDate>,
    streak: i64,
    excused: i64,
}
/// Har o'quvchining belgilari oxirgisidan boshlab, birinchi kelgan kunigacha o'qiladi.
async fn streaks<C: ConnectionTrait>(db: &C, me: &Me, limit: usize) -> Result<Vec<Streak>, DbErr> {
    // Yarim yildan eskisi qaralmaydi: tarix o'ssa ham so'rov og'irlashmaydi.
    let start = today() - Days::new(181);
    let own = || {
        let link = Expr::col((mark::Entity, mark::Column::EnrollId));
        mark::Entity::find()
            .select_only()
            .filter(link.equals((enroll::Entity, enroll::Column::Id)))
    };
    let seen = own()
        .column(mark::Column::Day)
        .filter(mark::Column::Came.is_in([Came::Keldi, Came::Kechikdi]))
        .filter(mark::Column::Day.gt(start))
        .order_by_desc(mark::Column::Day)
        .limit(1)
        .into_query();
    // Chegara "e" ni alohida hisoblatadi: aks holda PostgreSQL "seen" ni har belgi uchun qayta qidiradi.
    let last = enroll::Entity::find()
        .select_only()
        .column_as(enroll::Column::Id, "enroll_id")
        .columns([enroll::Column::StudentId, enroll::Column::GroupId])
        .expr_as(Expr::SubQuery(None, Box::new(seen.into())), "seen")
        .filter(enroll::Column::ToDay.is_null())
        .filter(enroll::Column::Id.not_in_subquery(relief::frozen(today())))
        .filter(enroll::Column::GroupId.in_subquery(groups::visible(me)))
        .limit(1_000_000)
        .into_query();
    let missed = |only: Condition| {
        let m = |c: mark::Column| Expr::col((mark::Entity, c));
        let after = Func::coalesce([Expr::col(("e", "seen")), Expr::val(start)]);
        let count = mark::Entity::find()
            .select_only()
            .expr(mark::Column::Id.count())
            .filter(m(mark::Column::EnrollId).equals(("e", "enroll_id")))
            .filter(m(mark::Column::Day).gt(after))
            .filter(mark::Column::Came.eq(Came::Kelmadi))
            .filter(only)
            .into_query();
        Expr::SubQuery(None, Box::new(count.into()))
    };
    let excused = Condition::all().add(mark::Column::Reason.ne(""));
    let query = Sql::select()
        .columns(["enroll_id", "student_id", "group_id", "seen"].map(|c| ("e", c)))
        .expr_as(missed(Condition::all()), "streak")
        .expr_as(missed(excused), "excused")
        .from_subquery(last, "e")
        .and_where(missed(Condition::all()).gte(limit as i64))
        .to_owned();
    Streak::find_by_statement(db.get_database_backend().build(&query))
        .all(db)
        .await
}
#[utoipa::path(get, path = "/api/risks", responses((status = 200, description = "Bajarildi", body = Risks), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn risks(State(s): State<AppState>, me: Me) -> Result<Json<Risks>, ApiError> {
    me.need(Area::Davomat, 1)?;
    let txn = s.db.begin().await?;
    let limit = limit(&txn).await?;
    let found = streaks(&txn, &me, limit).await?;
    let ids = found.iter().map(|e| e.student_id);
    let kids = names(&txn, ids).await?;
    let notes = student_note::Entity::find()
        .filter(student_note::Column::EnrollId.is_in(found.iter().map(|e| e.enroll_id)))
        .order_by_asc(student_note::Column::Id)
        .all(&txn)
        .await?;
    let phones = me.can(Area::Telefon, 1);
    let rows = found.into_iter().filter_map(|e| {
        let kid = kids.get(&e.student_id)?.clone();
        let contact = notes
            .iter()
            .rev()
            .find(|n| n.enroll_id == Some(e.enroll_id))
            .filter(|n| e.seen.is_none_or(|d| tashkent(n.at).0 > d))
            .map(|n| Contact {
                at: n.at,
                who: n.who.clone(),
                text: n.text.clone(),
            });
        Some(Risk {
            enroll_id: e.enroll_id,
            student_id: e.student_id,
            group_id: e.group_id,
            name: kid.name,
            parent_name: kid.parent_name,
            phone: kid.phone.filter(|_| phones),
            parent_phone: kid.parent_phone.filter(|_| phones),
            streak: e.streak as usize,
            excused: e.excused as usize,
            seen: e.seen,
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
