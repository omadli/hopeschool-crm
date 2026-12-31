//! Lidlar: arizadan o'quvchigacha. Kartadagi hamma o'zgarishni tarixga (`lead_event`) server o'zi yozadi.
use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Days, Duration, NaiveDate, Timelike, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, DatabaseTransaction, PaginatorTrait, QueryOrder, QuerySelect,
    QueryTrait, entity::prelude::*,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, Archive, ErrorBody,
    audit::{self, Kind, PAGE, diff, has},
    auth::{Area, Me, parse_can, parse_phone},
    clean,
    entity::{
        branch, course, enroll, form_sent, lead, lead_event, list_item, mark, role, staff, student,
        todo,
    },
    form, groups,
    students::{self, StudentForm},
    timetable::{midnight, tashkent},
    todo::{Repeat, TodoForm, TodoPerson},
};

/// Doskada bitta bosqichda ko'pi bilan shuncha karta turadi, qolgani jadvalda.
const LANE: u64 = 40;

#[derive(
    Clone, Copy, PartialEq, Debug, EnumIter, DeriveActiveEnum, Serialize, Deserialize, ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::None)",
    rename_all = "lowercase"
)]
#[serde(rename_all = "lowercase")]
pub enum What {
    Ariza,
    Bosqich,
    Izoh,
    Qongiroq,
    Tahrir,
}

/// Filial xodimi o'z filialinikini va filiali aytilmaganini ko'radi.
fn scope(me: &Me) -> Condition {
    match me.branch_id {
        Some(b) => Condition::any()
            .add(lead::Column::BranchId.eq(b))
            .add(lead::Column::BranchId.is_null()),
        None => Condition::all(),
    }
}
pub(crate) async fn find<C: ConnectionTrait>(
    db: &C,
    me: &Me,
    id: i64,
) -> Result<lead::Model, ApiError> {
    let one = lead::Entity::find_by_id(id).filter(scope(me)).one(db);
    one.await?.ok_or(ApiError::NotFound)
}
async fn live(txn: &DatabaseTransaction, me: &Me, id: i64) -> Result<lead::Model, ApiError> {
    let l = find(txn, me, id).await?;
    if l.archived_at.is_some() {
        return Err(ApiError::Conflict("Lid arxivda, avval uni qaytaring"));
    }
    Ok(l)
}
pub(crate) async fn items<C: ConnectionTrait>(
    db: &C,
    list: &str,
) -> Result<Vec<list_item::Model>, DbErr> {
    list_item::Entity::find()
        .filter(list_item::Column::List.eq(list))
        .order_by_asc(list_item::Column::Position)
        .order_by_asc(list_item::Column::Id)
        .all(db)
        .await
}
async fn stage_by_key<C: ConnectionTrait>(db: &C, key: &str) -> Result<i64, DbErr> {
    let all = items(db, "stages").await?;
    let one = all.iter().find(|s| s.key.as_deref() == Some(key));
    one.map(|s| s.id)
        .ok_or_else(|| DbErr::RecordNotFound(format!("bosqich: {key}")))
}
/// Ro'yxatdagi ishlatilayotgan element. `old`: hozirgisi arxivlangan bo'lsa ham qoladi.
async fn picked<C: ConnectionTrait>(
    db: &C,
    list: &str,
    id: i64,
    old: Option<i64>,
    why: &'static str,
) -> Result<list_item::Model, ApiError> {
    let all = items(db, list).await?;
    all.into_iter()
        .find(|x| x.id == id && (x.archived_at.is_none() || old == Some(id)))
        .ok_or(ApiError::Invalid(why))
}

fn tags_of(text: &str) -> Vec<i64> {
    text.split(',').filter_map(|x| x.parse().ok()).collect()
}
/// ",3,7,": bitta tegni LIKE bilan aniq topish uchun chetida ham vergul turadi.
fn tags_text(tags: &[i64]) -> String {
    tags.iter().fold(String::new(), |mut all, t| {
        if all.is_empty() {
            all.push(',');
        }
        all + &format!("{t},")
    })
}

struct Entry {
    kind: What,
    text: String,
    stages: Option<(i64, i64)>,
    result: Option<i64>,
    at: DateTime<Utc>,
}
impl Entry {
    fn new(kind: What, text: String) -> Self {
        Self {
            kind,
            text,
            stages: None,
            result: None,
            at: Utc::now(),
        }
    }
}
async fn log(txn: &DatabaseTransaction, me: &Me, lead_id: i64, e: Entry) -> Result<(), DbErr> {
    log_as(txn, (me.staff_id, &me.name), lead_id, e).await
}
async fn log_as(
    txn: &DatabaseTransaction,
    (staff_id, who): (i64, &str),
    lead_id: i64,
    e: Entry,
) -> Result<(), DbErr> {
    lead_event::Entity::insert(lead_event::ActiveModel {
        lead_id: Set(lead_id),
        kind: Set(e.kind),
        text: Set(e.text),
        from_stage: Set(e.stages.map(|s| s.0)),
        to_stage: Set(e.stages.map(|s| s.1)),
        result_id: Set(e.result),
        staff_id: Set(staff_id),
        who: Set(who.into()),
        at: Set(e.at),
        ..Default::default()
    })
    .exec(txn)
    .await?;
    Ok(())
}
/// Yopilgan yoki arxivlangan lid bo'yicha endi eslatilmaydi.
async fn hush(txn: &DatabaseTransaction, lead_id: i64) -> Result<(), DbErr> {
    todo::Entity::update_many()
        .col_expr(todo::Column::ArchivedAt, Expr::value(Utc::now()))
        .col_expr(
            todo::Column::NextAt,
            Expr::value(Option::<DateTime<Utc>>::None),
        )
        .filter(todo::Column::LeadId.eq(lead_id))
        .filter(todo::Column::DoneAt.is_null())
        .filter(todo::Column::ArchivedAt.is_null())
        .exec(txn)
        .await?;
    Ok(())
}
/// Bosqichni almashtiradi va tarixga yozadi.
async fn shift(
    txn: &DatabaseTransaction,
    me: &Me,
    l: lead::Model,
    to: i64,
    reject: Option<i64>,
    text: String,
) -> Result<(), DbErr> {
    let (id, from) = (l.id, l.stage_id);
    let stage = list_item::Entity::find_by_id(to).one(txn).await?;
    if stage.is_some_and(|s| closed(&s)) {
        hush(txn, id).await?;
    }
    let mut row: lead::ActiveModel = l.into();
    row.stage_id = Set(to);
    row.reject_id = Set(reject);
    row.stage_at = Set(Utc::now());
    lead::Entity::update(row).exec(txn).await?;
    let mut e = Entry::new(What::Bosqich, text);
    e.stages = Some((from, to));
    log(txn, me, id, e).await
}
/// O'quvchi sinovdan qabul qilindi: qaysi sahifadan bo'lmasin, lidi ham o'quvchi bo'ladi.
pub(crate) async fn accepted(
    txn: &DatabaseTransaction,
    me: &Me,
    student: i64,
    text: &str,
) -> Result<(), DbErr> {
    let own = lead::Entity::find()
        .filter(lead::Column::StudentId.eq(student))
        .filter(lead::Column::ArchivedAt.is_null())
        .filter(lead::Column::StageId.eq(stage_by_key(txn, "trial").await?));
    let done = stage_by_key(txn, "student").await?;
    for l in own.all(txn).await? {
        shift(txn, me, l, done, None, text.into()).await?;
    }
    Ok(())
}

/// Sinov darslari qayerdan o'zgarmasin (o'quvchi sahifasi, arxiv), lid bosqichi ortidan yuradi.
/// Sinovi tugab o'qimay qolgani sinovdan oldingi bosqichiga qaytadi: sababini xodim o'zi yozadi.
pub(crate) async fn follow(txn: &DatabaseTransaction, me: &Me) -> Result<(), DbErr> {
    let stages = items(txn, "stages").await?;
    let trial = stage_by_key(txn, "trial").await?;
    let own = lead::Entity::find()
        .filter(lead::Column::StudentId.is_not_null())
        .filter(lead::Column::ArchivedAt.is_null())
        .filter(lead::Column::StageId.is_in(stages.iter().filter(|s| !closed(s)).map(|s| s.id)))
        .all(txn)
        .await?;
    let study = enroll::Entity::find()
        .filter(enroll::Column::StudentId.is_in(own.iter().filter_map(|l| l.student_id)))
        .filter(enroll::Column::ToDay.is_null())
        .all(txn)
        .await?;
    for l in own {
        let mut mine = study.iter().filter(|e| Some(e.student_id) == l.student_id);
        let tries = mine.clone().any(|e| e.trial);
        let (to, text) = if tries {
            if l.stage_id == trial {
                continue;
            }
            (trial, "Sinov darsiga yozildi")
        } else if mine.any(|e| !e.trial) {
            (
                stage_by_key(txn, "student").await?,
                "Boshqa guruhda o'qiyapti",
            )
        } else if l.stage_id != trial {
            continue;
        } else {
            let last = lead_event::Entity::find()
                .filter(lead_event::Column::LeadId.eq(l.id))
                .filter(lead_event::Column::ToStage.eq(trial))
                .order_by_desc(lead_event::Column::Id)
                .one(txn)
                .await?;
            let back = last.and_then(|e| e.from_stage);
            let back = stages
                .iter()
                .find(|s| Some(s.id) == back && s.archived_at.is_none() && !closed(s));
            let back = match back {
                Some(s) => s.id,
                None => stage_by_key(txn, "new").await?,
            };
            (back, "Sinov darsi to'xtatildi")
        };
        shift(txn, me, l, to, None, text.into()).await?;
    }
    Ok(())
}

