//! O'quvchi puli: oylik hisob (`charge`), to'lovlar (`receipt`), qarz va qoldiq.
use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Datelike, Days, Months, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, DatabaseTransaction, FromQueryResult, PaginatorTrait, QueryOrder,
    QuerySelect, QueryTrait, Statement, TransactionTrait, entity::prelude::*,
    sea_query::OnConflict,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind, PAGE, diff, has},
    auth::{Area, Me},
    clean,
    entity::{
        charge, discount, enroll, group_plan, holiday, list_item, pause, receipt, setting, student,
        study_group,
    },
    groups,
    panel::money,
    relief, students,
    timetable::{Class, Plan, day_text, today},
};

// --- oylik hisob ---
/// O'ziga to'g'ri kelgan darslar ulushi, 1 000 so'mgacha yaxlitlanadi. To'liq oy to'liq narxda.
fn share(price: i64, own: i64, of: i64) -> i64 {
    match of {
        0 => 0,
        _ if own == of => price,
        _ => ((price * own + 500 * of) / (1000 * of) * 1000).min(price),
    }
}
pub(crate) fn first(d: NaiveDate) -> NaiveDate {
    d - Days::new(u64::from(d.day0()))
}
/// Doimiy jadvaldagi dars kunlari: ko'chirish pulga ta'sir qilmaydi, bayramda dars yo'q. Oy o'rtasida
/// ochilgan guruhning oldingi kunlari birinchi jadvali bo'yicha sanaladi, aks holda chala oy to'liq chiqadi.
fn lesson_days(class: &Class, off: &[holiday::Model], month: NaiveDate) -> Vec<NaiveDate> {
    let end = month + Months::new(1);
    let plan = |d| class.plan_on(d).or(class.plans.first());
    let on = |d: &NaiveDate| {
        plan(*d).is_some_and(|p| p.on(*d))
            && !off.iter().any(|h| h.from_day <= *d && *d <= h.to_day)
    };
    month
        .iter_days()
        .take_while(|d| *d < end)
        .filter(on)
        .collect()
}
/// Pulli kunlari. Kirgan kuniyoq chiqqan bo'lsa (adashib qo'shilgan), pul yozilmaydi.
fn paid_days(e: &enroll::Model) -> Option<(NaiveDate, NaiveDate)> {
    let from = e.paid_from.unwrap_or(e.from_day);
    let to = e.to_day.unwrap_or(NaiveDate::MAX);
    (!e.trial && from < to).then_some((from, to))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Settle {
    /// Oy boshi: borlariga tegmaydi
    New,
    /// Kirdi, chiqdi, muzladi yoki chegirmasi o'zgardi: qayta sanaladi, oyning narxi va muddati qoladi
    Again,
    /// Guruhning yangi narxi shu oydan
    Reprice,
}
/// Joriy oy hisobini yozadi, o'tgan oylarga tegmaydi. `groups::lock` ichida chaqiriladi.
/// `of` o'quvchi va guruh bo'yicha tanlaydi: bitta juftlikning hamma o'qishi birga kelishi shart.
pub async fn settle(txn: &DatabaseTransaction, of: Condition, how: Settle) -> Result<(), DbErr> {
    let month = first(today());
    let end = month + Months::new(1) - Days::new(1);
    let mut pairs: BTreeMap<(i64, i64), Vec<_>> = BTreeMap::new();
    let still = Condition::any()
        .add(enroll::Column::ToDay.is_null())
        .add(enroll::Column::ToDay.gte(month));
    for e in enroll::Entity::find()
        .filter(of)
        .filter(still)
        .all(txn)
        .await?
    {
        let spans = pairs.entry((e.group_id, e.student_id)).or_default();
        let days = paid_days(&e).filter(|(from, _)| *from <= end);
        spans.extend(days.map(|(from, to)| (from, to, e.id)));
    }
    let ids: BTreeSet<i64> = pairs.keys().map(|k| k.0).collect();
    if ids.is_empty() {
        return Ok(());
    }
    let known = charge::Entity::find()
        .filter(charge::Column::Month.eq(month))
        .filter(charge::Column::GroupId.is_in(ids.clone()))
        .all(txn)
        .await?;
    let mut known: BTreeMap<_, _> = known
        .into_iter()
        .map(|c| ((c.group_id, c.student_id), c))
        .collect();
    let rows = study_group::Entity::find()
        .filter(study_group::Column::Id.is_in(ids.clone()))
        .all(txn)
        .await?;
    let prices: BTreeMap<i64, i64> = rows.into_iter().map(|g| (g.id, g.price)).collect();
    let mut plans: BTreeMap<i64, Vec<Plan>> = BTreeMap::new();
    let rows = group_plan::Entity::find()
        .filter(group_plan::Column::GroupId.is_in(ids.clone()))
        .order_by_asc(group_plan::Column::FromDay);
    for p in rows.all(txn).await? {
        plans.entry(p.group_id).or_default().push(p.into());
    }
    let off = holiday::Entity::find()
        .filter(holiday::Column::ArchivedAt.is_null())
        .filter(holiday::Column::FromDay.lte(end))
        .filter(holiday::Column::ToDay.gte(month))
        .all(txn)
        .await?;
    // Guruhning birinchi darsigacha bo'lgan kunlar uchun hech kim to'lamaydi.
    let opened: BTreeMap<i64, NaiveDate> = plans
        .iter()
        .filter_map(|(g, p)| Some((*g, p.first()?.from)))
        .collect();
    let days: BTreeMap<i64, Vec<NaiveDate>> = ids
        .into_iter()
        .map(|g| {
            let class = Class {
                id: g,
                name: String::new(),
                branch_id: 0,
                teacher_id: 0,
                plans: plans.remove(&g).unwrap_or_default(),
            };
            (g, lesson_days(&class, &off, month))
        })
        .collect();
    let mut ice: BTreeMap<i64, Vec<(NaiveDate, NaiveDate)>> = BTreeMap::new();
    let rows = pause::Entity::find()
        .filter(pause::Column::FromDay.lte(end))
        .filter(pause::Column::ToDay.gte(month));
    for p in rows.all(txn).await? {
        ice.entry(p.enroll_id)
            .or_default()
            .push((p.from_day, p.to_day));
    }
    let cuts = discount::Entity::find().filter(relief::in_force(month));
    let cuts: BTreeMap<(i64, i64), discount::Model> = cuts
        .all(txn)
        .await?
        .into_iter()
        .map(|d| ((d.group_id, d.student_id), d))
        .collect();
    let pay_day = due_day(txn).await?;
    let mut new = vec![];
    for ((group, person), mut spans) in pairs {
        let open = spans.iter().any(|s| s.1 == NaiveDate::MAX);
        for s in &mut spans {
            s.0 = opened.get(&group).map_or(s.0, |d| s.0.max(*d));
        }
        let old = known.remove(&(group, person));
        // Yangi narx ketgan o'quvchiga qarz qo'shmaydi.
        let keep = how == Settle::New || (how == Settle::Reprice && !open);
        if old.is_some() && keep {
            continue;
        }
        let all = &days[&group];
        let frozen = |id: &i64, d: &NaiveDate| {
            let mut own = ice.get(id).into_iter().flatten();
            own.any(|(a, b)| a <= d && d <= b)
        };
        let mine = |d: &NaiveDate| {
            let mut own = spans.iter();
            own.any(|(a, b, id)| a <= d && d <= b && !frozen(id, d))
        };
        let own = all.iter().filter(|d| mine(d)).count();
        let price = match &old {
            Some(c) if how != Settle::Reprice => c.price,
            _ => prices[&group],
        };
        let (part, of) = (own as i64, all.len() as i64);
        let cut = cuts.get(&(group, person)).map_or(0, |d| d.cut(price));
        let amount = share(price - cut, part, of);
        let saved = share(price, part, of) - amount;
        if let Some(c) = old {
            let mut row: charge::ActiveModel = c.into();
            row.price = Set(price);
            row.lessons = Set(own as i32);
            row.of_lessons = Set(all.len() as i32);
            row.amount = Set(amount);
            row.discount = Set(saved);
            charge::Entity::update(row).exec(txn).await?;
        } else if let Some(from) = month
            .iter_days()
            .take_while(|d| *d <= end)
            .find(mine)
            .filter(|_| own > 0)
        {
            // To'lov kunidan keyin kelgan yoki muzlatishdan qaytganning birinchi muddati keyingi oyda.
            let due = month + Days::new(u64::from(pay_day) - 1);
            let due = if due < from {
                due + Months::new(1)
            } else {
                due
            };
            new.push(charge::ActiveModel {
                student_id: Set(person),
                group_id: Set(group),
                month: Set(month),
                price: Set(price),
                lessons: Set(own as i32),
                of_lessons: Set(all.len() as i32),
                amount: Set(amount),
                discount: Set(saved),
                due: Set(due),
                ..Default::default()
            });
        }
    }
    for part in new.chunks(500) {
        charge::Entity::insert_many(part.to_vec()).exec(txn).await?;
    }
    Ok(())
}
pub fn pair(student: i64, group: i64) -> Condition {
    Condition::all()
        .add(enroll::Column::StudentId.eq(student))
        .add(enroll::Column::GroupId.eq(group))
}

const MONTH: &str = "money.month";
const DUE_DAY: &str = "money.due_day";
async fn read<C: ConnectionTrait>(db: &C, key: &str) -> Result<Option<String>, DbErr> {
    let row = setting::Entity::find_by_id(key).one(db).await?;
    Ok(row.map(|r| r.value))
}
async fn write<C: ConnectionTrait>(db: &C, key: &str, value: String) -> Result<(), DbErr> {
    setting::Entity::insert(setting::ActiveModel {
        key: Set(key.into()),
        value: Set(value),
    })
    .on_conflict(
        OnConflict::column(setting::Column::Key)
            .update_column(setting::Column::Value)
            .to_owned(),
    )
    .exec_without_returning(db)
    .await?;
    Ok(())
}
async fn due_day<C: ConnectionTrait>(db: &C) -> Result<u32, DbErr> {
    Ok(read(db, DUE_DAY)
        .await?
        .and_then(|v| v.parse().ok())
        .unwrap_or(10))
}

/// Yangi oy hisobi bir marta yoziladi. Ikkala nusxa ham chaqiradi, navbatni `groups::lock` ushlaydi.
/// ponytail: butun oy o'chiq turgan server o'sha oyni yozmaydi, kerak bo'lsa oylar ustida aylaning.
pub async fn new_month(db: &DatabaseConnection) -> Result<(), DbErr> {
    let month = first(today()).to_string();
    if read(db, MONTH).await?.as_ref() == Some(&month) {
        return Ok(());
    }
    let txn = groups::lock(db).await?;
    if read(&txn, MONTH).await?.as_ref() != Some(&month) {
        settle(&txn, Condition::all(), Settle::New).await?;
        write(&txn, MONTH, month).await?;
    }
    txn.commit().await
}
/// Bot ulanmagan bo'lsa ham ishlaydi.
pub async fn run(db: DatabaseConnection) {
    loop {
        if let Err(e) = new_month(&db).await {
            tracing::error!("oylik hisob yozilmadi: {e}");
        }
        tokio::time::sleep(std::time::Duration::from_secs(60)).await;
    }
}

// --- qarz va qoldiq ---
/// Bitta o'quvchining bitta guruhdagi puli.
#[derive(Clone, Debug, FromQueryResult)]
pub struct Balance {
    pub student_id: i64,
    pub group_id: i64,
    /// Eski qarz va hamma oylar
    total: i64,
    /// Shundan muddati o'tgani
    overdue: i64,
    paid: i64,
}
impl Balance {
    /// Muddati o'tgan qarz
    pub fn debt(&self) -> i64 {
        (self.overdue - self.paid).max(0)
    }
    /// Muddati hali kelmagani
    pub fn left(&self) -> i64 {
        (self.total - self.paid).max(0) - self.debt()
    }
    /// Ortiqcha to'lagani
    pub fn credit(&self) -> i64 {
        (self.paid - self.total).max(0)
    }
}
/// `student` bo'sh: to'lab bo'lmaganlarning hammasi, muddati kelmagani ham.
pub async fn balances<C: ConnectionTrait>(
    db: &C,
    student: Option<i64>,
) -> Result<Vec<Balance>, DbErr> {
    let (only, having) = match student {
        Some(_) => ("AND student_id = $2", ""),
        None => ("", "HAVING SUM(total) > SUM(paid)"),
    };
    let sql = format!(
        "SELECT student_id, group_id, CAST(SUM(total) AS BIGINT) AS total, \
         CAST(SUM(overdue) AS BIGINT) AS overdue, CAST(SUM(paid) AS BIGINT) AS paid FROM ( \
         SELECT student_id, group_id, opening_debt AS total, opening_debt AS overdue, 0 AS paid \
         FROM enroll WHERE opening_debt > 0 {only} \
         UNION ALL SELECT student_id, group_id, amount, CASE WHEN due < $1 THEN amount ELSE 0 END, 0 \
         FROM charge WHERE amount > 0 {only} \
         UNION ALL SELECT student_id, group_id, 0, 0, CASE WHEN back THEN -amount ELSE amount END \
         FROM receipt WHERE amount > 0 {only} \
         ) AS x GROUP BY student_id, group_id {having}"
    );
    let mut values: Vec<Value> = vec![today().into()];
    values.extend(student.map(Value::from));
    let query = Statement::from_sql_and_values(db.get_database_backend(), sql, values);
    Balance::find_by_statement(query).all(db).await
}
/// Ota-onaga ko'rinadigani: bitta guruhga to'lanishi kerak bo'lgan pul.
#[derive(Serialize, ToSchema)]
pub struct Due {
    #[serde(skip)]
    pub student_id: i64,
    pub group_id: i64,
    /// Muddati o'tgani
    pub debt: i64,
    /// Muddati kelmagani
    pub left: i64,
    /// Eng yaqin muddat, `left` bo'lsa
    pub due: Option<NaiveDate>,
}
/// `student` bo'sh: hamma o'quvchilar. To'lab bo'lingan guruhlar kirmaydi.
pub async fn dues<C: ConnectionTrait>(db: &C, student: Option<i64>) -> Result<Vec<Due>, DbErr> {
    let mut ahead = charge::Entity::find()
        .filter(charge::Column::Due.gte(today()))
        .filter(charge::Column::Amount.gt(0));
    if let Some(id) = student {
        ahead = ahead.filter(charge::Column::StudentId.eq(id));
    }
    let mut next: BTreeMap<(i64, i64), NaiveDate> = BTreeMap::new();
    for c in ahead.all(db).await? {
        let due = next.entry((c.student_id, c.group_id)).or_insert(c.due);
        *due = Ord::min(*due, c.due);
    }
    let mut out = vec![];
    for b in balances(db, student).await? {
        let (debt, left) = (b.debt(), b.left());
        if debt + left > 0 {
            let due = next.get(&(b.student_id, b.group_id)).copied();
            out.push(Due {
                student_id: b.student_id,
                group_id: b.group_id,
                debt,
                left,
                due: due.filter(|_| left > 0),
            });
        }
    }
    out.sort_by_key(|d| (d.student_id, d.group_id));
    Ok(out)
}

// --- to'lovlar ---
#[derive(Deserialize, ToSchema)]
pub struct ReceiptForm {
    pub student_id: i64,
    pub group_id: i64,
    pub amount: i64,
    pub method_id: i64,
    /// Bugun yoki oxirgi 31 kun ichida
    pub day: NaiveDate,
    pub note: String,
    /// Oyna ochilganda bir marta yaratiladi: tugma ikki marta bosilsa ham bitta to'lov
    pub key: String,
    /// Ortiqcha to'langan pulni qaytarish
    #[serde(default)]
    pub back: bool,
}
#[utoipa::path(post, path = "/api/receipts", request_body = ReceiptForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 403, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_receipt(
    State(s): State<AppState>,
    me: Me,
    Json(f): Json<ReceiptForm>,
) -> Result<Json<i64>, ApiError> {
    me.need(Area::Tolovlar, 2)?;
    if f.back {
        me.need(Area::Arxiv, 1)?;
    }
    if !(1..=100_000_000).contains(&f.amount) {
        return Err(ApiError::Invalid("Summani yozing"));
    }
    let now = today();
    if f.day > now || f.day < now - Days::new(31) {
        return Err(ApiError::Invalid("Sana oxirgi 31 kun ichida bo'lsin"));
    }
    if !(8..=64).contains(&f.key.len()) {
        return Err(ApiError::Invalid("Sahifani yangilang"));
    }
    if f.note.chars().count() > 300 {
        return Err(ApiError::Invalid("Matn juda uzun"));
    }
    let txn = groups::lock(&s.db).await?;
    let person = students::find(&txn, &me, f.student_id).await?;
    let group = groups::find(&txn, &me, f.group_id).await?;
    let old = receipt::Entity::find()
        .filter(receipt::Column::Key.eq(&f.key))
        .one(&txn)
        .await?;
    if let Some(r) = old {
        let same = (r.student_id, r.group_id, r.amount, r.back)
            == (f.student_id, f.group_id, f.amount, f.back);
        return same
            .then_some(Json(r.id))
            .ok_or(ApiError::Conflict("Bu to'lov yozilgan, sahifani yangilang"));
    }
    let been = enroll::Entity::find().filter(pair(f.student_id, f.group_id));
    if been.count(&txn).await? == 0 {
        return Err(ApiError::Invalid("O'quvchi bu guruhda o'qimagan"));
    }
    let method = list_item::Entity::find_by_id(f.method_id)
        .filter(list_item::Column::List.eq("methods"))
        .filter(list_item::Column::ArchivedAt.is_null())
        .one(&txn)
        .await?
        .ok_or(ApiError::Invalid("To'lov turini tanlang"))?;
    if f.back {
        let all = balances(&txn, Some(f.student_id)).await?;
        let mine = all.iter().find(|b| b.group_id == f.group_id);
        let credit = mine.map_or(0, Balance::credit);
        if f.amount > credit {
            return Err(ApiError::Refused(format!(
                "Ortiqcha to'langani {} so'm, undan ko'p qaytarilmaydi",
                money(credit)
            )));
        }
    }
    let note = f.note.trim().to_owned();
    let mut changes = vec![format!(
        "{} so'm, {}, «{}»",
        money(f.amount),
        method.name,
        group.name
    )];
    if f.day != now {
        changes.push(format!("Sanasi: {}", day_text(f.day)));
    }
    if !note.is_empty() {
        changes.push(format!("Izoh: {note}"));
    }
    let done = receipt::Entity::insert(receipt::ActiveModel {
        student_id: Set(f.student_id),
        group_id: Set(f.group_id),
        branch_id: Set(group.branch_id),
        teacher_id: Set(Some(group.teacher_id)),
        method_id: Set(f.method_id),
        amount: Set(f.amount),
        back: Set(f.back),
        reverses_id: Set(None),
        day: Set(f.day),
        note: Set(note),
        key: Set(f.key),
        staff_id: Set(me.staff_id),
        who: Set(me.name.clone()),
        at: Set(Utc::now()),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    let owes = dues(&txn, Some(f.student_id)).await?;
    let owes = owes.iter().find(|d| d.group_id == f.group_id);
    let owes = owes.map_or(0, |d| d.debt + d.left);
    changes.push(if owes > 0 {
        format!("Qolgan to'lovi: {} so'm", money(owes))
    } else {
        "Shu guruhga qarzi qolmadi".into()
    });
    let what = if f.back {
        "To'lov qaytarildi"
    } else {
        "To'lov"
    };
    let what = format!("{what}: {}", person.name);
    audit::write(&txn, Some(&me), Kind::Add, what, changes).await?;
    txn.commit().await?;
    Ok(Json(done.last_insert_id))
}

#[derive(Deserialize, ToSchema)]
pub struct CancelForm {
    pub reason: String,
}
/// Yozuv joyida qoladi, yoniga bugungi sana bilan teskarisi yoziladi.
#[utoipa::path(post, path = "/api/receipts/{id}/cancel", params(("id" = i64, Path)), request_body = CancelForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn cancel_receipt(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<CancelForm>,
) -> Result<(), ApiError> {
    me.need(Area::Tolovlar, 2)?;
    me.need(Area::Arxiv, 1)?;
    let reason = clean(&f.reason, 300, "Sababini yozing")?;
    let txn = groups::lock(&s.db).await?;
    let r = receipt::Entity::find_by_id(id)
        .filter(receipt::Column::GroupId.in_subquery(groups::visible(&me)))
        .one(&txn)
        .await?
        .ok_or(ApiError::NotFound)?;
    let again = receipt::Entity::find().filter(receipt::Column::ReversesId.eq(id));
    if r.reverses_id.is_some() || again.count(&txn).await? > 0 {
        return Err(ApiError::Conflict("Bu to'lov bekor qilingan"));
    }
    let person = student::Entity::find_by_id(r.student_id).one(&txn).await?;
    let person = person.ok_or(ApiError::NotFound)?;
    let changes = vec![
        format!("{} so'm, {}", money(r.amount), day_text(r.day)),
        format!("Sababi: {reason}"),
    ];
    let mut row: receipt::ActiveModel = r.clone().into();
    row.id = sea_orm::ActiveValue::NotSet;
    row.back = Set(!r.back);
    row.reverses_id = Set(Some(id));
    row.day = Set(today());
    row.note = Set(reason);
    row.key = Set(format!("bekor-{id}"));
    row.staff_id = Set(me.staff_id);
    row.who = Set(me.name.clone());
    row.at = Set(Utc::now());
    receipt::Entity::insert(row).exec(&txn).await?;
    let what = format!("To'lov bekor qilindi: {}", person.name);
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}

#[derive(Serialize, ToSchema)]
pub struct ReceiptRow {
    pub id: i64,
    pub student_id: i64,
    pub name: String,
    pub group_id: i64,
    pub method_id: i64,
    pub amount: i64,
    /// Pul qaytarilgan yoki to'lov bekor qilingan
    pub back: bool,
    /// Boshqa yozuvni bekor qiladi
    pub reversal: bool,
    /// Keyin bekor qilingan
    pub cancelled: bool,
    pub day: NaiveDate,
    pub note: String,
    pub who: String,
    pub at: DateTime<Utc>,
}
async fn receipt_rows<C: ConnectionTrait>(
    db: &C,
    list: Vec<receipt::Model>,
) -> Result<Vec<ReceiptRow>, DbErr> {
    let ids = list.iter().map(|r| r.id);
    let gone: BTreeSet<i64> = receipt::Entity::find()
        .filter(receipt::Column::ReversesId.is_in(ids))
        .all(db)
        .await?
        .into_iter()
        .filter_map(|r| r.reverses_id)
        .collect();
    let ids = list.iter().map(|r| r.student_id);
    let people = student::Entity::find()
        .filter(student::Column::Id.is_in(ids))
        .all(db)
        .await?;
    let names: BTreeMap<i64, String> = people.into_iter().map(|s| (s.id, s.name)).collect();
    let row = |r: receipt::Model| ReceiptRow {
        name: names.get(&r.student_id).cloned().unwrap_or_default(),
        reversal: r.reverses_id.is_some(),
        cancelled: gone.contains(&r.id),
        id: r.id,
        student_id: r.student_id,
        group_id: r.group_id,
        method_id: r.method_id,
        amount: r.amount,
        back: r.back,
        day: r.day,
        note: r.note,
        who: r.who,
        at: r.at,
    };
    Ok(list.into_iter().map(row).collect())
}

#[derive(Deserialize, IntoParams)]
pub struct ReceiptFilter {
    /// Oyning istalgan kuni. Bo'sh: hammasi
    pub month: Option<NaiveDate>,
    pub method: Option<i64>,
    pub group: Option<i64>,
    /// O'quvchi ismi
    pub q: Option<String>,
    pub page: Option<u64>,
}
#[derive(Serialize, ToSchema)]
pub struct ReceiptPage {
    pub rows: Vec<ReceiptRow>,
    pub total: u64,
    pub pages: u64,
    /// Filtr bo'yicha tushgani, qaytarilgani ayrilgan
    pub sum: i64,
}
pub(crate) async fn income<C: ConnectionTrait>(db: &C, only: Condition) -> Result<i64, DbErr> {
    use sea_orm::ExprTrait;
    let minus = Expr::val(0i64).sub(Expr::col(receipt::Column::Amount));
    let net = Expr::case(receipt::Column::Back.eq(true), minus)
        .finally(Expr::col(receipt::Column::Amount));
    let sum: Option<Option<i64>> = receipt::Entity::find()
        .select_only()
        .expr(Expr::expr(net).sum().cast_as("bigint"))
        .filter(only)
        .into_tuple()
        .one(db)
        .await?;
    Ok(sum.flatten().unwrap_or(0))
}
fn in_month(month: NaiveDate) -> Condition {
    let from = first(month);
    Condition::all()
        .add(receipt::Column::Day.gte(from))
        .add(receipt::Column::Day.lt(from + Months::new(1)))
}
#[utoipa::path(get, path = "/api/receipts", params(ReceiptFilter), responses((status = 200, description = "Bajarildi", body = ReceiptPage), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn receipts(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<ReceiptFilter>,
) -> Result<Json<ReceiptPage>, ApiError> {
    me.need(Area::Tolovlar, 1)?;
    let mut only = Condition::all().add(receipt::Column::GroupId.in_subquery(groups::visible(&me)));
    if let Some(m) = f.month {
        only = only.add(in_month(m));
    }
    if let Some(m) = f.method {
        only = only.add(receipt::Column::MethodId.eq(m));
    }
    if let Some(g) = f.group {
        only = only.add(receipt::Column::GroupId.eq(g));
    }
    if let Some(text) = f.q.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        let who = student::Entity::find()
            .select_only()
            .column(student::Column::Id)
            .filter(has(student::Column::Name, text));
        only = only.add(receipt::Column::StudentId.in_subquery(who.into_query()));
    }
    let list = receipt::Entity::find()
        .filter(only.clone())
        .order_by_desc(receipt::Column::Day)
        .order_by_desc(receipt::Column::Id)
        .paginate(&s.db, PAGE);
    let total = list.num_items().await?;
    let rows = list
        .fetch_page(f.page.unwrap_or(1).saturating_sub(1))
        .await?;
    Ok(Json(ReceiptPage {
        rows: receipt_rows(&s.db, rows).await?,
        total,
        pages: total.div_ceil(PAGE),
        sum: income(&s.db, only).await?,
    }))
}

