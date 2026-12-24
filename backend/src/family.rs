//! Ota-ona va o'quvchi kabineti. Kim kimning farzandi ekani telefon raqamidan bilinadi:
//! o'quvchi kartasida raqam o'zgarsa, eski raqam egasi shu zahoti ko'rmay qoladi.
use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, State},
    response::IntoResponse,
};
use chrono::{Datelike, Days, Months, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, QueryOrder, QuerySelect, TransactionTrait, entity::prelude::*,
};

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind},
    auth::{self, Area, Me, Signed},
    entity::{account, enroll, lesson, mark, photo, staff, student, study_group},
    groups,
    journal::StudentMark,
    money::{self, Due},
    students,
};

#[derive(Clone, Serialize, ToSchema)]
pub struct Kid {
    pub id: i64,
    pub name: String,
    /// Kirgan odam ota-onasi. Yo'q bo'lsa, o'quvchining o'zi
    pub parent: bool,
    #[serde(skip)]
    pub parent_name: String,
    /// Ota-ona raqami yozilmagan: raqam onasiniki ham bo'lishi mumkin
    #[serde(skip)]
    pub alone: bool,
}
/// Shu raqamli odamning farzandlari yoki o'zi. Arxivdagilar ko'rinmaydi.
pub async fn kids<C: ConnectionTrait>(db: &C, phone: &str) -> Result<Vec<Kid>, DbErr> {
    let own = Condition::any()
        .add(student::Column::Phone.eq(phone))
        .add(student::Column::ParentPhone.eq(phone));
    let rows = student::Entity::find()
        .filter(own)
        .filter(student::Column::ArchivedAt.is_null())
        .order_by_asc(student::Column::Name)
        .order_by_asc(student::Column::Id)
        .all(db)
        .await?;
    let kid = |s: student::Model| Kid {
        parent: s.parent_phone.as_deref() == Some(phone),
        alone: s.parent_phone.is_none(),
        id: s.id,
        name: s.name,
        parent_name: s.parent_name,
    };
    let mut kids: Vec<Kid> = rows.into_iter().map(kid).collect();
    // Ota-ona bo'lgan joyi oldinda: ismi ham shundan olinadi.
    kids.sort_by_key(|k| !k.parent);
    Ok(kids)
}

/// Raqam egasi kim: "Ota-ona (Nodira)" yoki "O'quvchi (Nodira)".
pub async fn names<C: ConnectionTrait>(
    db: &C,
    phones: impl Iterator<Item = &str> + Clone,
) -> Result<BTreeMap<String, String>, DbErr> {
    let known = Condition::any()
        .add(student::Column::Phone.is_in(phones.clone()))
        .add(student::Column::ParentPhone.is_in(phones));
    let rows = student::Entity::find()
        .filter(known)
        .filter(student::Column::ArchivedAt.is_null())
        .all(db)
        .await?;
    let mut out = BTreeMap::new();
    for s in &rows {
        if let Some(p) = &s.phone {
            out.insert(p.clone(), format!("O'quvchi ({})", s.name));
        }
    }
    for s in &rows {
        if let Some(p) = &s.parent_phone {
            out.insert(p.clone(), format!("Ota-ona ({})", s.name));
        }
    }
    Ok(out)
}

#[derive(Serialize, ToSchema)]
pub struct FamilyGroup {
    pub id: i64,
    pub name: String,
    pub color: String,
    pub teacher: String,
    /// Hozir o'qiyapti
    pub open: bool,
    pub trial: bool,
    /// 1 dushanba … 7 yakshanba
    pub days: Vec<u8>,
    pub start: String,
    pub end: String,
}
#[derive(Serialize, ToSchema)]
pub struct Coming {
    pub group_id: i64,
    pub day: NaiveDate,
    pub start: String,
    pub end: String,
    pub room: String,
}
#[derive(Serialize, ToSchema)]
pub struct Off {
    pub from: NaiveDate,
    pub to: NaiveDate,
    pub name: String,
}
#[derive(Serialize, ToSchema)]
pub struct Task {
    pub group_id: i64,
    pub day: NaiveDate,
    pub text: String,
    /// /api/family/photos/{id}
    pub photos: Vec<i64>,
}
#[derive(Serialize, ToSchema)]
pub struct Family {
    pub today: NaiveDate,
    /// Belgilar shu kundan beri: uch oy oldingi oyning boshi
    pub since: NaiveDate,
    pub parent: bool,
    pub groups: Vec<FamilyGroup>,
    /// Bugundan 35 kungacha darslar
    pub coming: Vec<Coming>,
    pub holidays: Vec<Off>,
    /// Yangisi oldinda. O'qituvchi izohi faqat ota-onaga beriladi
    pub marks: Vec<StudentMark>,
    /// To'lanmagani, faqat ota-onaga beriladi
    pub money: Vec<Due>,
    /// Oxirgi vazifalar, yangisi oldinda
    pub tasks: Vec<Task>,
}
const AHEAD: u64 = 35;
const TASKS: usize = 20;