// --- ro'yxat ---
#[derive(Clone, Copy, PartialEq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum LeadState {
    /// Bosqichda belgilangan kundan ko'p turgan
    Turib,
    /// Keyingi qadami belgilanmagan
    Vazifasiz,
}
#[derive(Deserialize, IntoParams)]
pub struct LeadFilter {
    /// Ism, raqam ko'rinadigan xodimga telefon ham
    pub q: Option<String>,
    pub stage: Option<i64>,
    pub source: Option<i64>,
    pub course: Option<i64>,
    /// Mas'ul. 0: belgilanmagan
    pub staff: Option<i64>,
    pub tag: Option<i64>,
    /// Shu formani to'ldirganlar
    pub form: Option<i64>,
    #[param(inline)]
    pub state: Option<LeadState>,
    pub archived: Option<bool>,
    /// Kelgan kuni, ikkalasi ham kiradi
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    /// Har bosqichdan bir bo'lagi, sahifalarsiz
    pub board: Option<bool>,
    pub page: Option<u64>,
}
#[derive(Clone, Serialize, ToSchema)]
pub struct LeadTodo {
    pub id: i64,
    pub text: String,
    pub day: NaiveDate,
    pub time: String,
    /// Vaqti kelgan
    pub due: bool,
    pub who: String,
    /// O'zimniki: faqat egasi yopadi
    pub mine: bool,
}
#[derive(Serialize, ToSchema)]
pub struct LeadRow {
    pub id: i64,
    pub name: String,
    /// Telefon ruxsati bo'lmasa bo'sh
    pub phone: Option<String>,
    pub parent_name: String,
    pub parent_phone: Option<String>,
    pub course_id: Option<i64>,
    pub branch_id: Option<i64>,
    pub source_id: i64,
    pub stage_id: i64,
    pub reject_id: Option<i64>,
    pub staff_id: Option<i64>,
    /// Mas'ulning ismi
    pub staff: String,
    pub tags: Vec<i64>,
    pub note: String,
    pub student_id: Option<i64>,
    /// Shu bosqichga tushgan vaqti
    pub stage_at: DateTime<Utc>,
    pub created_at: DateTime<Utc>,
    pub archived: bool,
    /// Bajarilmaganlari, yaqini oldinda
    pub todos: Vec<LeadTodo>,
}
#[derive(Serialize, ToSchema)]
pub struct StageCount {
    pub stage_id: i64,
    pub n: u64,
}
#[derive(Serialize, ToSchema)]
pub struct LeadPage {
    pub rows: Vec<LeadRow>,
    pub total: u64,
    pub pages: u64,
    /// Bosqich filtrisiz
    pub counts: Vec<StageCount>,
    /// Mas'ul bo'la oladiganlar
    pub people: Vec<TodoPerson>,
}
async fn rows_of<C: ConnectionTrait>(
    db: &C,
    me: &Me,
    list: Vec<lead::Model>,
) -> Result<Vec<LeadRow>, DbErr> {
    let now = Utc::now();
    let tasks = todo::Entity::find()
        .filter(todo::Column::LeadId.is_in(list.iter().map(|l| l.id)))
        .filter(todo::Column::DoneAt.is_null())
        .filter(todo::Column::ArchivedAt.is_null())
        .all(db)
        .await?;
    let ids = list.iter().filter_map(|l| l.staff_id);
    let names: BTreeMap<i64, String> = staff::Entity::find()
        .filter(staff::Column::Id.is_in(ids.chain(tasks.iter().map(|t| t.staff_id))))
        .all(db)
        .await?
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect();
    let name = |id: i64| names.get(&id).cloned().unwrap_or_default();
    let mut todos: BTreeMap<i64, Vec<LeadTodo>> = BTreeMap::new();
    for t in tasks {
        let Some(id) = t.lead_id else { continue };
        let at = t.due_at.or(t.next_at).unwrap_or(t.start_at);
        let (day, time) = tashkent(at);
        todos.entry(id).or_default().push(LeadTodo {
            id: t.id,
            due: at <= now,
            who: name(t.staff_id),
            mine: t.staff_id == me.staff_id,
            text: t.text,
            day,
            time,
        });
    }
    let phones = me.can(Area::Telefon, 1);
    let row = |l: lead::Model| {
        let mut own = todos.remove(&l.id).unwrap_or_default();
        own.sort_by_cached_key(|t| (t.day, t.time.clone()));
        LeadRow {
            staff: l.staff_id.map(name).unwrap_or_default(),
            tags: tags_of(&l.tags),
            todos: own,
            id: l.id,
            name: l.name,
            phone: phones.then_some(l.phone),
            parent_name: l.parent_name,
            parent_phone: l.parent_phone.filter(|_| phones),
            course_id: l.course_id,
            branch_id: l.branch_id,
            source_id: l.source_id,
            stage_id: l.stage_id,
            reject_id: l.reject_id,
            staff_id: l.staff_id,
            note: l.note,
            student_id: l.student_id,
            stage_at: l.stage_at,
            created_at: l.created_at,
            archived: l.archived_at.is_some(),
        }
    };
    Ok(list.into_iter().map(row).collect())
}
/// Lidlarni o'zgartira oladigan xodimlar. Filial xodimiga o'z filialidagilar va umumiylar.
pub(crate) async fn people<C: ConnectionTrait>(
    db: &C,
    me: &Me,
) -> Result<Vec<staff::Model>, DbErr> {
    let roles = role::Entity::find().all(db).await?;
    let able = |r: &&role::Model| {
        let owner = r.key.as_deref() == Some("owner");
        owner
            || parse_can(&r.can)
                .get(&Area::Lidlar)
                .is_some_and(|v| *v >= 2)
    };
    let mut list = staff::Entity::find()
        .filter(staff::Column::ArchivedAt.is_null())
        .filter(staff::Column::RoleId.is_in(roles.iter().filter(able).map(|r| r.id)));
    if let Some(b) = me.branch_id {
        let near = Condition::any()
            .add(staff::Column::BranchId.eq(b))
            .add(staff::Column::BranchId.is_null());
        list = list.filter(near);
    }
    list.order_by_asc(staff::Column::Name).all(db).await
}
/// O'quvchi bo'lgani va rad etilgani: endi ish kutilmaydi.
fn closed(s: &list_item::Model) -> bool {
    matches!(s.key.as_deref(), Some("student" | "rejected"))
}
/// Bosqichda belgilangan kundan ko'p turgan.
fn late(s: &list_item::Model, at: DateTime<Utc>) -> bool {
    let days = s.value.filter(|v| *v > 0 && !closed(s));
    days.is_some_and(|d| at < Utc::now() - Duration::days(d.into()))
}
fn narrow(me: &Me, f: &LeadFilter, stages: &[list_item::Model]) -> Condition {
    let mut only = Condition::all()
        .add(scope(me))
        .add(if f.archived == Some(true) {
            lead::Column::ArchivedAt.is_not_null()
        } else {
            lead::Column::ArchivedAt.is_null()
        });
    if let Some(text) = f.q.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        let mut any = Condition::any()
            .add(has(lead::Column::Name, text))
            .add(has(lead::Column::ParentName, text));
        let digits: String = text.chars().filter(char::is_ascii_digit).collect();
        if me.can(Area::Telefon, 1) && digits.len() >= 3 {
            let short = digits.strip_prefix("998").filter(|d| d.len() >= 9);
            let digits = short.unwrap_or(&digits);
            any = any
                .add(lead::Column::Phone.contains(digits))
                .add(lead::Column::ParentPhone.contains(digits));
        }
        only = only.add(any);
    }
    if let Some(x) = f.source {
        only = only.add(lead::Column::SourceId.eq(x));
    }
    if let Some(x) = f.course {
        only = only.add(lead::Column::CourseId.eq(x));
    }
    match f.staff {
        Some(0) => only = only.add(lead::Column::StaffId.is_null()),
        Some(x) => only = only.add(lead::Column::StaffId.eq(x)),
        None => {}
    }
    if let Some(x) = f.tag {
        only = only.add(lead::Column::Tags.contains(format!(",{x},")));
    }
    if let Some(x) = f.form {
        let sent = form_sent::Entity::find()
            .select_only()
            .column(form_sent::Column::LeadId)
            .filter(form_sent::Column::FormId.eq(x));
        only = only.add(lead::Column::Id.in_subquery(sent.into_query()));
    }
    if let Some(d) = f.from {
        only = only.add(lead::Column::CreatedAt.gte(midnight(d)));
    }
    if let Some(d) = f.to {
        only = only.add(lead::Column::CreatedAt.lt(midnight(d + Days::new(1))));
    }
    let open = || stages.iter().filter(|s| !closed(s));
    match f.state {
        Some(LeadState::Turib) => {
            // Hech bir bosqichda muddat bo'lmasa, turib qolgani ham yo'q.
            let mut late = Condition::any().add(lead::Column::Id.lt(0));
            for x in open() {
                if let Some(days) = x.value.filter(|v| *v > 0) {
                    let since = Utc::now() - Duration::days(days.into());
                    late = late.add(
                        Condition::all()
                            .add(lead::Column::StageId.eq(x.id))
                            .add(lead::Column::StageAt.lt(since)),
                    );
                }
            }
            only = only.add(late);
        }
        Some(LeadState::Vazifasiz) => {
            let busy = todo::Entity::find()
                .select_only()
                .column(todo::Column::LeadId)
                .filter(todo::Column::LeadId.is_not_null())
                .filter(todo::Column::DoneAt.is_null())
                .filter(todo::Column::ArchivedAt.is_null());
            only = only
                .add(lead::Column::StageId.is_in(open().map(|x| x.id)))
                .add(lead::Column::Id.not_in_subquery(busy.into_query()));
        }
        None => {}
    }
    only
}
#[utoipa::path(get, path = "/api/leads", params(LeadFilter), responses((status = 200, description = "Bajarildi", body = LeadPage), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn leads(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<LeadFilter>,
) -> Result<Json<LeadPage>, ApiError> {
    me.need(Area::Lidlar, 1)?;
    let stages = items(&s.db, "stages").await?;
    let only = narrow(&me, &f, &stages);
    let counts: Vec<(i64, i64)> = lead::Entity::find()
        .select_only()
        .column(lead::Column::StageId)
        .column_as(lead::Column::Id.count(), "n")
        .filter(only.clone())
        .group_by(lead::Column::StageId)
        .into_tuple()
        .all(&s.db)
        .await?;
    let sorted = || {
        lead::Entity::find()
            .filter(only.clone())
            .order_by_desc(lead::Column::StageAt)
            .order_by_desc(lead::Column::Id)
    };
    let (list, total, pages) = if f.board == Some(true) {
        let mut list = vec![];
        for (id, _) in &counts {
            let lane = sorted().filter(lead::Column::StageId.eq(*id)).limit(LANE);
            list.extend(lane.all(&s.db).await?);
        }
        (list, counts.iter().map(|c| c.1 as u64).sum(), 1)
    } else {
        let mut rows = sorted();
        if let Some(x) = f.stage {
            rows = rows.filter(lead::Column::StageId.eq(x));
        }
        let rows = rows.paginate(&s.db, PAGE);
        let total = rows.num_items().await?;
        let page = audit::nth(f.page);
        (rows.fetch_page(page).await?, total, total.div_ceil(PAGE))
    };
    let count = |(stage_id, n): (i64, i64)| StageCount {
        stage_id,
        n: n as u64,
    };
    let people = people(&s.db, &me).await?;
    Ok(Json(LeadPage {
        rows: rows_of(&s.db, &me, list).await?,
        total,
        pages,
        counts: counts.into_iter().map(count).collect(),
        people: people
            .into_iter()
            .map(|p| TodoPerson {
                id: p.id,
                name: p.name,
            })
            .collect(),
    }))
}