// --- bitta o'quvchi ---
#[derive(Serialize, ToSchema)]
pub struct ChargeRow {
    pub month: NaiveDate,
    pub price: i64,
    /// Oydagi `of_lessons` darsdan nechtasi uchun
    pub lessons: i32,
    pub of_lessons: i32,
    pub amount: i64,
    /// Chegirma tufayli kamaygani
    pub discount: i64,
    pub due: NaiveDate,
}
#[derive(Serialize, ToSchema)]
pub struct GroupMoney {
    pub group_id: i64,
    /// Muddati o'tgani
    pub debt: i64,
    /// Muddati kelmagani
    pub left: i64,
    /// Ortiqcha to'langani
    pub credit: i64,
    /// Eng yaqin muddat, `left` bo'lsa
    pub due: Option<NaiveDate>,
    /// Daftardan ko'chirilgani
    pub opening: i64,
    /// Yangisi oldinda
    pub charges: Vec<ChargeRow>,
    pub receipts: Vec<ReceiptRow>,
}
#[utoipa::path(get, path = "/api/students/{id}/money", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = [GroupMoney]), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn student_money(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<Json<Vec<GroupMoney>>, ApiError> {
    me.need(Area::Tolovlar, 1)?;
    let txn = s.db.begin().await?;
    students::find(&txn, &me, id).await?;
    let now = today();
    let enrolls = enroll::Entity::find()
        .filter(enroll::Column::StudentId.eq(id))
        .filter(enroll::Column::GroupId.in_subquery(groups::visible(&me)))
        .order_by_desc(enroll::Column::Id)
        .all(&txn)
        .await?;
    let balances = balances(&txn, Some(id)).await?;
    let charges = charge::Entity::find()
        .filter(charge::Column::StudentId.eq(id))
        .order_by_desc(charge::Column::Month)
        .all(&txn)
        .await?;
    let list = receipt::Entity::find()
        .filter(receipt::Column::StudentId.eq(id))
        .order_by_desc(receipt::Column::Day)
        .order_by_desc(receipt::Column::Id)
        .all(&txn)
        .await?;
    let mut receipts: BTreeMap<i64, Vec<ReceiptRow>> = BTreeMap::new();
    for r in receipt_rows(&txn, list).await? {
        receipts.entry(r.group_id).or_default().push(r);
    }
    let mut out: Vec<GroupMoney> = vec![];
    for e in &enrolls {
        let g = e.group_id;
        if out.iter().any(|x| x.group_id == g) {
            continue;
        }
        let b = balances.iter().find(|b| b.group_id == g);
        let own = || charges.iter().filter(|c| c.group_id == g);
        let left = b.map_or(0, Balance::left);
        out.push(GroupMoney {
            group_id: g,
            debt: b.map_or(0, Balance::debt),
            left,
            credit: b.map_or(0, Balance::credit),
            due: own().map(|c| c.due).filter(|d| left > 0 && *d >= now).min(),
            opening: enrolls
                .iter()
                .filter(|x| x.group_id == g)
                .map(|x| x.opening_debt)
                .sum(),
            charges: own()
                .map(|c| ChargeRow {
                    month: c.month,
                    price: c.price,
                    lessons: c.lessons,
                    of_lessons: c.of_lessons,
                    amount: c.amount,
                    discount: c.discount,
                    due: c.due,
                })
                .collect(),
            receipts: receipts.remove(&g).unwrap_or_default(),
        });
    }
    Ok(Json(out))
}

