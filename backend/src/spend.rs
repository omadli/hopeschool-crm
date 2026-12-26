//! Xarajatlar va oylik kirim-chiqim. Yozuv o'chmaydi: bekor qilinsa, bugungi sana bilan teskarisi yoziladi.
use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Days, Months, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::{NotSet, Set},
    Condition, PaginatorTrait, QueryOrder, QuerySelect,
    entity::prelude::*,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind, PAGE, has},
    auth::{Area, Me},
    clean,
    entity::{branch, expense, list_item, receipt, staff},
    groups,
    money::first,
    panel::money,
    timetable::{day_text, month_text, today},
};

/// Maosh faqat uni ko'rish huquqi borga chiqadi.
fn open_kinds(me: &Me) -> Condition {
    let hidden = (!me.can(Area::Maosh, 1)).then(|| expense::Column::PaidTo.is_null());
    Condition::all().add_option(hidden)
}
/// Filial xodimi faqat o'z filialinikini, qolganlar hammasini va umumiyni ko'radi.
fn seen(me: &Me, branch: Option<i64>) -> Condition {
    [me.branch_id, branch]
        .into_iter()
        .flatten()
        .fold(open_kinds(me), |c, b| {
            c.add(expense::Column::BranchId.eq(b))
        })
}
/// Kassir kassadan berilganini yozadi va ko'radi. Maosh, kartadan to'langani va foyda unga ochilmaydi.
fn cashier(me: &Me, level: u8) -> Result<bool, ApiError> {
    if me.can(Area::Moliya, level) {
        return Ok(false);
    }
    me.need(Area::Kassa, level)?;
    Ok(true)
}
/// Bekor qilingani ayiriladi: (kun, tur) bo'yicha yig'indi.
async fn sums<C: ConnectionTrait>(
    db: &C,
    only: Condition,
) -> Result<Vec<(NaiveDate, i64, i64)>, DbErr> {
    use sea_orm::ExprTrait;
    let minus = Expr::val(0i64).sub(Expr::col(expense::Column::Amount));
    let net = Expr::case(expense::Column::ReversesId.is_not_null(), minus)
        .finally(Expr::col(expense::Column::Amount));
    expense::Entity::find()
        .select_only()
        .column(expense::Column::Day)
        .column(expense::Column::KindId)
        .expr(ExprTrait::sum(Expr::expr(net)).cast_as("bigint"))
        .filter(only)
        .group_by(expense::Column::Day)
        .group_by(expense::Column::KindId)
        .into_tuple()
        .all(db)
        .await
}