// --- tahlil ---
#[derive(Serialize, ToSchema)]
pub struct StageStat {
    pub stage_id: i64,
    /// Shu bosqichga yoki undan nariga yetganlari
    pub reached: u64,
    /// Bosqichda o'rtacha turgan soati. Hali hech kim o'tmagan bo'lsa bo'sh
    pub hours: Option<i64>,
}
#[derive(Serialize, ToSchema)]
pub struct RejectStat {
    pub reject_id: i64,
    pub n: u64,
}
#[derive(Default, Serialize, ToSchema)]
pub struct StaffStat {
    pub staff_id: i64,
    pub name: String,
    /// Mas'ul bo'lgan lidlari
    pub leads: u64,
    pub won: u64,
    pub late: u64,
    /// O'zi qilgan ishlari
    pub calls: u64,
    pub notes: u64,
    pub moves: u64,
}
/// Bitta manba yoki reklamadan kelganlar qayergacha yetgan.
#[derive(Default, Serialize, ToSchema)]
pub struct CameStat {
    /// Reklamada bo'sh
    pub source_id: Option<i64>,
    /// Manbada bo'sh
    pub ad: String,
    pub leads: u64,
    /// Sinov darsiga yetgan
    pub trial: u64,
    pub won: u64,
}
impl CameStat {
    fn add(&mut self, trial: bool, won: bool) {
        self.leads += 1;
        self.trial += u64::from(trial);
        self.won += u64::from(won);
    }
}
#[derive(Serialize, ToSchema)]
pub struct LeadStats {
    pub total: u64,
    pub rejected: u64,
    /// Rad etishdan tashqari, tartibi bilan
    pub stages: Vec<StageStat>,
    pub rejects: Vec<RejectStat>,
    /// Ko'p lid bergani oldinda
    pub sources: Vec<CameStat>,
    /// Forma havolasidagi reklama nomi bo'yicha
    pub ads: Vec<CameStat>,
    /// Lidlarni o'zgartira oladigan xodimga
    pub staff: Vec<StaffStat>,
}
/// Filtrga tushgan lidlarning yo'li: qayergacha yetgan, qayerda qancha turgan, kim nima qilgan.
#[utoipa::path(get, path = "/api/leads/stats", params(LeadFilter), responses((status = 200, description = "Bajarildi", body = LeadStats), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn lead_stats(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<LeadFilter>,
) -> Result<Json<LeadStats>, ApiError> {
    me.need(Area::Lidlar, 1)?;
    let stages = items(&s.db, "stages").await?;
    let only = narrow(&me, &f, &stages);
    // ponytail: hisob xotirada, lidlar o'n minglab bo'lsa SQL'ga o'tkaziladi.
    let list = lead::Entity::find().filter(only.clone());
    let list = list.all(&s.db).await?;
    let ids = lead::Entity::find().select_only().column(lead::Column::Id);
    let events = lead_event::Entity::find()
        .filter(lead_event::Column::LeadId.in_subquery(ids.filter(only.clone()).into_query()))
        .order_by_asc(lead_event::Column::Id)
        .all(&s.db)
        .await?;
    let key = |id: i64| stages.iter().find(|x| x.id == id);
    let is = |id: i64, k: &str| key(id).is_some_and(|x| x.key.as_deref() == Some(k));
    let used = |id: i64| list.iter().any(|l| l.stage_id == id);
    // Admin qo'shgan bosqich ro'yxat oxiriga tushadi, yo'lning boshi va oxiri esa o'zgarmaydi.
    let mut path: Vec<&list_item::Model> = stages
        .iter()
        .filter(|x| x.key.as_deref() != Some("rejected"))
        .filter(|x| x.archived_at.is_none() || used(x.id))
        .collect();
    path.sort_by_key(|x| match x.key.as_deref() {
        Some("new") => 0,
        Some("student") => 2,
        _ => 1,
    });
    let path: Vec<i64> = path.iter().map(|x| x.id).collect();
    let place = |id: i64| path.iter().position(|x| *x == id).unwrap_or(0);
    let mut far: BTreeMap<i64, usize> = list.iter().map(|l| (l.id, place(l.stage_id))).collect();
    let mut since: BTreeMap<i64, DateTime<Utc>> =
        list.iter().map(|l| (l.id, l.created_at)).collect();
    let mut stays: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
    let mut team: BTreeMap<i64, StaffStat> = BTreeMap::new();
    for e in &events {
        let did = team.entry(e.staff_id).or_default();
        match e.kind {
            What::Qongiroq => did.calls += 1,
            What::Izoh => did.notes += u64::from(e.archived_at.is_none()),
            What::Bosqich => did.moves += 1,
            What::Ariza | What::Tahrir => {}
        }
        if let (Some(from), Some(to)) = (e.from_stage, e.to_stage) {
            if let Some(best) = far.get_mut(&e.lead_id) {
                *best = Ord::max(*best, Ord::max(place(from), place(to)));
            }
            if let Some(at) = since.insert(e.lead_id, e.at) {
                stays
                    .entry(from)
                    .or_default()
                    .push((e.at - at).num_minutes());
            }
        }
    }
    let mut why: BTreeMap<i64, u64> = BTreeMap::new();
    for l in &list {
        if let Some(id) = l.reject_id {
            *why.entry(id).or_default() += 1;
        }
        let Some(id) = l.staff_id else { continue };
        let own = team.entry(id).or_default();
        own.leads += 1;
        own.won += u64::from(is(l.stage_id, "student"));
        own.late += u64::from(key(l.stage_id).is_some_and(|x| late(x, l.stage_at)));
    }
    let mut staff = vec![];
    if me.can(Area::Lidlar, 2) {
        let names = staff::Entity::find().filter(staff::Column::Id.is_in(team.keys().copied()));
        for p in names.order_by_asc(staff::Column::Name).all(&s.db).await? {
            let one = team.remove(&p.id).unwrap_or_default();
            if one.leads + one.calls + one.notes + one.moves > 0 {
                staff.push(StaffStat {
                    staff_id: p.id,
                    name: p.name,
                    ..one
                });
            }
        }
    }
    let trial = stages.iter().find(|x| x.key.as_deref() == Some("trial"));
    let trial = trial.map_or(usize::MAX, |x| place(x.id));
    let mut sources: BTreeMap<i64, CameStat> = BTreeMap::new();
    for l in &list {
        let one = sources.entry(l.source_id).or_default();
        one.source_id = Some(l.source_id);
        one.add(far[&l.id] >= trial, is(l.stage_id, "student"));
    }
    let ids = lead::Entity::find().select_only().column(lead::Column::Id);
    let named: Vec<(String, i64)> = form_sent::Entity::find()
        .select_only()
        .columns([form_sent::Column::Ad, form_sent::Column::LeadId])
        .filter(form_sent::Column::Ad.ne(""))
        .filter(form_sent::Column::LeadId.in_subquery(ids.filter(only).into_query()))
        .distinct()
        .into_tuple()
        .all(&s.db)
        .await?;
    let mut ads: BTreeMap<String, CameStat> = BTreeMap::new();
    for (ad, id) in named {
        let Some(l) = list.iter().find(|l| l.id == id) else {
            continue;
        };
        let one = ads.entry(ad.clone()).or_default();
        one.ad = ad;
        one.add(far[&id] >= trial, is(l.stage_id, "student"));
    }
    let most = |all: Vec<CameStat>| {
        let mut all = all;
        all.sort_by_key(|x| std::cmp::Reverse(x.leads));
        all
    };
    let mut rejects: Vec<_> = why
        .into_iter()
        .map(|(reject_id, n)| RejectStat { reject_id, n })
        .collect();
    rejects.sort_by_key(|x| std::cmp::Reverse(x.n));
    let stage = |(i, id): (usize, &i64)| StageStat {
        stage_id: *id,
        reached: far.values().filter(|x| **x >= i).count() as u64,
        hours: stays
            .get(id)
            .map(|x| x.iter().sum::<i64>() / x.len() as i64 / 60),
    };
    Ok(Json(LeadStats {
        total: list.len() as u64,
        rejected: list.iter().filter(|l| is(l.stage_id, "rejected")).count() as u64,
        stages: path.iter().enumerate().map(stage).collect(),
        rejects,
        sources: most(sources.into_values().collect()),
        ads: most(ads.into_values().collect()),
        staff,
    }))
}

