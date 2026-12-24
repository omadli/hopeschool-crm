//! Kassa: filialdagi naqd pul sanab yopiladi. Yopilgani o'zgarmaydi, xato keyingi yopishda farq bo'lib chiqadi.
//! Kun emas, oxirgi yopishdan keyin yozilgan to'lovlar hisoblanadi: orqa sana bilan yozilgani ham yo'qolmaydi.
use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, PaginatorTrait, QueryOrder, QuerySelect, entity::prelude::*,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind, PAGE},
    auth::{Area, Me},
    entity::{branch, expense, list_item, receipt, till_close},
    groups,
    panel::money,
    timetable::today,
};

#[derive(Serialize, ToSchema)]
pub struct Till {
    pub branch_id: i64,
    /// Oxirgi yopilishi
    pub last_id: Option<i64>,
    pub last_day: Option<NaiveDate>,
    /// O'shanda kassada qolgan pul
    pub opening: i64,
    pub income: i64,
    pub outgo: i64,
    /// Kassadan berilgan xarajat
    pub spent: i64,
    /// Hozir bo'lishi kerak. Kartaga to'langani naqd qaytarilsa, manfiy chiqishi mumkin
    pub must: i64,
}
pub(crate) async fn count<C: ConnectionTrait>(
    db: &C,
    branch_id: i64,
) -> Result<(Till, [i64; 2]), DbErr> {
    use sea_orm::ExprTrait;
    let last = till_close::Entity::find()
        .filter(till_close::Column::BranchId.eq(branch_id))
        .order_by_desc(till_close::Column::Id)
        .one(db)
        .await?;
    let from = last.as_ref().map_or(0, |c| c.receipt_upto);
    let cash = list_item::Entity::find()
        .select_only()
        .column(list_item::Column::Id)
        .filter(list_item::Column::List.eq("methods"))
        .filter(list_item::Column::Key.eq("cash"));
    // To'lovlar `groups::lock` ostida yoziladi, shuning uchun raqamlari tartib bilan ko'rinadi.
    let sums: Vec<(bool, Option<i64>, Option<i64>)> = receipt::Entity::find()
        .select_only()
        .column(receipt::Column::Back)
        .expr(ExprTrait::sum(Expr::col(receipt::Column::Amount)).cast_as("bigint"))
        .expr(ExprTrait::max(Expr::col(receipt::Column::Id)))
        .filter(receipt::Column::BranchId.eq(branch_id))
        .filter(receipt::Column::Id.gt(from))
        .filter(receipt::Column::MethodId.in_subquery(sea_orm::QueryTrait::into_query(cash)))
        .group_by(receipt::Column::Back)
        .into_tuple()
        .all(db)
        .await?;
    let sum = |back: bool| {
        let own = sums.iter().find(|x| x.0 == back);
        own.and_then(|x| x.1).unwrap_or(0)
    };
    let upto = sums.iter().filter_map(|x| x.2).max().unwrap_or(from);
    // Oxirgi qatordan emas, eng kattasidan: yangilash paytida eski nusxa yopgan bo'lsa, uning belgisi nol turadi.
    let seen: Option<Option<i64>> = till_close::Entity::find()
        .select_only()
        .expr(ExprTrait::max(Expr::col(till_close::Column::ExpenseUpto)))
        .filter(till_close::Column::BranchId.eq(branch_id))
        .into_tuple()
        .one(db)
        .await?;
    let from = seen.flatten().unwrap_or(0);
    let costs: Vec<(i64, i64, Option<i64>)> = expense::Entity::find()
        .select_only()
        .columns([
            expense::Column::Id,
            expense::Column::Amount,
            expense::Column::ReversesId,
        ])
        .filter(expense::Column::BranchId.eq(branch_id))
        .filter(expense::Column::Cash.eq(true))
        .filter(expense::Column::Id.gt(from))
        .into_tuple()
        .all(db)
        .await?;
    // Bekor qilingani kassaga qaytadi.
    let spent = costs
        .iter()
        .map(|x| if x.2.is_some() { -x.1 } else { x.1 })
        .sum::<i64>();
    let expense_upto = costs.iter().map(|x| x.0).max().unwrap_or(from);
    let opening = last.as_ref().map_or(0, |c| c.counted - c.handed);
    let (income, outgo) = (sum(false), sum(true));
    let till = Till {
        branch_id,
        last_id: last.as_ref().map(|c| c.id),
        last_day: last.map(|c| c.day),
        opening,
        income,
        outgo,
        spent,
        must: opening + income - outgo - spent,
    };
    Ok((till, [upto, expense_upto]))
}

#[utoipa::path(get, path = "/api/tills", responses((status = 200, description = "Bajarildi", body = [Till]), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn tills(State(s): State<AppState>, me: Me) -> Result<Json<Vec<Till>>, ApiError> {
    me.need(Area::Kassa, 1)?;
    let mut list = branch::Entity::find().order_by_asc(branch::Column::Id);
    if let Some(b) = me.branch_id {
        list = list.filter(branch::Column::Id.eq(b));
    }
    let mut rows = vec![];
    // ponytail: har filialga ikki so'rov. Filiallar o'nlab bo'lsa, bitta so'rovga yig'iladi.
    for b in list.all(&s.db).await? {
        let (till, _) = count(&s.db, b.id).await?;
        // Arxivlangan filialda pul qolgan bo'lsa, u ham ko'rinadi.
        if b.archived_at.is_none() || till.must != 0 {
            rows.push(till);
        }
    }
    Ok(Json(rows))
}