pub(crate) fn inside(e: &enroll::Model, day: NaiveDate) -> bool {
    e.from_day <= day && e.to_day.is_none_or(|to| day <= to)
}
async fn enrolls_of<C: ConnectionTrait>(db: &C, id: i64) -> Result<Vec<enroll::Model>, DbErr> {
    enroll::Entity::find()
        .filter(enroll::Column::StudentId.eq(id))
        .order_by_desc(enroll::Column::Id)
        .all(db)
        .await
}

#[utoipa::path(get, path = "/api/family/{id}", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = Family), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn family(
    State(s): State<AppState>,
    who: Signed,
    Path(id): Path<i64>,
) -> Result<Json<Family>, ApiError> {
    let kid = who.kids.iter().find(|k| k.id == id);
    let kid = kid.ok_or(ApiError::NotFound)?;
    Ok(Json(view(&s.db.begin().await?, kid).await?))
}
/// Kabinet ham, botdagi tugmalar ham shundan oladi.
pub async fn view<C: ConnectionTrait>(txn: &C, kid: &Kid) -> Result<Family, DbErr> {
    let enrolls = enrolls_of(txn, kid.id).await?;
    let open: BTreeMap<i64, &enroll::Model> = enrolls
        .iter()
        .filter(|e| e.to_day.is_none())
        .map(|e| (e.group_id, e))
        .collect();
    let t = groups::load_since(txn, crate::timetable::today(), None).await?;
    let today = t.today;
    let first = today.with_day(1).expect("oyning birinchi kuni");
    let since = first - Months::new(3);

    let rooms = groups::room_names(txn).await?;
    let mut coming = vec![];
    for day in today.iter_days().take(AHEAD as usize) {
        for c in t.classes.iter().filter(|c| open.contains_key(&c.id)) {
            if !inside(open[&c.id], day) {
                continue;
            }
            if let Some(slot) = t.lesson(c, day) {
                coming.push(Coming {
                    group_id: c.id,
                    day,
                    room: rooms.get(&slot.room_id).cloned().unwrap_or_default(),
                    start: slot.start,
                    end: slot.end,
                });
            }
        }
    }
    coming.sort_by(|a, b| (a.day, &a.start).cmp(&(b.day, &b.start)));

    let rows = study_group::Entity::find()
        .filter(study_group::Column::Id.is_in(enrolls.iter().map(|e| e.group_id)))
        .order_by_asc(study_group::Column::Name)
        .all(txn)
        .await?;
    let teachers: BTreeMap<i64, String> = staff::Entity::find()
        .select_only()
        .columns([staff::Column::Id, staff::Column::Name])
        .filter(staff::Column::Id.is_in(rows.iter().map(|g| g.teacher_id)))
        .into_tuple::<(i64, String)>()
        .all(txn)
        .await?
        .into_iter()
        .collect();
    let list = rows.into_iter().map(|g| {
        // Hali boshlanmagan guruhning birinchi jadvali ko'rinadi.
        let plan = t
            .class(g.id)
            .and_then(|c| c.plan_on(today).or(c.plans.first()));
        let now = open.get(&g.id);
        FamilyGroup {
            open: now.is_some(),
            trial: now.is_some_and(|e| e.trial),
            days: plan.map_or(vec![], |p| p.days.bytes().map(|b| b - b'0').collect()),
            start: plan.map_or(String::new(), |p| p.start.clone()),
            end: plan.map_or(String::new(), |p| p.end.clone()),
            teacher: teachers.get(&g.teacher_id).cloned().unwrap_or_default(),
            id: g.id,
            name: g.name,
            color: g.color,
        }
    });
    let list = list.collect();

    let group_of: BTreeMap<i64, i64> = enrolls.iter().map(|e| (e.id, e.group_id)).collect();
    let marks = mark::Entity::find()
        .filter(mark::Column::EnrollId.is_in(group_of.keys().copied()))
        .filter(mark::Column::Day.gte(since))
        .order_by_desc(mark::Column::Day)
        .order_by_desc(mark::Column::Id)
        .all(txn)
        .await?;
    let marks = marks.into_iter().map(|mut m| {
        if !kid.parent {
            m.remark.clear();
        }
        StudentMark {
            group_id: group_of[&m.enroll_id],
            mark: m.into(),
        }
    });

    let lessons = lesson::Entity::find()
        .filter(lesson::Column::GroupId.is_in(group_of.values().copied()))
        .filter(lesson::Column::Day.gte(since))
        .order_by_desc(lesson::Column::Day)
        .order_by_asc(lesson::Column::Start)
        .all(txn)
        .await?;
    // Faqat o'zi o'qigan kunlardagisi.
    let was = |l: &lesson::Model| {
        let mut own = enrolls.iter().filter(|e| e.group_id == l.group_id);
        own.any(|e| inside(e, l.day))
    };
    let lessons: Vec<_> = lessons.into_iter().filter(was).collect();
    let shots: Vec<(i64, i64)> = photo::Entity::find()
        .select_only()
        .columns([photo::Column::Id, photo::Column::LessonId])
        .filter(photo::Column::LessonId.is_in(lessons.iter().map(|l| l.id)))
        .order_by_asc(photo::Column::Id)
        .into_tuple()
        .all(txn)
        .await?;
    let tasks = lessons.into_iter().map(|l| Task {
        photos: shots.iter().filter(|p| p.1 == l.id).map(|p| p.0).collect(),
        group_id: l.group_id,
        day: l.day,
        text: l.homework,
    });
    let money = if kid.parent {
        money::dues(txn, Some(kid.id)).await?
    } else {
        vec![]
    };
    let last = today + Days::new(AHEAD);
    Ok(Family {
        today,
        since,
        parent: kid.parent,
        groups: list,
        coming,
        holidays: t
            .holidays
            .iter()
            .filter(|h| h.from_day <= last && h.to_day >= since)
            .map(|h| Off {
                from: h.from_day,
                to: h.to_day,
                name: h.name.clone(),
            })
            .collect(),
        marks: marks.collect(),
        money,
        tasks: tasks
            .filter(|t| !t.text.is_empty() || !t.photos.is_empty())
            .take(TASKS)
            .collect(),
    })
}