// --- ko'p lidga birdan ---
#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ManyWhat {
    /// Faqat oddiy bosqich: sinov, qabul va rad har kimga alohida
    Bosqich,
    Masul,
    /// Bor teglariga qo'shiladi
    Teg,
}
#[derive(Deserialize, ToSchema)]
pub struct ManyForm {
    pub ids: Vec<i64>,
    pub what: ManyWhat,
    /// Bosqich, xodim yoki teg raqami
    pub to: i64,
}
#[derive(Default, Serialize, ToSchema)]
pub struct ManyDone {
    pub done: u64,
    /// O'tmaganlari: sinovda yoki o'quvchi bo'lgan, yoki xodim boshqa filialdan
    pub skipped: u64,
}
#[utoipa::path(post, path = "/api/leads/many", request_body = ManyForm, responses((status = 200, description = "Bajarildi", body = ManyDone), (status = 403, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn many_leads(
    State(s): State<AppState>,
    me: Me,
    Json(f): Json<ManyForm>,
) -> Result<Json<ManyDone>, ApiError> {
    me.need(Area::Lidlar, 2)?;
    if f.ids.is_empty() || f.ids.len() > 500 {
        return Err(ApiError::Invalid("Bir martada 1 tadan 500 tagacha lid"));
    }
    let txn = groups::lock(&s.db).await?;
    let list = lead::Entity::find()
        .filter(scope(&me))
        .filter(lead::Column::Id.is_in(f.ids))
        .filter(lead::Column::ArchivedAt.is_null())
        .all(&txn)
        .await?;
    let stages = items(&txn, "stages").await?;
    let busy = |l: &lead::Model| {
        let now = stages.iter().find(|x| x.id == l.stage_id);
        now.is_some_and(|x| matches!(x.key.as_deref(), Some("trial" | "student")))
    };
    let (field, value, home) = match f.what {
        ManyWhat::Bosqich => {
            let to = picked(&txn, "stages", f.to, None, "Bosqichni tanlang").await?;
            if to.key.is_some_and(|k| k != "new") {
                return Err(ApiError::Invalid(
                    "Bu bosqichga har kim alohida o'tkaziladi",
                ));
            }
            ("Bosqich", to.name, None)
        }
        ManyWhat::Masul => {
            let able = people(&txn, &me).await?;
            let one = able.into_iter().find(|p| p.id == f.to);
            let one = one.ok_or(ApiError::Invalid("Mas'ulni tanlang"))?;
            ("Mas'ul", one.name, one.branch_id)
        }
        ManyWhat::Teg => {
            let tag = picked(&txn, "tags", f.to, None, "Tegni tanlang").await?;
            ("Teg", tag.name, None)
        }
    };
    let mut out = ManyDone::default();
    let mut names = vec![];
    for l in list {
        let same = match f.what {
            ManyWhat::Bosqich => l.stage_id == f.to,
            ManyWhat::Masul => l.staff_id == Some(f.to),
            ManyWhat::Teg => tags_of(&l.tags).contains(&f.to),
        };
        if same {
            continue;
        }
        let far = home.is_some() && l.branch_id.is_some() && home != l.branch_id;
        if far || matches!(f.what, ManyWhat::Bosqich) && busy(&l) {
            out.skipped += 1;
            continue;
        }
        out.done += 1;
        names.push(l.name.clone());
        if matches!(f.what, ManyWhat::Bosqich) {
            shift(&txn, &me, l, f.to, None, String::new()).await?;
            continue;
        }
        let id = l.id;
        let mut tags = tags_of(&l.tags);
        let mut row: lead::ActiveModel = l.into();
        if matches!(f.what, ManyWhat::Masul) {
            row.staff_id = Set(Some(f.to));
        } else {
            tags.push(f.to);
            tags.sort_unstable();
            row.tags = Set(tags_text(&tags));
        }
        lead::Entity::update(row).exec(&txn).await?;
        let e = Entry::new(What::Tahrir, format!("{field}: {value}"));
        log(&txn, &me, id, e).await?;
    }
    if out.done > 0 {
        let what = format!("Lid: {} tasi birdan", out.done);
        // Tarix va guruhdagi xabar uzayib ketmasin, har lidning o'z tarixida baribir bor.
        let more = names.len().saturating_sub(10);
        names.truncate(10);
        let mut list = names.join(", ");
        if more > 0 {
            list += &format!(" va yana {more} ta");
        }
        let changes = vec![format!("{field}: {value}"), list];
        audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    }
    txn.commit().await?;
    Ok(Json(out))
}

// --- karta ---
#[derive(Serialize, ToSchema)]
pub struct LeadEvent {
    pub id: i64,
    pub kind: What,
    pub text: String,
    pub from_stage: Option<i64>,
    pub to_stage: Option<i64>,
    /// Qo'ng'iroq natijasi
    pub result_id: Option<i64>,
    pub who: String,
    pub at: DateTime<Utc>,
    pub pinned: bool,
    /// Tahrirdan oldingi matnlari
    pub was: Vec<String>,
    pub archived: bool,
    /// O'zi yozgan yoki rahbar: tahrirlay oladi
    pub mine: bool,
    /// Birlashtirilgan lidniki bo'lsa, o'shaning ismi
    pub other: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub struct Twin {
    pub id: i64,
    pub name: String,
    pub stage_id: i64,
}
#[derive(Serialize, ToSchema)]
pub struct LeadGroup {
    pub group_id: i64,
    pub trial: bool,
}
#[derive(Serialize, ToSchema)]
pub struct LeadCard {
    pub lead: LeadRow,
    /// Yangisi oldinda
    pub events: Vec<LeadEvent>,
    /// Shu raqamdan kelgan boshqa lidlar
    pub twins: Vec<Twin>,
    /// Hozir o'qiyotgan guruhlari
    pub groups: Vec<LeadGroup>,
    /// To'ldirgan formalari
    pub forms: Vec<form::Sent>,
}
async fn twins<C: ConnectionTrait>(
    db: &C,
    me: &Me,
    phone: &str,
    but: i64,
) -> Result<Vec<Twin>, DbErr> {
    let same = Condition::any()
        .add(lead::Column::Phone.eq(phone))
        .add(lead::Column::ParentPhone.eq(phone));
    let list = lead::Entity::find()
        .filter(scope(me))
        .filter(same)
        .filter(lead::Column::Id.ne(but))
        .filter(lead::Column::ArchivedAt.is_null())
        .order_by_desc(lead::Column::Id)
        .limit(10)
        .all(db)
        .await?;
    let twin = |l: lead::Model| Twin {
        id: l.id,
        name: l.name,
        stage_id: l.stage_id,
    };
    Ok(list.into_iter().map(twin).collect())
}
#[utoipa::path(get, path = "/api/leads/{id}", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = LeadCard), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn lead_one(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<Json<LeadCard>, ApiError> {
    me.need(Area::Lidlar, 1)?;
    let l = find(&s.db, &me, id).await?;
    let merged = lead::Entity::find().filter(lead::Column::MergedTo.eq(id));
    let merged: BTreeMap<i64, String> = merged
        .all(&s.db)
        .await?
        .into_iter()
        .map(|l| (l.id, l.name))
        .collect();
    let all: Vec<i64> = merged.keys().copied().chain([id]).collect();
    let forms = form::sent_by(&s.db, &me, all.clone()).await?;
    let events = lead_event::Entity::find()
        .filter(lead_event::Column::LeadId.is_in(all))
        .order_by_desc(lead_event::Column::Id)
        .all(&s.db)
        .await?;
    let event = |e: lead_event::Model| {
        let mine = me.is_owner() || e.staff_id == me.staff_id;
        // Arxivlangan izoh matnini faqat egasi va rahbar ko'radi.
        let hidden = e.archived_at.is_some() && !mine;
        let was = serde_json::from_str(&e.was).unwrap_or_default();
        LeadEvent {
            id: e.id,
            kind: e.kind,
            text: if hidden { String::new() } else { e.text },
            was: if hidden { vec![] } else { was },
            pinned: e.pinned,
            archived: e.archived_at.is_some(),
            mine: mine && matches!(e.kind, What::Izoh | What::Qongiroq),
            other: merged.get(&e.lead_id).cloned(),
            from_stage: e.from_stage,
            to_stage: e.to_stage,
            result_id: e.result_id,
            who: e.who,
            at: e.at,
        }
    };
    let study = match l.student_id {
        Some(x) => {
            enroll::Entity::find()
                .filter(enroll::Column::StudentId.eq(x))
                .filter(enroll::Column::ToDay.is_null())
                .filter(enroll::Column::GroupId.in_subquery(groups::visible(&me)))
                .all(&s.db)
                .await?
        }
        None => vec![],
    };
    let twins = twins(&s.db, &me, &l.phone, id).await?;
    let row = rows_of(&s.db, &me, vec![l]).await?.pop();
    Ok(Json(LeadCard {
        lead: row.ok_or(ApiError::NotFound)?,
        events: events.into_iter().map(event).collect(),
        forms,
        twins,
        groups: study
            .iter()
            .map(|e| LeadGroup {
                group_id: e.group_id,
                trial: e.trial,
            })
            .collect(),
    }))
}
#[derive(Deserialize, ToSchema)]
pub struct LeadPhone {
    pub phone: String,
}
/// Yangi lid yozilayotganda: shu raqam oldin ham yozganmi.
#[utoipa::path(post, path = "/api/leads/lookup", request_body = LeadPhone, responses((status = 200, description = "Bajarildi", body = [Twin]), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn lead_lookup(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<LeadPhone>,
) -> Result<Json<Vec<Twin>>, ApiError> {
    me.need(Area::Lidlar, 2)?;
    let phone = parse_phone(&form.phone)?;
    Ok(Json(twins(&s.db, &me, &phone, 0).await?))
}

