//! Chegirma va muzlatish. Ikkalasi ham pulni o'zi hisoblamaydi: `money::settle` ularni o'qiydi.
use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{Days, Months, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, PaginatorTrait, QueryOrder, QuerySelect, QueryTrait,
    entity::prelude::*, sea_query::SelectStatement,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind, PAGE, has},
    auth::{Area, Me},
    entity::{charge, discount, enroll, list_item, mark, mark::Came, pause, student},
    groups,
    money::{Settle, first, pair, settle},
    panel::money,
    students::{self, find_enroll},
    timetable::{day_text, month_text, today},
};

/// Sozlamadagi tur yoki sabab: arxivlangani yangisiga tanlanmaydi.
async fn kind_name<C: ConnectionTrait>(db: &C, list: &str, id: i64) -> Result<String, ApiError> {
    let item = list_item::Entity::find_by_id(id)
        .filter(list_item::Column::List.eq(list))
        .filter(list_item::Column::ArchivedAt.is_null())
        .one(db)
        .await?;
    let item = item.ok_or(ApiError::Invalid("Ro'yxatdan tanlang"))?;
    Ok(item.name)
}

// --- chegirma ---
impl discount::Model {
    /// To'liq oy narxidan necha so'm kamayadi: foizi 1 000 so'mgacha yaxlit, narxdan oshmaydi.
    pub fn cut(&self, price: i64) -> i64 {
        // 100% yaxlitlanmaydi: 333 333 so'mlik guruhda 333 so'm qarz qolib ketmasin.
        let cut = if self.percent && self.value == 100 {
            price
        } else if self.percent {
            (price * self.value + 50_000) / 100_000 * 1000
        } else {
            self.value
        };
        cut.min(price)
    }
    fn size(&self) -> String {
        if self.percent {
            format!("{}%", self.value)
        } else {
            format!("{} so'm", money(self.value))
        }
    }
    fn span(&self) -> String {
        let from = month_text(self.from_month);
        match self.to_month {
            None => format!("{from}dan, doimiy"),
            Some(to) if to == self.from_month => from,
            Some(to) => format!("{from} – {}", month_text(to)),
        }
    }
}
/// Shu oyda amal qiladigani.
pub fn in_force(month: NaiveDate) -> Condition {
    let open = Condition::any()
        .add(discount::Column::ToMonth.is_null())
        .add(discount::Column::ToMonth.gte(month));
    Condition::all()
        .add(discount::Column::ArchivedAt.is_null())
        .add(discount::Column::FromMonth.lte(month))
        .add(open)
}