#[derive(Deserialize, ToSchema)]
pub struct CloseForm {
    /// Ekranda ko'ringan `last_id` va `must`: shu orada o'zgargan bo'lsa, yopilmaydi
    pub last_id: Option<i64>,
    pub must: i64,
    pub counted: i64,
    /// Rahbarga topshirilgani
    pub handed: i64,
    /// Farq bo'lsa majburiy
    pub note: String,
}
#[utoipa::path(post, path = "/api/tills/{branch_id}/close", params(("branch_id" = i64, Path)), request_body = CloseForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn close_till(
    State(s): State<AppState>,
    me: Me,
    Path(branch_id): Path<i64>,
    Json(f): Json<CloseForm>,
) -> Result<(), ApiError> {
    me.need(Area::Kassa, 2)?;
    if me.branch_id.is_some_and(|b| b != branch_id) {
        return Err(ApiError::NotFound);
    }
    if !(0..=10_000_000_000).contains(&f.counted) {
        return Err(ApiError::Invalid("Pulni sanab, summani yozing"));
    }
    if !(0..=f.counted).contains(&f.handed) {
        return Err(ApiError::Invalid("Sanalgan puldan ko'p topshirilmaydi"));
    }
    let note = f.note.trim().to_owned();
    if note.chars().count() > 300 {
        return Err(ApiError::Invalid("Matn juda uzun"));
    }
    let txn = groups::lock(&s.db).await?;
    let place = branch::Entity::find_by_id(branch_id).one(&txn).await?;
    let place = place.ok_or(ApiError::NotFound)?;
    let (till, [receipt_upto, expense_upto]) = count(&txn, branch_id).await?;
    if (till.last_id, till.must) != (f.last_id, f.must) {
        return Err(ApiError::Conflict(
            "Shu orada kassa o'zgardi, yangi summani ko'ring",
        ));
    }
    let diff = f.counted - till.must;
    if diff != 0 && note.is_empty() {
        return Err(ApiError::Invalid("Farq sababini yozing"));
    }
    let mut changes = vec![format!("Sanaldi: {} so'm", money(f.counted))];
    if diff != 0 {
        let word = if diff < 0 {
            "Kam chiqdi"
        } else {
            "Ortiqcha chiqdi"
        };
        changes.push(format!("{word}: {} so'm", money(diff.abs())));
    }
    if f.handed > 0 {
        changes.push(format!("Rahbarga topshirildi: {} so'm", money(f.handed)));
    }
    if !note.is_empty() {
        changes.push(format!("Izoh: {note}"));
    }
    till_close::Entity::insert(till_close::ActiveModel {
        branch_id: Set(branch_id),
        day: Set(today()),
        opening: Set(till.opening),
        income: Set(till.income),
        outgo: Set(till.outgo),
        spent: Set(till.spent),
        counted: Set(f.counted),
        handed: Set(f.handed),
        diff: Set(diff),
        note: Set(note),
        receipt_upto: Set(receipt_upto),
        expense_upto: Set(expense_upto),
        staff_id: Set(me.staff_id),
        who: Set(me.name.clone()),
        at: Set(Utc::now()),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    let what = format!("Kassa yopildi: {}", place.name);
    audit::write(&txn, Some(&me), Kind::Add, what, changes).await?;
    Ok(txn.commit().await?)
}

#[derive(Deserialize, IntoParams)]
pub struct CloseFilter {
    pub branch: Option<i64>,
    /// Faqat farq chiqqanlari
    pub wrong: Option<bool>,
    pub page: Option<u64>,
}
#[derive(Serialize, ToSchema)]
pub struct CloseRow {
    pub id: i64,
    pub branch_id: i64,
    pub day: NaiveDate,
    pub opening: i64,
    pub income: i64,
    pub outgo: i64,
    pub spent: i64,
    pub counted: i64,
    pub handed: i64,
    /// Sanalgani bo'lishi keragidan qancha farq qilgan
    pub diff: i64,
    pub note: String,
    pub who: String,
    pub at: DateTime<Utc>,
}
#[derive(Serialize, ToSchema)]
pub struct ClosePage {
    pub rows: Vec<CloseRow>,
    pub total: u64,
    pub pages: u64,
}
#[utoipa::path(get, path = "/api/till-closes", params(CloseFilter), responses((status = 200, description = "Bajarildi", body = ClosePage), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn till_closes(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<CloseFilter>,
) -> Result<Json<ClosePage>, ApiError> {
    me.need(Area::Kassa, 1)?;
    let mut only = Condition::all();
    for b in [me.branch_id, f.branch].into_iter().flatten() {
        only = only.add(till_close::Column::BranchId.eq(b));
    }
    if f.wrong == Some(true) {
        only = only.add(till_close::Column::Diff.ne(0));
    }
    let list = till_close::Entity::find()
        .filter(only)
        .order_by_desc(till_close::Column::Id)
        .paginate(&s.db, PAGE);
    let total = list.num_items().await?;
    let rows = list
        .fetch_page(f.page.unwrap_or(1).saturating_sub(1))
        .await?;
    let row = |c: till_close::Model| CloseRow {
        id: c.id,
        branch_id: c.branch_id,
        day: c.day,
        opening: c.opening,
        income: c.income,
        outgo: c.outgo,
        spent: c.spent,
        counted: c.counted,
        handed: c.handed,
        diff: c.diff,
        note: c.note,
        who: c.who,
        at: c.at,
    };
    Ok(Json(ClosePage {
        rows: rows.into_iter().map(row).collect(),
        total,
        pages: total.div_ceil(PAGE),
    }))
}