// --- qo'shish va tahrirlash ---
#[derive(Deserialize, ToSchema)]
pub struct LeadForm {
    pub name: String,
    pub phone: String,
    pub parent_name: String,
    /// Bo'sh bo'lishi mumkin
    pub parent_phone: String,
    pub course_id: Option<i64>,
    pub branch_id: Option<i64>,
    pub source_id: i64,
    pub staff_id: Option<i64>,
    pub tags: Vec<i64>,
    pub note: String,
}
/// Tekshirilgan ma'lumot va tarixda ko'rinadigan nomlar.
struct Checked {
    row: lead::ActiveModel,
    phones: Option<(String, Option<String>)>,
    shown: [(&'static str, String); 8],
}
async fn check(
    txn: &DatabaseTransaction,
    me: &Me,
    f: LeadForm,
    old: Option<&lead::Model>,
) -> Result<Checked, ApiError> {
    let name = clean(&f.name, 80, "Ismini yozing")?;
    let parent_name = f.parent_name.trim().to_owned();
    let note = f.note.trim().to_owned();
    if parent_name.chars().count() > 80 || note.chars().count() > 1000 {
        return Err(ApiError::Invalid("Matn juda uzun"));
    }
    // Raqamni ko'rmaydigan xodim uni bilmasdan o'zgartirib yubormaydi.
    let phones = if old.is_some() && !me.can(Area::Telefon, 1) {
        None
    } else {
        let parent = match f.parent_phone.trim() {
            "" => None,
            p => Some(parse_phone(p)?),
        };
        Some((parse_phone(&f.phone)?, parent))
    };
    let mut course_name = String::new();
    if let Some(id) = f.course_id {
        let c = course::Entity::find_by_id(id).one(txn).await?;
        let c = c.filter(|c| c.archived_at.is_none() || old.and_then(|o| o.course_id) == Some(id));
        course_name = c.ok_or(ApiError::Invalid("Kursni tanlang"))?.name;
    }
    // Filial xodimining lidi boshqa filialga yozilmaydi.
    let mut branch_name = String::new();
    let branch_id = match (me.branch_id, old) {
        (Some(b), None) => Some(b),
        (Some(b), Some(o)) if f.branch_id != Some(b) && f.branch_id != o.branch_id => {
            return Err(ApiError::Invalid("Filialni tanlang"));
        }
        _ => f.branch_id,
    };
    if let Some(id) = branch_id {
        let b = branch::Entity::find_by_id(id).one(txn).await?;
        let b = b.filter(|b| b.archived_at.is_none() || old.and_then(|o| o.branch_id) == Some(id));
        branch_name = b.ok_or(ApiError::Invalid("Filialni tanlang"))?.name;
    }
    let was = old.map(|o| o.source_id);
    let source = picked(txn, "sources", f.source_id, was, "Manbani tanlang").await?;
    let mut staff_name = String::new();
    if let Some(id) = f.staff_id {
        // Oldin tayinlangan xodim keyin ketgan bo'lsa ham, boshqa maydonni tahrirlash to'xtamaydi.
        let kept = old.and_then(|o| o.staff_id) == Some(id);
        let mut able = people(txn, me).await?;
        able.retain(|p| p.branch_id.is_none() || branch_id.is_none() || p.branch_id == branch_id);
        let found = match able.into_iter().find(|p| p.id == id) {
            None if kept => staff::Entity::find_by_id(id).one(txn).await?,
            other => other,
        };
        staff_name = found.ok_or(ApiError::Invalid("Mas'ulni tanlang"))?.name;
    }
    let had = old.map(|o| tags_of(&o.tags)).unwrap_or_default();
    let all = items(txn, "tags").await?;
    let mut tags = f.tags;
    tags.sort_unstable();
    tags.dedup();
    let mut tag_names = vec![];
    for id in &tags {
        let t = all
            .iter()
            .find(|t| t.id == *id && (t.archived_at.is_none() || had.contains(id)));
        tag_names.push(t.ok_or(ApiError::Invalid("Tegni tanlang"))?.name.clone());
    }
    Ok(Checked {
        row: lead::ActiveModel {
            name: Set(name.clone()),
            parent_name: Set(parent_name.clone()),
            course_id: Set(f.course_id),
            branch_id: Set(branch_id),
            source_id: Set(source.id),
            staff_id: Set(f.staff_id),
            tags: Set(tags_text(&tags)),
            note: Set(note.clone()),
            ..Default::default()
        },
        phones,
        shown: [
            ("Ismi", name),
            ("Ota-onasi", parent_name),
            ("Kurs", course_name),
            ("Filial", branch_name),
            ("Manba", source.name),
            ("Mas'ul", staff_name),
            ("Teglar", tag_names.join(", ")),
            ("Izoh", note),
        ],
    })
}
#[utoipa::path(post, path = "/api/leads", request_body = LeadForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 403, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_lead(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<LeadForm>,
) -> Result<Json<i64>, ApiError> {
    me.need(Area::Lidlar, 2)?;
    let txn = groups::lock(&s.db).await?;
    let c = check(&txn, &me, form, None).await?;
    let (phone, parent) = c.phones.ok_or(ApiError::Forbidden)?;
    let mut row = c.row;
    let now = Utc::now();
    row.phone = Set(phone);
    row.parent_phone = Set(parent);
    row.stage_id = Set(stage_by_key(&txn, "new").await?);
    row.stage_at = Set(now);
    row.created_at = Set(now);
    let id = lead::Entity::insert(row).exec(&txn).await?.last_insert_id;
    let e = Entry::new(What::Ariza, "Qo'lda qo'shildi".into());
    log(&txn, &me, id, e).await?;
    let [(_, name), _, course, _, source, ..] = &c.shown;
    let facts = [course, source].into_iter().filter(|x| !x.1.is_empty());
    let facts = facts.map(|(k, v)| format!("{k}: {v}")).collect();
    audit::write(&txn, Some(&me), Kind::Add, format!("Lid: {name}"), facts).await?;
    txn.commit().await?;
    Ok(Json(id))
}
#[utoipa::path(put, path = "/api/leads/{id}", params(("id" = i64, Path)), request_body = LeadForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_lead(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<LeadForm>,
) -> Result<(), ApiError> {
    me.need(Area::Lidlar, 2)?;
    let txn = groups::lock(&s.db).await?;
    let old = live(&txn, &me, id).await?;
    let before = names(&txn, &old).await?;
    let c = check(&txn, &me, form, Some(&old)).await?;
    let mut changes = vec![];
    for ((field, new), old) in c.shown.iter().zip(&before) {
        changes.extend(diff([(*field, old.as_str(), new.as_str())]));
    }
    let mut row = c.row;
    if let Some((phone, parent)) = c.phones {
        // Raqamning o'zi tarixga yozilmaydi.
        if phone != old.phone {
            changes.push("Telefoni o'zgardi".into());
        }
        if parent != old.parent_phone {
            changes.push("Ota-ona telefoni o'zgardi".into());
        }
        row.phone = Set(phone);
        row.parent_phone = Set(parent);
    }
    if changes.is_empty() {
        return Ok(());
    }
    row.id = Set(id);
    lead::Entity::update(row).exec(&txn).await?;
    log(&txn, &me, id, Entry::new(What::Tahrir, changes.join("\n"))).await?;
    let what = format!("Lid: {}", c.shown[0].1);
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}
/// `Checked::shown` bilan bir xil tartibda.
async fn names(txn: &DatabaseTransaction, l: &lead::Model) -> Result<[String; 8], DbErr> {
    let course = match l.course_id {
        Some(id) => course::Entity::find_by_id(id).one(txn).await?,
        None => None,
    };
    let branch = match l.branch_id {
        Some(id) => branch::Entity::find_by_id(id).one(txn).await?,
        None => None,
    };
    let staff = match l.staff_id {
        Some(id) => staff::Entity::find_by_id(id).one(txn).await?,
        None => None,
    };
    let source = list_item::Entity::find_by_id(l.source_id).one(txn).await?;
    let all = items(txn, "tags").await?;
    let tags = tags_of(&l.tags);
    let tags = tags
        .iter()
        .filter_map(|id| all.iter().find(|t| t.id == *id));
    let tags: Vec<&str> = tags.map(|t| t.name.as_str()).collect();
    Ok([
        l.name.clone(),
        l.parent_name.clone(),
        course.map(|x| x.name).unwrap_or_default(),
        branch.map(|x| x.name).unwrap_or_default(),
        source.map(|x| x.name).unwrap_or_default(),
        staff.map(|x| x.name).unwrap_or_default(),
        tags.join(", "),
        l.note.clone(),
    ])
}
#[utoipa::path(post, path = "/api/leads/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn archive_lead(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.need(Area::Lidlar, 2)?;
    me.need(Area::Arxiv, 1)?;
    let txn = groups::lock(&s.db).await?;
    let old = find(&txn, &me, id).await?;
    if old.archived_at.is_some() == a.archived {
        return Ok(());
    }
    let what = format!("Lid: {}", old.name);
    let mut row: lead::ActiveModel = old.into();
    row.archived_at = Set(a.archived.then(Utc::now));
    // Birlashtirilgani arxivdan qaytsa, yana alohida lid.
    row.merged_to = Set(None);
    lead::Entity::update(row).exec(&txn).await?;
    if a.archived {
        hush(&txn, id).await?;
    }
    let text = if a.archived {
        "Arxivga solindi"
    } else {
        "Arxivdan qaytdi"
    };
    log(&txn, &me, id, Entry::new(What::Tahrir, text.into())).await?;
    audit::write(&txn, Some(&me), Kind::archived(a.archived), what, vec![]).await?;
    Ok(txn.commit().await?)
}