#[derive(Deserialize, ToSchema)]
pub struct DiscountForm {
    pub student_id: i64,
    pub group_id: i64,
    /// Sozlamadagi chegirma turi
    pub kind_id: i64,
    /// Foizda. Yo'q bo'lsa, `value` so'mda
    pub percent: bool,
    pub value: i64,
    /// Joriy oydan boshlab
    pub from: NaiveDate,
    /// Oxirgi oyi. Bo'sh: doimiy
    pub to: Option<NaiveDate>,
    pub note: String,
}
#[utoipa::path(post, path = "/api/discounts", request_body = DiscountForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 403, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_discount(
    State(s): State<AppState>,
    me: Me,
    Json(f): Json<DiscountForm>,
) -> Result<Json<i64>, ApiError> {
    me.need(Area::Chegirma, 1)?;
    let now = first(today());
    let (from, to) = (first(f.from), f.to.map(first));
    if from < now || from > now + Months::new(12) || to.is_some_and(|t| t < from) {
        return Err(ApiError::Invalid("Oylarni to'g'ri tanlang"));
    }
    let most = if f.percent { 100 } else { 100_000_000 };
    if !(1..=most).contains(&f.value) {
        return Err(ApiError::Invalid("Miqdorini yozing"));
    }
    if f.note.chars().count() > 300 {
        return Err(ApiError::Invalid("Matn juda uzun"));
    }
    let txn = groups::lock(&s.db).await?;
    let person = students::find(&txn, &me, f.student_id).await?;
    let group = groups::find(&txn, &me, f.group_id).await?;
    let kind = kind_name(&txn, "discounts", f.kind_id).await?;
    let open = enroll::Entity::find()
        .filter(pair(f.student_id, f.group_id))
        .filter(enroll::Column::ToDay.is_null());
    if open.count(&txn).await? == 0 {
        return Err(ApiError::Conflict("O'quvchi bu guruhda o'qimayapti"));
    }
    if !f.percent && f.value > group.price {
        return Err(ApiError::Refused(format!(
            "Guruh narxidan oshmasin: {} so'm",
            money(group.price)
        )));
    }
    let mut clash = discount::Entity::find()
        .filter(discount::Column::StudentId.eq(f.student_id))
        .filter(discount::Column::GroupId.eq(f.group_id))
        .filter(discount::Column::ArchivedAt.is_null())
        .filter(
            Condition::any()
                .add(discount::Column::ToMonth.is_null())
                .add(discount::Column::ToMonth.gte(from)),
        );
    if let Some(to) = to {
        clash = clash.filter(discount::Column::FromMonth.lte(to));
    }
    if let Some(old) = clash.one(&txn).await? {
        return Err(ApiError::Refused(format!(
            "Bu oylarda chegirma bor: {}, {}",
            old.size(),
            old.span()
        )));
    }
    let note = f.note.trim().to_owned();
    let row = discount::ActiveModel {
        student_id: Set(f.student_id),
        group_id: Set(f.group_id),
        kind_id: Set(f.kind_id),
        percent: Set(f.percent),
        value: Set(f.value),
        from_month: Set(from),
        to_month: Set(to),
        note: Set(note.clone()),
        who: Set(me.name.clone()),
        at: Set(Utc::now()),
        ..Default::default()
    };
    let row = row.insert(&txn).await?;
    settle(&txn, pair(f.student_id, f.group_id), Settle::Again).await?;
    let mut changes = vec![
        format!("{}, {kind}, «{}»", row.size(), group.name),
        row.span(),
    ];
    if !note.is_empty() {
        changes.push(format!("Izoh: {note}"));
    }
    let what = format!("Chegirma: {}", person.name);
    audit::write(&txn, Some(&me), Kind::Add, what, changes).await?;
    txn.commit().await?;
    Ok(Json(row.id))
}

#[derive(Deserialize, ToSchema)]
pub struct StopForm {
    /// Xato berilgan: joriy oydan ham olinadi. Aks holda joriy oy oxirgisi bo'ladi
    pub mistake: bool,
}
/// O'tgan oylar hech qachon qayta hisoblanmaydi.
#[utoipa::path(post, path = "/api/discounts/{id}/stop", params(("id" = i64, Path)), request_body = StopForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn stop_discount(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<StopForm>,
) -> Result<(), ApiError> {
    me.need(Area::Chegirma, 1)?;
    if f.mistake {
        me.need(Area::Arxiv, 1)?;
    }
    let now = first(today());
    let txn = groups::lock(&s.db).await?;
    let d = discount::Entity::find_by_id(id)
        .filter(discount::Column::GroupId.in_subquery(groups::visible(&me)))
        .filter(discount::Column::ArchivedAt.is_null())
        .one(&txn)
        .await?
        .ok_or(ApiError::NotFound)?;
    if d.to_month.is_some_and(|t| t < now) {
        return Err(ApiError::Conflict("Chegirma muddati tugagan"));
    }
    if !f.mistake && (d.from_month > now || d.to_month == Some(now)) {
        return Err(ApiError::Conflict(
            "Bu chegirma shu oyda tugaydi yoki hali boshlanmagan",
        ));
    }
    let person = student::Entity::find_by_id(d.student_id).one(&txn).await?;
    let person = person.ok_or(ApiError::NotFound)?;
    let (size, of) = (d.size(), pair(d.student_id, d.group_id));
    let mut row: discount::ActiveModel = d.into();
    let (kind, change) = if f.mistake {
        row.archived_at = Set(Some(Utc::now()));
        (Kind::Archive, format!("{size}, xato berilgan"))
    } else {
        row.to_month = Set(Some(now));
        (
            Kind::Edit,
            format!("{size}, oxirgi oyi {}", month_text(now)),
        )
    };
    row.update(&txn).await?;
    settle(&txn, of, Settle::Again).await?;
    let what = format!("Chegirma to'xtatildi: {}", person.name);
    audit::write(&txn, Some(&me), kind, what, vec![change]).await?;
    Ok(txn.commit().await?)
}