#[derive(Deserialize, ToSchema)]
pub struct ExpenseForm {
    pub kind_id: i64,
    pub amount: i64,
    /// Bo'sh: umumiy, hech qaysi filialniki emas
    pub branch_id: Option<i64>,
    /// Shu filial kassasidan naqd berilgan
    pub cash: bool,
    pub day: NaiveDate,
    pub note: String,
    /// Tugma ikki marta bosilsa ham bitta yozuv
    pub key: String,
}
#[utoipa::path(post, path = "/api/expenses", request_body = ExpenseForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 403, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_expense(
    State(s): State<AppState>,
    me: Me,
    Json(f): Json<ExpenseForm>,
) -> Result<Json<i64>, ApiError> {
    write(&s.db, &me, f, None).await
}
/// `wage`: maosh bo'lsa, kimga va qaysi oy uchun.
pub(crate) async fn write(
    db: &DatabaseConnection,
    me: &Me,
    f: ExpenseForm,
    wage: Option<(&staff::Model, NaiveDate)>,
) -> Result<Json<i64>, ApiError> {
    if cashier(me, 2)? && !f.cash {
        return Err(ApiError::Forbidden);
    }
    if me.branch_id.is_some() && me.branch_id != f.branch_id {
        return Err(ApiError::Forbidden);
    }
    if f.cash && f.branch_id.is_none() {
        return Err(ApiError::Invalid("Qaysi filial kassasidan ekanini tanlang"));
    }
    if !(1..=1_000_000_000).contains(&f.amount) {
        return Err(ApiError::Invalid("Summani yozing"));
    }
    let now = today();
    if f.day > now || f.day < now - Days::new(31) {
        return Err(ApiError::Invalid("Sana oxirgi 31 kun ichida bo'lsin"));
    }
    if !(8..=64).contains(&f.key.len()) {
        return Err(ApiError::Invalid("Sahifani yangilang"));
    }
    let note = f.note.trim().to_owned();
    if note.chars().count() > 300 {
        return Err(ApiError::Invalid("Matn juda uzun"));
    }
    let (paid_to, paid_month) = (wage.map(|w| w.0.id), wage.map(|w| w.1));
    let txn = groups::lock(db).await?;
    let old = expense::Entity::find()
        .filter(expense::Column::Key.eq(&f.key))
        .one(&txn)
        .await?;
    if let Some(x) = old {
        let same = (x.kind_id, x.amount, x.branch_id, x.cash)
            == (f.kind_id, f.amount, f.branch_id, f.cash)
            && (x.paid_to, x.paid_month) == (paid_to, paid_month);
        return same.then_some(Json(x.id)).ok_or(ApiError::Conflict(
            "Bu xarajat yozilgan, sahifani yangilang",
        ));
    }
    let kind = list_item::Entity::find_by_id(f.kind_id)
        .filter(list_item::Column::List.eq("costs"))
        .filter(list_item::Column::ArchivedAt.is_null())
        .one(&txn)
        .await?
        .ok_or(ApiError::Invalid("Xarajat turini tanlang"))?;
    // Kimga berilgani bog'lanmasa, o'qituvchining hisobidan ayirib bo'lmaydi.
    if (kind.key.as_deref() == Some("salary")) != wage.is_some() {
        return Err(ApiError::Invalid("Maosh bu yerdan yozilmaydi"));
    }
    let place = match f.branch_id {
        Some(b) => {
            let b = branch::Entity::find_by_id(b)
                .filter(branch::Column::ArchivedAt.is_null())
                .one(&txn)
                .await?;
            b.ok_or(ApiError::Invalid("Filialni tanlang"))?.name
        }
        None => "Umumiy".into(),
    };
    let from = if f.cash {
        "kassadan"
    } else {
        "karta yoki hisobdan"
    };
    let mut changes = vec![format!("{} so'm, {from}, {place}", money(f.amount))];
    if let Some(m) = paid_month {
        changes.push(format!("Oy: {}", month_text(m)));
    }
    if f.day != now {
        changes.push(format!("Sanasi: {}", day_text(f.day)));
    }
    if !note.is_empty() {
        changes.push(format!("Izoh: {note}"));
    }
    let done = expense::Entity::insert(expense::ActiveModel {
        branch_id: Set(f.branch_id),
        kind_id: Set(f.kind_id),
        amount: Set(f.amount),
        cash: Set(f.cash),
        day: Set(f.day),
        note: Set(note),
        paid_to: Set(paid_to),
        paid_month: Set(paid_month),
        reverses_id: Set(None),
        key: Set(f.key),
        staff_id: Set(me.staff_id),
        who: Set(me.name.clone()),
        at: Set(Utc::now()),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    let what = match wage {
        Some((person, _)) => format!("Maosh berildi: {}", person.name),
        None => format!("Xarajat: {}", kind.name),
    };
    audit::write(&txn, Some(me), Kind::Add, what, changes).await?;
    txn.commit().await?;
    Ok(Json(done.last_insert_id))
}

#[utoipa::path(post, path = "/api/expenses/{id}/cancel", params(("id" = i64, Path)), request_body = crate::money::CancelForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn cancel_expense(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<crate::money::CancelForm>,
) -> Result<(), ApiError> {
    me.need(Area::Moliya, 2)?;
    me.need(Area::Arxiv, 1)?;
    let reason = clean(&f.reason, 300, "Sababini yozing")?;
    let txn = groups::lock(&s.db).await?;
    let x = expense::Entity::find_by_id(id)
        .filter(seen(&me, None))
        .one(&txn)
        .await?
        .ok_or(ApiError::NotFound)?;
    // O'z maoshini olganini xodimning o'zi yo'qqa chiqara olmaydi.
    if x.paid_to == Some(me.staff_id) && !me.is_owner() {
        return Err(ApiError::Forbidden);
    }
    let again = expense::Entity::find().filter(expense::Column::ReversesId.eq(id));
    if x.reverses_id.is_some() || again.count(&txn).await? > 0 {
        return Err(ApiError::Conflict("Bu xarajat bekor qilingan"));
    }
    let kind = list_item::Entity::find_by_id(x.kind_id).one(&txn).await?;
    let changes = vec![
        format!("{} so'm, {}", money(x.amount), day_text(x.day)),
        format!("Sababi: {reason}"),
    ];
    let person = match x.paid_to {
        Some(p) => staff::Entity::find_by_id(p).one(&txn).await?,
        None => None,
    };
    let mut row: expense::ActiveModel = x.into();
    row.id = NotSet;
    row.reverses_id = Set(Some(id));
    row.day = Set(today());
    row.note = Set(reason);
    row.key = Set(format!("bekor-{id}"));
    row.staff_id = Set(me.staff_id);
    row.who = Set(me.name.clone());
    row.at = Set(Utc::now());
    expense::Entity::insert(row).exec(&txn).await?;
    let name = kind.map(|k| k.name).unwrap_or_default();
    let what = match person {
        Some(p) => format!("Maosh bekor qilindi: {}", p.name),
        None => format!("Xarajat bekor qilindi: {name}"),
    };
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}

#[derive(Deserialize, IntoParams)]
pub struct ExpenseFilter {
    /// Oyning istalgan kuni
    pub month: Option<NaiveDate>,
    pub kind: Option<i64>,
    pub branch: Option<i64>,
    /// Izohdan
    pub q: Option<String>,
    pub page: Option<u64>,
}
#[derive(Serialize, ToSchema)]
pub struct ExpenseRow {
    pub id: i64,
    pub kind_id: i64,
    pub branch_id: Option<i64>,
    pub amount: i64,
    pub cash: bool,
    pub day: NaiveDate,
    pub note: String,
    /// Maosh bo'lsa: kimga va qaysi oy uchun
    pub person: Option<String>,
    pub paid_month: Option<NaiveDate>,
    pub who: String,
    /// Boshqa yozuvni bekor qiladi, summasi ayiriladi
    pub reversal: bool,
    /// Bekor qilingan
    pub cancelled: bool,
    pub at: DateTime<Utc>,
}
#[derive(Serialize, ToSchema)]
pub struct ExpensePage {
    pub rows: Vec<ExpenseRow>,
    pub total: u64,
    pub pages: u64,
    /// Filtrdagi hammasi, bekor qilingani ayirilgan
    pub sum: i64,
}
#[utoipa::path(get, path = "/api/expenses", params(ExpenseFilter), responses((status = 200, description = "Bajarildi", body = ExpensePage), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn expenses(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<ExpenseFilter>,
) -> Result<Json<ExpensePage>, ApiError> {
    let mut only = seen(&me, f.branch);
    if cashier(&me, 1)? {
        only = only
            .add(expense::Column::Cash.eq(true))
            .add(expense::Column::PaidTo.is_null());
    }
    if let Some(m) = f.month.map(first) {
        only = only
            .add(expense::Column::Day.gte(m))
            .add(expense::Column::Day.lt(m + Months::new(1)));
    }
    if let Some(k) = f.kind {
        only = only.add(expense::Column::KindId.eq(k));
    }
    if let Some(text) = f.q.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        only = only.add(has(expense::Column::Note, text));
    }
    let list = expense::Entity::find()
        .filter(only.clone())
        .order_by_desc(expense::Column::Day)
        .order_by_desc(expense::Column::Id)
        .paginate(&s.db, PAGE);
    let total = list.num_items().await?;
    let rows = list.fetch_page(audit::nth(f.page)).await?;
    let gone: BTreeSet<i64> = expense::Entity::find()
        .filter(expense::Column::ReversesId.is_in(rows.iter().map(|x| x.id)))
        .all(&s.db)
        .await?
        .into_iter()
        .filter_map(|x| x.reverses_id)
        .collect();
    let names: BTreeMap<i64, String> = staff::Entity::find()
        .filter(staff::Column::Id.is_in(rows.iter().filter_map(|x| x.paid_to)))
        .all(&s.db)
        .await?
        .into_iter()
        .map(|p| (p.id, p.name))
        .collect();
    let row = |x: expense::Model| ExpenseRow {
        cancelled: gone.contains(&x.id),
        id: x.id,
        kind_id: x.kind_id,
        branch_id: x.branch_id,
        amount: x.amount,
        cash: x.cash,
        day: x.day,
        person: x.paid_to.and_then(|p| names.get(&p).cloned()),
        paid_month: x.paid_month,
        note: x.note,
        who: x.who,
        reversal: x.reverses_id.is_some(),
        at: x.at,
    };
    Ok(Json(ExpensePage {
        rows: rows.into_iter().map(row).collect(),
        total,
        pages: total.div_ceil(PAGE),
        sum: sums(&s.db, only).await?.iter().map(|x| x.2).sum(),
    }))
}