// --- izoh va qo'ng'iroq ---
#[derive(Deserialize, ToSchema)]
pub struct NextStep {
    pub day: NaiveDate,
    pub time: String,
}
#[derive(Deserialize, ToSchema)]
pub struct LeadNote {
    /// Qo'ng'iroqda ixtiyoriy
    pub text: String,
    /// Qo'ng'iroq natijasi. Bo'sh: oddiy izoh
    pub result_id: Option<i64>,
    /// Qayta qo'ng'iroq: yozgan xodimning o'ziga eslatma bo'ladi
    pub next: Option<NextStep>,
}
#[utoipa::path(post, path = "/api/leads/{id}/notes", params(("id" = i64, Path)), request_body = LeadNote, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn note_lead(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<LeadNote>,
) -> Result<(), ApiError> {
    me.need(Area::Lidlar, 2)?;
    let text = match f.text.trim() {
        "" if f.result_id.is_some() => String::new(),
        t => clean(t, 1000, "Izohni yozing")?,
    };
    let old = find(&s.db, &me, id).await?;
    let step = match f.next {
        Some(n) => {
            let form = TodoForm {
                text: format!("Qayta qo'ng'iroq: {}", old.name),
                day: n.day,
                time: n.time,
                repeat: Repeat::Bir,
                staff_id: None,
                lead_id: Some(id),
            };
            Some(crate::todo::check(&s, &me, form).await?.0)
        }
        None => None,
    };
    let txn = groups::lock(&s.db).await?;
    live(&txn, &me, id).await?;
    let mut e = Entry::new(What::Izoh, text);
    if let Some(r) = f.result_id {
        e.kind = What::Qongiroq;
        e.result = Some(
            picked(&txn, "calls", r, None, "Natijasini tanlang")
                .await?
                .id,
        );
    }
    log(&txn, &me, id, e).await?;
    if let Some(mut row) = step {
        row.author_id = Set(me.staff_id);
        row.lead_id = Set(Some(id));
        todo::Entity::insert(row).exec(&txn).await?;
    }
    Ok(txn.commit().await?)
}

/// Bo'sh maydon o'zgarmaydi.
#[derive(Deserialize, ToSchema)]
pub struct EventForm {
    pub text: Option<String>,
    pub pinned: Option<bool>,
    pub archived: Option<bool>,
}
/// Izoh va qo'ng'iroq yozuvi. Yozgan odam yoki rahbar o'zgartiradi, oldingi matni saqlanadi.
#[utoipa::path(put, path = "/api/leads/events/{id}", params(("id" = i64, Path)), request_body = EventForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn edit_event(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<EventForm>,
) -> Result<(), ApiError> {
    me.need(Area::Lidlar, 2)?;
    let txn = groups::lock(&s.db).await?;
    let e = lead_event::Entity::find_by_id(id).one(&txn).await?;
    let e = e.ok_or(ApiError::NotFound)?;
    let l = find(&txn, &me, e.lead_id).await?;
    // Birlashtirilgan lidning izohi asosiy kartada ko'rinadi.
    live(&txn, &me, l.merged_to.unwrap_or(l.id)).await?;
    let own = me.is_owner() || e.staff_id == me.staff_id;
    if !own || !matches!(e.kind, What::Izoh | What::Qongiroq) {
        return Err(ApiError::Forbidden);
    }
    let call = e.kind == What::Qongiroq;
    let (old, mut was) = (
        e.text.clone(),
        serde_json::from_str::<Vec<String>>(&e.was).unwrap_or_default(),
    );
    let mut row: lead_event::ActiveModel = e.into();
    if let Some(t) = f.text {
        let text = match t.trim() {
            "" if call => String::new(),
            t => clean(t, 1000, "Izohni yozing")?,
        };
        if text != old {
            if !old.is_empty() {
                was.push(old);
            }
            row.was = Set(serde_json::to_string(&was).expect("matnlar JSON bo'ladi"));
            row.text = Set(text);
        }
    }
    if let Some(x) = f.pinned {
        row.pinned = Set(x);
    }
    if let Some(x) = f.archived {
        row.archived_at = Set(x.then(Utc::now));
        if x {
            row.pinned = Set(false);
        }
    }
    if row.is_changed() {
        lead_event::Entity::update(row).exec(&txn).await?;
    }
    Ok(txn.commit().await?)
}

// --- birlashtirish ---
#[derive(Deserialize, ToSchema)]
pub struct MergeForm {
    /// Shu lid arxivga ketadi, tarixi va vazifalari asosiysida qoladi
    pub from: i64,
}
#[utoipa::path(post, path = "/api/leads/{id}/merge", params(("id" = i64, Path)), request_body = MergeForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn merge_leads(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<MergeForm>,
) -> Result<(), ApiError> {
    me.need(Area::Lidlar, 2)?;
    me.need(Area::Arxiv, 1)?;
    let txn = groups::lock(&s.db).await?;
    let l = live(&txn, &me, id).await?;
    let other = live(&txn, &me, f.from).await?;
    let phones = |x: &lead::Model| [Some(x.phone.clone()), x.parent_phone.clone()];
    let same = phones(&l)
        .iter()
        .flatten()
        .any(|p| phones(&other).contains(&Some(p.clone())));
    if id == f.from || !same {
        return Err(ApiError::Conflict(
            "Faqat bir xil raqamli lidlar birlashtiriladi",
        ));
    }
    if other.student_id.is_some() && other.student_id != l.student_id {
        return Err(ApiError::Conflict(
            "Uning o'quvchi kartasi bor. O'sha lidni ochib, shunisini unga qo'shing",
        ));
    }
    // Yopilgan kartaga qo'shilsa, yangi ariza ko'rinmay qoladi va vazifasi yopiq lidni eslatadi.
    let stages = items(&txn, "stages").await?;
    let shut = |x: &lead::Model| stages.iter().any(|s| s.id == x.stage_id && closed(s));
    if shut(&l) && !shut(&other) {
        return Err(ApiError::Conflict(
            "Bu lid yopilgan. Ochiq lidni ochib, shunisini unga qo'shing",
        ));
    }
    let name = other.name.clone();
    let mut tags = tags_of(&l.tags);
    tags.extend(tags_of(&other.tags));
    tags.sort_unstable();
    tags.dedup();
    let note = [l.note.as_str(), other.note.as_str()];
    let note: Vec<&str> = note.into_iter().filter(|x| !x.is_empty()).collect();
    let note: String = note.join("\n").chars().take(1000).collect();
    let (parent, main) = (l.parent_name.clone(), l.name.clone());
    let row = lead::ActiveModel {
        id: Set(id),
        tags: Set(tags_text(&tags)),
        note: Set(note),
        // Asosiysida bo'shlari to'ldiriladi, bori o'zgarmaydi.
        course_id: Set(l.course_id.or(other.course_id)),
        branch_id: Set(l.branch_id.or(other.branch_id)),
        staff_id: Set(l.staff_id.or(other.staff_id)),
        parent_phone: Set(l.parent_phone.or(other.parent_phone.clone())),
        parent_name: Set(if parent.is_empty() {
            other.parent_name.clone()
        } else {
            parent
        }),
        ..Default::default()
    };
    lead::Entity::update(row).exec(&txn).await?;
    todo::Entity::update_many()
        .col_expr(todo::Column::LeadId, Expr::value(id))
        .filter(todo::Column::LeadId.eq(f.from))
        .exec(&txn)
        .await?;
    // Oldin unga qo'shilganlari ham shu yerga o'tadi.
    lead::Entity::update_many()
        .col_expr(lead::Column::MergedTo, Expr::value(id))
        .filter(lead::Column::MergedTo.eq(f.from))
        .exec(&txn)
        .await?;
    let mut row: lead::ActiveModel = other.into();
    row.archived_at = Set(Some(Utc::now()));
    row.merged_to = Set(Some(id));
    lead::Entity::update(row).exec(&txn).await?;
    let e = Entry::new(What::Tahrir, format!("«{name}» lidi shunga qo'shildi"));
    log(&txn, &me, id, e).await?;
    let changes = vec![format!("«{name}» lidi qo'shildi")];
    audit::write(&txn, Some(&me), Kind::Edit, format!("Lid: {main}"), changes).await?;
    Ok(txn.commit().await?)
}