#[derive(Deserialize, IntoParams)]
pub struct DiscountFilter {
    pub student: Option<i64>,
    pub group: Option<i64>,
    pub kind: Option<i64>,
    /// true: tugagani. false: amaldagi va kelgusi
    pub over: Option<bool>,
    /// O'quvchi ismi
    pub q: Option<String>,
    pub page: Option<u64>,
}
#[derive(Serialize, ToSchema)]
pub struct DiscountRow {
    pub id: i64,
    pub student_id: i64,
    pub name: String,
    pub group_id: i64,
    pub kind_id: i64,
    pub percent: bool,
    pub value: i64,
    pub from: NaiveDate,
    pub to: Option<NaiveDate>,
    pub note: String,
    pub who: String,
}
#[derive(Serialize, ToSchema)]
pub struct Discounts {
    pub rows: Vec<DiscountRow>,
    pub total: u64,
    pub pages: u64,
    /// Shu oy chegirma tufayli kam olinadigan pul, filtrga bog'liq emas
    pub sum: i64,
}
#[utoipa::path(get, path = "/api/discounts", params(DiscountFilter), responses((status = 200, description = "Bajarildi", body = Discounts), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn discounts(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<DiscountFilter>,
) -> Result<Json<Discounts>, ApiError> {
    me.need(Area::Tolovlar, 1)?;
    let now = first(today());
    let mut only = Condition::all()
        .add(discount::Column::ArchivedAt.is_null())
        .add(discount::Column::GroupId.in_subquery(groups::visible(&me)))
        .add_option(f.student.map(|x| discount::Column::StudentId.eq(x)))
        .add_option(f.group.map(|x| discount::Column::GroupId.eq(x)))
        .add_option(f.kind.map(|x| discount::Column::KindId.eq(x)));
    if let Some(over) = f.over {
        let past = Condition::all().add(discount::Column::ToMonth.lt(now));
        let live = Condition::any()
            .add(discount::Column::ToMonth.is_null())
            .add(discount::Column::ToMonth.gte(now));
        only = only.add(if over { past } else { live });
    }
    if let Some(text) = f.q.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        let who = student::Entity::find()
            .select_only()
            .column(student::Column::Id)
            .filter(has(student::Column::Name, text));
        only = only.add(discount::Column::StudentId.in_subquery(who.into_query()));
    }
    let list = discount::Entity::find()
        .filter(only)
        .order_by_desc(discount::Column::Id)
        .paginate(&s.db, PAGE);
    let total = list.num_items().await?;
    let rows = list.fetch_page(audit::nth(f.page)).await?;
    let names = student::Entity::find()
        .filter(student::Column::Id.is_in(rows.iter().map(|d| d.student_id)))
        .all(&s.db)
        .await?;
    let names: BTreeMap<i64, String> = names.into_iter().map(|p| (p.id, p.name)).collect();
    let amount = sea_orm::ExprTrait::sum(Expr::col(charge::Column::Discount));
    let sum: Option<Option<i64>> = charge::Entity::find()
        .select_only()
        .expr(sea_orm::ExprTrait::cast_as(amount, "bigint"))
        .filter(charge::Column::Month.eq(now))
        .filter(charge::Column::GroupId.in_subquery(groups::visible(&me)))
        .into_tuple()
        .one(&s.db)
        .await?;
    Ok(Json(Discounts {
        rows: rows
            .into_iter()
            .map(|d| DiscountRow {
                id: d.id,
                student_id: d.student_id,
                name: names.get(&d.student_id).cloned().unwrap_or_default(),
                group_id: d.group_id,
                kind_id: d.kind_id,
                percent: d.percent,
                value: d.value,
                from: d.from_month,
                to: d.to_month,
                note: d.note,
                who: d.who,
            })
            .collect(),
        total,
        pages: total.div_ceil(PAGE),
        sum: sum.flatten().unwrap_or(0),
    }))
}