// --- qarzdorlar ---
#[derive(Deserialize, IntoParams)]
pub struct DebtFilter {
    pub group: Option<i64>,
    /// O'quvchi ismi
    pub q: Option<String>,
    pub page: Option<usize>,
}
#[derive(Serialize, ToSchema)]
pub struct Debtor {
    pub student_id: i64,
    pub name: String,
    pub archived: bool,
    pub group_id: i64,
    pub debt: i64,
    pub parent_name: String,
    /// Telefon ruxsati bo'lmasa bo'sh
    pub phone: Option<String>,
    pub parent_phone: Option<String>,
}
#[derive(Serialize, ToSchema)]
pub struct Debtors {
    /// Ko'p qarzi bor oldinda. O'quvchi ikki guruhdan qarz bo'lsa, ikki qator
    pub rows: Vec<Debtor>,
    pub pages: usize,
    pub people: usize,
    pub sum: i64,
}
/// Shu xodim ko'radigan qarzlar.
async fn my_debts(db: &DatabaseConnection, me: &Me) -> Result<Vec<Balance>, DbErr> {
    let mine: Vec<i64> = study_group::Entity::find()
        .select_only()
        .column(study_group::Column::Id)
        .filter(groups::scope(me))
        .into_tuple()
        .all(db)
        .await?;
    let mine: BTreeSet<i64> = mine.into_iter().collect();
    let mut all = balances(db, None).await?;
    all.retain(|b| b.debt() > 0 && mine.contains(&b.group_id));
    Ok(all)
}
/// ponytail: ro'yxat xotirada saralanadi, qarzdorlar minglab bo'lsa bazaga ko'chiring.
#[utoipa::path(get, path = "/api/debtors", params(DebtFilter), responses((status = 200, description = "Bajarildi", body = Debtors), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn debtors(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<DebtFilter>,
) -> Result<Json<Debtors>, ApiError> {
    me.need(Area::Tolovlar, 1)?;
    let all = my_debts(&s.db, &me).await?;
    let ids: BTreeSet<i64> = all.iter().map(|b| b.student_id).collect();
    let people = student::Entity::find()
        .filter(student::Column::Id.is_in(ids))
        .all(&s.db)
        .await?;
    let people: BTreeMap<i64, student::Model> = people.into_iter().map(|p| (p.id, p)).collect();
    let text = f.q.unwrap_or_default().trim().to_lowercase();
    let phones = me.can(Area::Telefon, 1);
    let mut rows: Vec<Debtor> = all
        .iter()
        .filter(|b| f.group.is_none_or(|g| g == b.group_id))
        .filter_map(|b| {
            let p = people.get(&b.student_id)?.clone();
            p.name.to_lowercase().contains(&text).then(|| Debtor {
                student_id: p.id,
                archived: p.archived_at.is_some(),
                name: p.name,
                group_id: b.group_id,
                debt: b.debt(),
                parent_name: p.parent_name,
                phone: p.phone.filter(|_| phones),
                parent_phone: p.parent_phone.filter(|_| phones),
            })
        })
        .collect();
    rows.sort_by_key(|r| (std::cmp::Reverse(r.debt), r.student_id, r.group_id));
    let page = PAGE as usize;
    Ok(Json(Debtors {
        pages: rows.len().div_ceil(page),
        people: rows
            .iter()
            .map(|r| r.student_id)
            .collect::<BTreeSet<_>>()
            .len(),
        sum: rows.iter().map(|r| r.debt).sum(),
        rows: rows
            .into_iter()
            .skip(f.page.unwrap_or(1).saturating_sub(1).saturating_mul(page))
            .take(page)
            .collect(),
    }))
}