// --- formadan kelgan ariza ---
/// Tekshirilgan ariza. Yuborgan odam kirmagan: `Me` yo'q.
pub(crate) struct Came {
    pub title: String,
    pub name: String,
    pub phone: String,
    pub parent_name: String,
    pub parent_phone: Option<String>,
    pub note: String,
    /// Lid tarixiga yoziladigan qo'shimcha qatorlar
    pub told: Vec<String>,
    pub course_id: Option<i64>,
    pub branch_id: Option<i64>,
    /// Havoladagi manba, bo'lmasa odamning o'zi aytgani
    pub source_id: Option<i64>,
    pub said_source: Option<i64>,
    pub stage_id: Option<i64>,
    pub staff_id: Option<i64>,
    pub mins: i64,
    pub merge: bool,
    pub author_id: i64,
    /// Ariza qoldirilgan payt
    pub at: DateTime<Utc>,
}
/// Ariza tushadigan bosqich: ishlatilayotgan, o'zi savol so'ramaydigan.
fn takes(s: &list_item::Model) -> bool {
    s.archived_at.is_none() && !closed(s) && s.key.as_deref() != Some("trial")
}
pub(crate) async fn check_rule(
    txn: &DatabaseTransaction,
    me: &Me,
    stage: Option<i64>,
    staff: Option<i64>,
) -> Result<(), ApiError> {
    if let Some(id) = stage {
        let all = items(txn, "stages").await?;
        if !all.iter().any(|s| s.id == id && takes(s)) {
            return Err(ApiError::Invalid("Bosqichni tanlang"));
        }
    }
    if let Some(id) = staff
        && !people(txn, me).await?.iter().any(|p| p.id == id)
    {
        return Err(ApiError::Invalid("Mas'ulni tanlang"));
    }
    Ok(())
}
/// Tunda kelgan arizani ertalab 9 da eslatadi.
fn call_at(now: DateTime<Utc>, mins: i64) -> DateTime<Utc> {
    let at = now + Duration::minutes(mins);
    let local = at.naive_utc() + Duration::hours(5);
    let nine = local.date().and_hms_opt(9, 0, 0).unwrap_or(local);
    match local.hour() {
        0..=8 => nine.and_utc() - Duration::hours(5),
        21.. => nine.and_utc() + Duration::hours(19),
        _ => at,
    }
}
/// Yangi lid ochadi yoki shu raqamdagi ochiq lidga qo'shadi. Raqamni istalgan odam yozishi mumkin:
/// bor ma'lumot almashmaydi, faqat bo'shi to'ladi.
pub(crate) async fn receive(txn: &DatabaseTransaction, c: Came) -> Result<i64, ApiError> {
    let stages = items(txn, "stages").await?;
    let open = stages.iter().filter(|s| !closed(s)).map(|s| s.id);
    let old = lead::Entity::find()
        .filter(lead::Column::Phone.eq(&c.phone))
        .filter(lead::Column::ArchivedAt.is_null())
        .filter(lead::Column::StageId.is_in(open))
        .order_by_desc(lead::Column::Id);
    let old = if c.merge { old.one(txn).await? } else { None };
    // Forma egasi ketgan bo'lsa, ariza rahbarga boradi.
    let mut to = None;
    if let Some(id) = c.staff_id {
        let p = staff::Entity::find_by_id(id).filter(staff::Column::ArchivedAt.is_null());
        to = match p.one(txn).await? {
            Some(p) => Some(p.id),
            None => owner(txn).await?,
        };
    }
    let now = Utc::now();
    let author = (c.author_id, "Forma");
    let came = |text| Entry {
        at: c.at,
        ..Entry::new(What::Ariza, text)
    };
    let (id, name, task) = match old {
        Some(l) => {
            let mut text = format!("Yana ariza qoldirdi: «{}»", c.title);
            if l.name != c.name {
                text += &format!("\nIsmi: {}", c.name);
            }
            for line in &c.told {
                text += &format!("\n{line}");
            }
            // Bor izoh almashmaydi, yangisi tarixda ko'rinadi.
            if !l.note.is_empty() && !c.note.is_empty() && l.note != c.note {
                text += &format!("\nIzohi: {}", c.note);
            }
            let task = to.map(|x| l.staff_id.unwrap_or(x));
            let keep = |old: String, new: String| if old.is_empty() { new } else { old };
            let row = lead::ActiveModel {
                id: Set(l.id),
                parent_name: Set(keep(l.parent_name, c.parent_name)),
                parent_phone: Set(l.parent_phone.or(c.parent_phone)),
                note: Set(keep(l.note, c.note)),
                course_id: Set(l.course_id.or(c.course_id)),
                branch_id: Set(l.branch_id.or(c.branch_id)),
                staff_id: Set(l.staff_id.or(to)),
                ..Default::default()
            };
            lead::Entity::update(row).exec(txn).await?;
            log_as(txn, author, l.id, came(text)).await?;
            (l.id, l.name, task)
        }
        None => {
            let sources = items(txn, "sources").await?;
            let live = |id: &i64| {
                sources
                    .iter()
                    .any(|s| s.id == *id && s.archived_at.is_none())
            };
            let site = || sources.iter().find(|s| s.key.as_deref() == Some("site"));
            let source = c.source_id.filter(live).or(c.said_source.filter(live));
            let source = source.or_else(|| site().map(|s| s.id));
            let source = source.ok_or(ApiError::Invalid("Manbani tanlang"))?;
            let stage = stages.iter().find(|s| Some(s.id) == c.stage_id && takes(s));
            let stage = match stage {
                Some(s) => s.id,
                None => stage_by_key(txn, "new").await?,
            };
            let row = lead::ActiveModel {
                name: Set(c.name.clone()),
                phone: Set(c.phone),
                parent_name: Set(c.parent_name),
                parent_phone: Set(c.parent_phone),
                course_id: Set(c.course_id),
                branch_id: Set(c.branch_id),
                source_id: Set(source),
                stage_id: Set(stage),
                staff_id: Set(to),
                tags: Set(String::new()),
                note: Set(c.note),
                stage_at: Set(c.at),
                created_at: Set(c.at),
                ..Default::default()
            };
            let id = lead::Entity::insert(row).exec(txn).await?.last_insert_id;
            let mut text = format!("«{}» formasidan ariza keldi", c.title);
            for line in &c.told {
                text += &format!("\n{line}");
            }
            log_as(txn, author, id, came(text)).await?;
            (id, c.name, to)
        }
    };
    if let Some(staff_id) = task {
        let at = call_at(now, c.mins);
        todo::Entity::insert(todo::ActiveModel {
            staff_id: Set(staff_id),
            author_id: Set(staff_id),
            lead_id: Set(Some(id)),
            text: Set(format!("Arizaga qo'ng'iroq qiling: {name}")),
            repeat: Set(Repeat::Bir),
            start_at: Set(at),
            next_at: Set(Some(at)),
            ..Default::default()
        })
        .exec(txn)
        .await?;
    }
    let mut facts = vec![format!("Forma: {}", c.title)];
    // Telefon raqami tarixga va guruhga chiqmaydi.
    if let Some(l) = lead::Entity::find_by_id(id).one(txn).await? {
        if let Some(x) = l.course_id {
            let course = course::Entity::find_by_id(x).one(txn).await?;
            facts.extend(course.map(|c| format!("Kursi: {}", c.name)));
        }
        // Saytdagi nomi CRM'da topilmagan bo'lsa, o'zi yozgani. Raqam aralashgan gap olinmaydi.
        let safe = |x: &&String| x.chars().filter(char::is_ascii_digit).count() < 7;
        for line in c.told.iter().filter(safe) {
            let course = line.starts_with("Kursi: ") && l.course_id.is_none();
            if course || line.starts_with("Reklama: ") {
                facts.push(line.clone());
            }
        }
        if let Some(x) = l.branch_id {
            let branch = branch::Entity::find_by_id(x).one(txn).await?;
            facts.extend(branch.map(|b| format!("Filiali: {}", b.name)));
        }
        let source = list_item::Entity::find_by_id(l.source_id).one(txn).await?;
        facts.extend(source.map(|s| format!("Manbasi: {}", s.name)));
        if let Some(x) = l.staff_id {
            let staff = staff::Entity::find_by_id(x).one(txn).await?;
            facts.extend(staff.map(|p| format!("Mas'ul: {}", p.name)));
        }
    }
    audit::write(txn, None, Kind::Add, format!("Lid: {name}"), facts).await?;
    Ok(id)
}
pub(crate) async fn owner(txn: &DatabaseTransaction) -> Result<Option<i64>, DbErr> {
    let role = role::Entity::find()
        .filter(role::Column::Key.eq("owner"))
        .one(txn)
        .await?;
    let boss = staff::Entity::find()
        .filter(staff::Column::RoleId.eq(role.map_or(0, |r| r.id)))
        .filter(staff::Column::ArchivedAt.is_null())
        .order_by_asc(staff::Column::Id);
    Ok(boss.one(txn).await?.map(|s| s.id))
}