/// Vazifa rasmi: farzandi shu dars kuni guruhda bo'lgan bo'lsa.
#[utoipa::path(get, path = "/api/family/photos/{id}", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = Vec<u8>, content_type = "image/jpeg"), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn family_photo(
    State(s): State<AppState>,
    who: Signed,
    Path(id): Path<i64>,
) -> Result<impl IntoResponse, ApiError> {
    let l = crate::photo::lesson_of(&s.db, id).await?;
    let own = enroll::Entity::find()
        .filter(enroll::Column::GroupId.eq(l.group_id))
        .filter(enroll::Column::StudentId.is_in(who.kids.iter().map(|k| k.id)))
        .all(&s.db)
        .await?;
    if !own.iter().any(|e| inside(e, l.day)) {
        return Err(ApiError::NotFound);
    }
    crate::photo::send(&s, id).await
}

// --- kirish ochish (xodim) ---
#[derive(Deserialize, ToSchema)]
pub struct CabinetForm {
    /// Ota-onasiga. Yo'q bo'lsa, o'quvchining o'ziga
    pub parent: bool,
}
#[derive(Serialize, ToSchema)]
pub struct Cabinet {
    pub phone: String,
    /// Vaqtinchalik, faqat shu javobda ko'rinadi. Birinchi kirishda almashtiriladi
    pub password: String,
}
/// O'qilganda adashtiradigan harflarsiz (i, l, o, 0, 1).
fn easy_password() -> String {
    const ABC: &[u8] = b"abcdefghjkmnpqrstuvwxyz23456789";
    let mut raw = [0u8; 10];
    getrandom::fill(&mut raw).expect("tasodifiy son manbai");
    let pick = |b: &u8| char::from(ABC[usize::from(*b) % ABC.len()]);
    raw.iter().map(pick).collect()
}
/// Yangi parol beradi. Oldin ochilgan bo'lsa, eskisi ishlamay qoladi va hamma qurilmadan chiqadi.
#[utoipa::path(post, path = "/api/students/{id}/cabinet", params(("id" = i64, Path)), request_body = CabinetForm, responses((status = 200, description = "Bajarildi", body = Cabinet), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn open_cabinet(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<CabinetForm>,
) -> Result<Json<Cabinet>, ApiError> {
    me.need(Area::Oquvchilar, 2)?;
    me.need(Area::Telefon, 1)?;
    // Parolni bilgan odam kabinetga kira oladi: o'qituvchi boshqa guruhdagi farzandni ko'rib qolmasin.
    if me.is_teacher() {
        return Err(ApiError::Forbidden);
    }
    let password = easy_password();
    let hashed = auth::hash(password.clone()).await;
    let txn = s.db.begin().await?;
    let kid = students::live(&txn, &me, id).await?;
    let phone = if form.parent {
        kid.parent_phone
    } else {
        kid.phone
    };
    let phone = phone.ok_or(ApiError::Invalid("Avval telefon raqamini kiriting"))?;
    let known = account::Entity::find()
        .filter(account::Column::Phone.eq(&phone))
        .one(&txn)
        .await?;
    if let Some(a) = known {
        let worker = staff::Entity::find().filter(staff::Column::AccountId.eq(a.id));
        if worker.count(&txn).await? > 0 {
            return Err(ApiError::Conflict(
                "Bu raqam xodimniki: farzandini o'z paroli bilan kirib ko'radi",
            ));
        }
        auth::set_password(&txn, a.id, hashed, true).await?;
        auth::end_sessions(&txn, a.id, None).await?;
    } else {
        account::Entity::insert(account::ActiveModel {
            phone: Set(phone.clone()),
            password_hash: Set(Some(hashed)),
            must_change: Set(true),
            created_at: Set(Utc::now()),
            ..Default::default()
        })
        .exec(&txn)
        .await?;
    }
    let who = if form.parent { "ota-onasiga" } else { "o'ziga" };
    let what = format!("Kabinet paroli berildi: {}, {who}", kid.name);
    audit::write(&txn, Some(&me), Kind::Edit, what, vec![]).await?;
    txn.commit().await?;
    Ok(Json(Cabinet { phone, password }))
}