// --- umumiy ko'rinish va sozlama ---
#[derive(Serialize, ToSchema)]
pub struct Money {
    /// Shu oy hisoblangani
    pub charged: i64,
    /// Shu oy tushgani, qaytarilgani ayrilgan
    pub income: i64,
    pub debt: i64,
    pub debtors: usize,
    /// Har oyning shu kunigacha to'lanadi
    pub due_day: u32,
}
#[utoipa::path(get, path = "/api/money", responses((status = 200, description = "Bajarildi", body = Money), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn overview(State(s): State<AppState>, me: Me) -> Result<Json<Money>, ApiError> {
    me.need(Area::Tolovlar, 1)?;
    let now = today();
    let debts = my_debts(&s.db, &me).await?;
    let amount = sea_orm::ExprTrait::sum(Expr::col(charge::Column::Amount));
    let charged: Option<Option<i64>> = charge::Entity::find()
        .select_only()
        .expr(sea_orm::ExprTrait::cast_as(amount, "bigint"))
        .filter(charge::Column::Month.eq(first(now)))
        .filter(charge::Column::GroupId.in_subquery(groups::visible(&me)))
        .into_tuple()
        .one(&s.db)
        .await?;
    let mine = in_month(now).add(receipt::Column::GroupId.in_subquery(groups::visible(&me)));
    Ok(Json(Money {
        charged: charged.flatten().unwrap_or(0),
        income: income(&s.db, mine).await?,
        debt: debts.iter().map(Balance::debt).sum(),
        debtors: debts
            .iter()
            .map(|b| b.student_id)
            .collect::<BTreeSet<_>>()
            .len(),
        due_day: due_day(&s.db).await?,
    }))
}
#[derive(Deserialize, ToSchema)]
pub struct DueForm {
    /// 1 dan 28 gacha
    pub due_day: u32,
}
/// Yozilgan hisoblarning muddati o'zgarmaydi.
#[utoipa::path(put, path = "/api/money", request_body = DueForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_due_day(
    State(s): State<AppState>,
    me: Me,
    Json(f): Json<DueForm>,
) -> Result<(), ApiError> {
    me.everywhere(Area::Sozlamalar, 2)?;
    me.need(Area::Tolovlar, 2)?;
    if !(1..=28).contains(&f.due_day) {
        return Err(ApiError::Invalid("1 dan 28 gacha kun tanlang"));
    }
    let txn = s.db.begin().await?;
    let old = due_day(&txn).await?.to_string();
    let new = f.due_day.to_string();
    let changes = diff([("Har oyning", &old, &new)]);
    if changes.is_empty() {
        return Ok(());
    }
    write(&txn, DUE_DAY, new).await?;
    audit::write(&txn, Some(&me), Kind::Edit, "To'lov kuni".into(), changes).await?;
    Ok(txn.commit().await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn day(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }
    #[test]
    fn share_of_a_month() {
        assert_eq!(share(300_000, 5, 12), 125_000);
        assert_eq!(share(300_500, 12, 12), 300_500); // to'liq oy yaxlitlanmaydi
        assert_eq!(share(250_000, 7, 13), 135_000); // 134 615
        assert_eq!(share(600, 11, 12), 600); // narxdan oshmaydi
        assert_eq!((share(300_000, 0, 12), share(300_000, 0, 0)), (0, 0));
    }
    #[test]
    fn lessons_come_from_the_permanent_plan() {
        let plan = |from: &str, days: &str| Plan {
            from: day(from),
            days: days.into(),
            start: "09:00".into(),
            end: "10:00".into(),
            room_id: 1,
        };
        let mut class = Class {
            id: 1,
            name: String::new(),
            branch_id: 1,
            teacher_id: 1,
            plans: vec![plan("2026-06-15", "135")],
        };
        let june = day("2026-06-01");
        // Guruh oy o'rtasida ochilgan, lekin oy to'liq sanaladi: 5 dushanba, 4 chorshanba, 4 juma.
        assert_eq!(lesson_days(&class, &[], june).len(), 13);
        class.plans.push(plan("2026-06-22", "2"));
        assert_eq!(lesson_days(&class, &[], june).len(), 9 + 2);
        let off = holiday::Model {
            id: 1,
            name: String::new(),
            from_day: day("2026-05-30"),
            to_day: day("2026-06-05"),
            archived_at: None,
        };
        assert_eq!(lesson_days(&class, &[off], june).len(), 6 + 2);
    }
}