// --- muzlatish ---
/// Shu kuni muzlatilgan o'qishlar, ichki so'rov uchun.
pub fn frozen(day: NaiveDate) -> SelectStatement {
    pause::Entity::find()
        .select_only()
        .column(pause::Column::EnrollId)
        .filter(pause::Column::FromDay.lte(day))
        .filter(pause::Column::ToDay.gte(day))
        .into_query()
}
#[derive(Clone, Serialize, ToSchema)]
pub struct Pause {
    pub id: i64,
    pub from: NaiveDate,
    /// Oxirgi kuni
    pub to: NaiveDate,
    pub kind_id: i64,
}
impl From<pause::Model> for Pause {
    fn from(p: pause::Model) -> Self {
        Self {
            id: p.id,
            from: p.from_day,
            to: p.to_day,
            kind_id: p.kind_id,
        }
    }
}
/// Hozirgi yoki eng yaqin kelgusi muzlatish, o'qish bo'yicha.
/// ponytail: tugamaganlarining hammasi o'qiladi, ular doim oz.
pub async fn pauses<C: ConnectionTrait>(db: &C) -> Result<BTreeMap<i64, Pause>, DbErr> {
    let rows = pause::Entity::find()
        .filter(pause::Column::ToDay.gte(today()))
        .order_by_desc(pause::Column::FromDay)
        .all(db)
        .await?;
    Ok(rows.into_iter().map(|p| (p.enroll_id, p.into())).collect())
}