#[derive(Deserialize, IntoParams)]
pub struct FinanceFilter {
    /// Oyning istalgan kuni. Bo'sh: joriy oy
    pub month: Option<NaiveDate>,
    pub branch: Option<i64>,
}
#[derive(Serialize, ToSchema)]
pub struct MonthMoney {
    pub month: NaiveDate,
    /// O'quvchilardan tushgani, qaytarilgani ayirilgan
    pub income: i64,
    pub spent: i64,
}
#[derive(Serialize, ToSchema)]
pub struct KindMoney {
    pub kind_id: i64,
    pub sum: i64,
}
#[derive(Serialize, ToSchema)]
pub struct Finance {
    /// Tanlangan oy va undan oldingi beshtasi, yangisi birinchi
    pub months: Vec<MonthMoney>,
    /// Tanlangan oyda nimaga ketgan, kattasi birinchi
    pub kinds: Vec<KindMoney>,
    /// Filial tanlanganda: o'sha oydagi umumiy xarajat, hisobga kirmagan
    pub shared: i64,
}
#[utoipa::path(get, path = "/api/finance", params(FinanceFilter), responses((status = 200, description = "Bajarildi", body = Finance), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn finance(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<FinanceFilter>,
) -> Result<Json<Finance>, ApiError> {
    me.need(Area::Moliya, 1)?;
    let month = first(f.month.unwrap_or_else(today));
    if month < today() - Months::new(240) || month > today() {
        return Err(ApiError::Invalid("Oyni tanlang"));
    }
    let (from, end) = (month - Months::new(5), month + Months::new(1));
    let mut months: BTreeMap<NaiveDate, MonthMoney> = (0..6)
        .map(|n| {
            let month = month - Months::new(n);
            (
                month,
                MonthMoney {
                    month,
                    income: 0,
                    spent: 0,
                },
            )
        })
        .collect();
    let mut paid = Condition::all()
        .add(receipt::Column::Day.gte(from))
        .add(receipt::Column::Day.lt(end));
    for b in [me.branch_id, f.branch].into_iter().flatten() {
        paid = paid.add(receipt::Column::BranchId.eq(b));
    }
    let paid: Vec<(NaiveDate, bool, i64)> = {
        use sea_orm::ExprTrait;
        receipt::Entity::find()
            .select_only()
            .column(receipt::Column::Day)
            .column(receipt::Column::Back)
            .expr(ExprTrait::sum(Expr::col(receipt::Column::Amount)).cast_as("bigint"))
            .filter(paid)
            .group_by(receipt::Column::Day)
            .group_by(receipt::Column::Back)
            .into_tuple()
            .all(&s.db)
            .await?
    };
    for (day, back, sum) in paid {
        if let Some(m) = months.get_mut(&first(day)) {
            m.income += if back { -sum } else { sum };
        }
    }
    let within = |c: Condition, from: NaiveDate| {
        c.add(expense::Column::Day.gte(from))
            .add(expense::Column::Day.lt(end))
    };
    let mut kinds: BTreeMap<i64, i64> = BTreeMap::new();
    for (day, kind, sum) in sums(&s.db, within(seen(&me, f.branch), from)).await? {
        if let Some(m) = months.get_mut(&first(day)) {
            m.spent += sum;
        }
        if first(day) == month {
            *kinds.entry(kind).or_default() += sum;
        }
    }
    let shared = if me.branch_id.is_none() && f.branch.is_some() {
        let common = open_kinds(&me).add(expense::Column::BranchId.is_null());
        let all = sums(&s.db, within(common, month)).await?;
        all.iter().map(|x| x.2).sum()
    } else {
        0
    };
    let mut kinds: Vec<KindMoney> = kinds
        .into_iter()
        .filter(|x| x.1 != 0)
        .map(|(kind_id, sum)| KindMoney { kind_id, sum })
        .collect();
    kinds.sort_by_key(|k| -k.sum);
    Ok(Json(Finance {
        months: months.into_values().rev().collect(),
        kinds,
        shared,
    }))
}