// --- sinov tugashi ---
/// Shuncha darsga kelgach, mas'ulga «qabul qilasizmi» eslatmasi tushadi.
// ponytail: markazda birinchi 3 dars bepul, boshqacha bo'lsa sozlamaga chiqadi.
const TRIAL: u64 = 3;
/// Davomat belgilangandan keyin, shu tranzaksiyada.
pub(crate) async fn tried(txn: &DatabaseTransaction, enrolls: &[i64]) -> Result<(), DbErr> {
    let tries = enroll::Entity::find()
        .filter(enroll::Column::Id.is_in(enrolls.iter().copied()))
        .filter(enroll::Column::Trial.eq(true))
        .filter(enroll::Column::ToDay.is_null());
    // Odatdagi davomatda sinovdagi bola yo'q: boshqa hech narsa so'ralmaydi.
    let tries = tries.all(txn).await?;
    if tries.is_empty() {
        return Ok(());
    }
    let trial = stage_by_key(txn, "trial").await?;
    for e in tries {
        let came = mark::Entity::find()
            .filter(mark::Column::EnrollId.eq(e.id))
            .filter(mark::Column::Came.is_in([mark::Came::Keldi, mark::Came::Kechikdi]));
        if came.count(txn).await? < TRIAL {
            continue;
        }
        let own = lead::Entity::find()
            .filter(lead::Column::StudentId.eq(e.student_id))
            .filter(lead::Column::StageId.eq(trial))
            .filter(lead::Column::ArchivedAt.is_null());
        let Some(l) = own.one(txn).await? else {
            continue;
        };
        let text = format!("Sinov darslari tugadi: {}. Qabul qilasizmi?", l.name);
        let told = todo::Entity::find()
            .filter(todo::Column::LeadId.eq(l.id))
            .filter(todo::Column::Text.starts_with("Sinov darslari tugadi"))
            .filter(todo::Column::StartAt.gte(l.stage_at));
        if told.count(txn).await? > 0 {
            continue;
        }
        let moved = lead_event::Entity::find()
            .filter(lead_event::Column::LeadId.eq(l.id))
            .filter(lead_event::Column::ToStage.eq(trial))
            .order_by_desc(lead_event::Column::Id);
        let moved = moved.one(txn).await?.map(|e| e.staff_id);
        // Mas'uli bo'lmasa yoki ketgan bo'lsa, sinovga yozgan xodimga.
        for id in [l.staff_id, moved].into_iter().flatten() {
            let to = staff::Entity::find_by_id(id).filter(staff::Column::ArchivedAt.is_null());
            if to.count(txn).await? == 0 {
                continue;
            }
            let now = Utc::now();
            todo::Entity::insert(todo::ActiveModel {
                staff_id: Set(id),
                author_id: Set(id),
                lead_id: Set(Some(l.id)),
                text: Set(text),
                repeat: Set(Repeat::Bir),
                start_at: Set(now),
                next_at: Set(Some(now)),
                ..Default::default()
            })
            .exec(txn)
            .await?;
            break;
        }
    }
    Ok(())
}

// --- bosqich ---
#[derive(Deserialize, ToSchema)]
pub struct StageForm {
    pub stage_id: i64,
    /// Rad etilsa majburiy
    pub reject_id: Option<i64>,
}
const STUDIES: &str =
    "Bu lid o'quvchi bo'lgan. Ketgan bo'lsa, o'quvchi sahifasida guruhdan chiqaring";
/// Oddiy bosqich yoki rad etish. Sinov va qabul uchun `join_lead`: unga guruh kerak.
#[utoipa::path(post, path = "/api/leads/{id}/stage", params(("id" = i64, Path)), request_body = StageForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn move_lead(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<StageForm>,
) -> Result<(), ApiError> {
    me.need(Area::Lidlar, 2)?;
    let txn = groups::lock(&s.db).await?;
    let l = live(&txn, &me, id).await?;
    let to = picked(&txn, "stages", f.stage_id, None, "Bosqichni tanlang").await?;
    if to.id == l.stage_id {
        return Ok(());
    }
    if l.stage_id == stage_by_key(&txn, "student").await? {
        return Err(ApiError::Conflict(STUDIES));
    }
    // Faqat sinovdagisi: o'qiyotgan boshqa guruhlariga lid tegmaydi.
    let study = match l.student_id {
        Some(x) => {
            enroll::Entity::find()
                .filter(enroll::Column::StudentId.eq(x))
                .filter(enroll::Column::ToDay.is_null())
                .filter(enroll::Column::Trial.eq(true))
                .all(&txn)
                .await?
        }
        None => vec![],
    };
    let (mut reject, mut text) = (None, String::new());
    match to.key.as_deref() {
        Some("trial" | "student") => return Err(ApiError::Invalid("Guruhni tanlang")),
        Some("rejected") => {
            let why = f.reject_id.ok_or(ApiError::Invalid("Sababini tanlang"))?;
            let why = picked(&txn, "rejects", why, None, "Sababini tanlang").await?;
            for e in study {
                me.need(Area::Oquvchilar, 2)?;
                students::leave(&txn, &me, e.id).await?;
            }
            (reject, text) = (Some(why.id), why.name);
        }
        _ if !study.is_empty() => {
            return Err(ApiError::Conflict(
                "Bu lid sinov darsida. Avval qabul qiling yoki rad eting",
            ));
        }
        _ => {}
    }
    shift(&txn, &me, l, to.id, reject, text).await?;
    Ok(txn.commit().await?)
}
#[derive(Deserialize, ToSchema)]
pub struct JoinForm {
    /// Bo'sh: sinovdagi guruhiga qabul qilinadi
    pub group_id: Option<i64>,
    pub trial: bool,
    /// Lidning raqami ota-onasiniki: bolaning o'z telefoni yo'q
    #[serde(default)]
    pub parents: bool,
    /// Shu raqamdagi bor o'quvchi. Bo'sh: yangi karta (ismi ham bir xil bo'lsa, borining o'zi)
    #[serde(default)]
    pub student_id: Option<i64>,
}
/// Sinov darsiga yozadi yoki o'qishga qabul qiladi. O'quvchi kartasi shu yerda ochiladi.
#[utoipa::path(post, path = "/api/leads/{id}/join", params(("id" = i64, Path)), request_body = JoinForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn join_lead(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<JoinForm>,
) -> Result<Json<i64>, ApiError> {
    me.need(Area::Lidlar, 2)?;
    me.need(Area::Oquvchilar, 2)?;
    let txn = groups::lock(&s.db).await?;
    let l = live(&txn, &me, id).await?;
    if l.stage_id == stage_by_key(&txn, "student").await? {
        return Err(ApiError::Conflict("Bu lid allaqachon o'quvchi bo'lgan"));
    }
    let Some(group) = f.group_id else {
        let tried = enroll::Entity::find()
            .filter(enroll::Column::StudentId.eq(l.student_id.unwrap_or(0)))
            .filter(enroll::Column::ToDay.is_null())
            .filter(enroll::Column::Trial.eq(true))
            .order_by_desc(enroll::Column::Id);
        let e = tried.one(&txn).await?;
        let e = e.ok_or(ApiError::Invalid("Guruhni tanlang"))?;
        if f.trial {
            return Err(ApiError::Conflict("Bu lid hozir ham sinov darsida"));
        }
        students::accept(&txn, &me, e.id).await?;
        txn.commit().await?;
        return Ok(Json(e.student_id));
    };
    let person = match (l.student_id, f.student_id) {
        (Some(x), _) => student::Entity::find_by_id(x).one(&txn).await?,
        (None, Some(x)) => {
            let phones = [Some(&l.phone), l.parent_phone.as_ref()];
            Some(students::with_phone(&txn, x, phones.into_iter().flatten()).await?)
        }
        (None, None) => None,
    };
    // Davomat va to'lov xabarlari ota-ona raqamiga boradi, shuning uchun kimniki ekani muhim.
    let (phone, parent_phone) = match &l.parent_phone {
        None if f.parents => (String::new(), l.phone.clone()),
        other => (l.phone.clone(), other.clone().unwrap_or_default()),
    };
    let form = StudentForm {
        name: l.name.clone(),
        phone,
        parent_name: l.parent_name.clone(),
        parent_phone,
    };
    let (student, change) = students::admit(&txn, &me, person, form, group, f.trial).await?;
    let to = stage_by_key(&txn, if f.trial { "trial" } else { "student" }).await?;
    let mut row: lead::ActiveModel = l.into();
    row.student_id = Set(Some(student));
    let l = lead::Entity::update(row).exec(&txn).await?;
    if l.stage_id == to {
        // Sinovdagi bola yana bitta guruhga yozildi: bosqichi o'sha.
        log(&txn, &me, id, Entry::new(What::Tahrir, change)).await?;
    } else {
        shift(&txn, &me, l, to, None, change).await?;
    }
    txn.commit().await?;
    Ok(Json(student))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tags() {
        assert_eq!(tags_text(&[]), "");
        assert_eq!(tags_text(&[3, 12]), ",3,12,");
        assert_eq!(tags_of(",3,12,"), [3, 12]);
        assert!(tags_of("").is_empty());
    }
}