#[derive(Deserialize, ToSchema)]
pub struct PauseForm {
    /// Joriy oy boshidan ilgari bo'lmaydi: o'tgan oy hisobi yopilgan
    pub from: NaiveDate,
    /// Oxirgi kuni
    pub to: NaiveDate,
    /// Sozlamadagi sabab
    pub kind_id: i64,
}
#[utoipa::path(post, path = "/api/enrolls/{id}/pause", params(("id" = i64, Path)), request_body = PauseForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_pause(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<PauseForm>,
) -> Result<(), ApiError> {
    me.need(Area::Muzlat, 1)?;
    let now = today();
    if f.from < first(now) || f.from > now + Days::new(183) || f.to < f.from || f.to < now {
        return Err(ApiError::Invalid("Kunlarni to'g'ri tanlang"));
    }
    if f.to > f.from + Days::new(183) {
        return Err(ApiError::Invalid("Ko'pi bilan yarim yilga muzlatiladi"));
    }
    let txn = groups::lock(&s.db).await?;
    let (e, person, g) = find_enroll(&txn, &me, id).await?;
    if e.to_day.is_some() || e.trial {
        return Err(ApiError::Conflict("Faqat o'qiyotgan o'quvchi muzlatiladi"));
    }
    if f.from < e.from_day {
        return Err(ApiError::Refused(format!(
            "O'quvchi guruhga {} kuni qo'shilgan",
            day_text(e.from_day)
        )));
    }
    let kind = kind_name(&txn, "pauses", f.kind_id).await?;
    let clash = pause::Entity::find()
        .filter(pause::Column::EnrollId.eq(id))
        .filter(pause::Column::FromDay.lte(f.to))
        .filter(pause::Column::ToDay.gte(f.from));
    if let Some(p) = clash.one(&txn).await? {
        return Err(ApiError::Refused(format!(
            "Bu kunlar muzlatilgan: {} – {}",
            day_text(p.from_day),
            day_text(p.to_day)
        )));
    }
    let came = mark::Entity::find()
        .filter(mark::Column::EnrollId.eq(id))
        .filter(mark::Column::Day.between(f.from, f.to))
        .filter(mark::Column::Came.is_in([Came::Keldi, Came::Kechikdi]))
        .order_by_desc(mark::Column::Day);
    if let Some(m) = came.one(&txn).await? {
        return Err(ApiError::Refused(format!(
            "{} kuni darsga kelgan, undan keyingi kunni tanlang",
            day_text(m.day)
        )));
    }
    // Muzlatishdan oldin qo'yilgan "kelmadi" olinadi: bu kunlarda davomat yo'q, keyin tuzatib ham bo'lmaydi.
    let gone = mark::Entity::update_many()
        .col_expr(mark::Column::Came, Expr::value(None::<Came>))
        .col_expr(mark::Column::Reason, Expr::value(""))
        .filter(mark::Column::EnrollId.eq(id))
        .filter(mark::Column::Day.between(f.from, f.to))
        .filter(mark::Column::Came.eq(Came::Kelmadi))
        .exec(&txn)
        .await?
        .rows_affected;
    pause::Entity::insert(pause::ActiveModel {
        enroll_id: Set(id),
        kind_id: Set(f.kind_id),
        from_day: Set(f.from),
        to_day: Set(f.to),
        who: Set(me.name.clone()),
        at: Set(Utc::now()),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    settle(&txn, pair(person.id, g.id), Settle::Again).await?;
    let mut changes = vec![format!(
        "«{}», {} – {}, sababi: {kind}",
        g.name,
        day_text(f.from),
        day_text(f.to)
    )];
    if gone > 0 {
        changes.push(format!("{gone} ta «kelmadi» belgisi olindi"));
    }
    let what = format!("O'qishi muzlatildi: {}", person.name);
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}

/// Bugundan yana o'qiydi: o'tgan kunlari muzlatilganicha qoladi.
#[utoipa::path(post, path = "/api/pauses/{id}/end", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn end_pause(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    me.need(Area::Muzlat, 1)?;
    let now = today();
    let txn = groups::lock(&s.db).await?;
    let p = pause::Entity::find_by_id(id).one(&txn).await?;
    let p = p.ok_or(ApiError::NotFound)?;
    let (_, person, g) = find_enroll(&txn, &me, p.enroll_id).await?;
    if p.to_day < now {
        return Err(ApiError::Conflict("Muzlatish muddati tugagan"));
    }
    let change = format!(
        "«{}», {} – {} edi",
        g.name,
        day_text(p.from_day),
        day_text(p.to_day)
    );
    if p.from_day >= now {
        // Birorta kuni ham o'tmagan, izi tarixda qoladi.
        pause::Entity::delete_by_id(id).exec(&txn).await?;
    } else {
        let mut row: pause::ActiveModel = p.into();
        row.to_day = Set(now - Days::new(1));
        row.update(&txn).await?;
    }
    settle(&txn, pair(person.id, g.id), Settle::Again).await?;
    let what = format!("Muzlatish tugatildi: {}", person.name);
    audit::write(&txn, Some(&me), Kind::Edit, what, vec![change]).await?;
    Ok(txn.commit().await?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_discount_never_exceeds_the_price() {
        let mut d = discount::Model {
            id: 1,
            student_id: 1,
            group_id: 1,
            kind_id: 1,
            percent: true,
            value: 15,
            from_month: "2026-12-01".parse().unwrap(),
            to_month: None,
            note: String::new(),
            who: String::new(),
            at: Utc::now(),
            archived_at: None,
        };
        assert_eq!(d.cut(250_000), 38_000); // 37 500
        d.value = 100;
        assert_eq!(d.cut(250_500), 250_500);
        (d.percent, d.value) = (false, 400_000);
        assert_eq!(d.cut(250_000), 250_000);
        assert_eq!(d.span(), "dekabr 2026dan, doimiy");
    }
}
