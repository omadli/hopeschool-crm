//! Xodimlar maoshi. Oy yopilguncha hisob har safar yozuvlardan yig'iladi, yopilganda stavkasi bilan qotadi.
//! Berilgan pul oddiy xarajat (`expense`), faqat kimga va qaysi oy uchunligi yoziladi.
use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{Months, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, FromQueryResult, QueryOrder, Statement, entity::prelude::*,
};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind, diff},
    auth::{Area, Me},
    clean,
    entity::{expense, list_item, role, staff, study_group, wage},
    groups,
    money::first,
    panel::money,
    spend::{self, ExpenseForm},
    timetable::{month_text, tashkent, today},
};
pub use wage::Pay;

impl Pay {
    fn count(self, value: i64, b: Base) -> i64 {
        match self {
            Self::Fixed => value,
            Self::Lesson => value * b.lessons,
            // Qaytarilgan pul ko'p bo'lsa manfiy chiqadi: ortiqcha olingani ko'rinib tursin.
            Self::Percent => b.money * value / 100,
        }
    }
    fn text(self, value: i64) -> String {
        match self {
            Self::Fixed => format!("oyiga {} so'm", money(value)),
            Self::Lesson => format!("har dars {} so'm", money(value)),
            Self::Percent => format!("guruh pulidan {value}%"),
        }
    }
}
/// Maosh shundan hisoblanadi: o'tgan darslari va guruhlariga tushgan pul.
#[derive(Clone, Copy, Default)]
struct Base {
    lessons: i64,
    money: i64,
}
#[derive(FromQueryResult)]
struct Part {
    staff_id: i64,
    group_id: i64,
    day: NaiveDate,
    lessons: i64,
    money: i64,
}
type Bases = BTreeMap<(i64, NaiveDate, i64), Base>;
/// (xodim, oy, guruh) bo'yicha. Arxivlangan guruhlar ham kiradi.
async fn bases<C: ConnectionTrait>(
    db: &C,
    from: NaiveDate,
    end: NaiveDate,
) -> Result<Bases, DbErr> {
    let sql = "SELECT l.teacher_id AS staff_id, l.group_id, l.day, \
         CAST(COUNT(*) AS BIGINT) AS lessons, CAST(0 AS BIGINT) AS money FROM lesson l \
         WHERE l.day >= $1 AND l.day < $2 AND EXISTS \
         (SELECT 1 FROM mark m WHERE m.lesson_id = l.id AND m.came IS NOT NULL) \
         GROUP BY l.teacher_id, l.group_id, l.day \
         UNION ALL SELECT COALESCE(r.teacher_id, g.teacher_id), r.group_id, r.day, CAST(0 AS BIGINT), \
         CAST(SUM(CASE WHEN r.back THEN -r.amount ELSE r.amount END) AS BIGINT) \
         FROM receipt r JOIN study_group g ON g.id = r.group_id WHERE r.day >= $1 AND r.day < $2 \
         GROUP BY COALESCE(r.teacher_id, g.teacher_id), r.group_id, r.day";
    let values = [from.into(), end.into()];
    let query = Statement::from_sql_and_values(db.get_database_backend(), sql, values);
    let mut out: BTreeMap<_, Base> = BTreeMap::new();
    for p in Part::find_by_statement(query).all(db).await? {
        let b = out
            .entry((p.staff_id, first(p.day), p.group_id))
            .or_default();
        b.lessons += p.lessons;
        b.money += p.money;
    }
    Ok(out)
}

/// Kimning maoshini ko'radi: o'qituvchi o'zinikini, filial xodimi o'z filialinikini.
fn seen(me: &Me) -> Result<Condition, ApiError> {
    me.need(Area::Maosh, 1)?;
    let only = Condition::all();
    Ok(match me.branch_id {
        _ if me.is_teacher() => only.add(staff::Column::Id.eq(me.staff_id)),
        Some(b) => only.add(staff::Column::BranchId.eq(b)),
        None => only,
    })
}
/// Maosh berish va oyni yopish. O'zinikini faqat rahbar.
async fn payee<C: ConnectionTrait>(db: &C, me: &Me, id: i64) -> Result<staff::Model, ApiError> {
    let only = seen(me)?;
    me.need(Area::Moliya, 2)?;
    let person = staff::Entity::find_by_id(id).filter(only).one(db).await?;
    let person = person.ok_or(ApiError::NotFound)?;
    if id == me.staff_id && !me.is_owner() {
        return Err(ApiError::Forbidden);
    }
    Ok(person)
}
/// Oyning birinchi kuni. Kelajak va juda eski oy qabul qilinmaydi.
fn month_of(day: Option<NaiveDate>, back: u32) -> Result<NaiveDate, ApiError> {
    let now = first(today());
    let month = first(day.unwrap_or(now));
    if month > now || month < now - Months::new(back) {
        return Err(ApiError::Invalid("Oyni tanlang"));
    }
    Ok(month)
}

#[derive(Serialize, ToSchema)]
pub struct WageMonth {
    pub month: NaiveDate,
    /// Bo'sh: stavkasi belgilanmagan
    pub kind: Option<Pay>,
    /// So'm yoki foiz
    pub value: i64,
    /// Davomati kiritilgan darslari
    pub lessons: i64,
    /// Guruhlariga tushgan pul. Faqat foizda ishlaydiganda, aks holda nol
    pub money: i64,
    /// Hisoblangani
    pub amount: i64,
    /// Yopishda qo'shilgan yoki ushlab qolingan (manfiy)
    pub extra: i64,
    pub note: String,
    pub closed: bool,
    /// Yopilgandan keyin kiritilgan yozuvlar qancha o'zgartirgan bo'lardi
    pub late: i64,
    pub paid: i64,
}
fn month_row(
    person: &staff::Model,
    month: NaiveDate,
    base: Base,
    shut: Option<&wage::Model>,
    paid: i64,
) -> WageMonth {
    let kind = shut.map_or(person.pay_kind, |w| Some(w.kind));
    let value = shut.map_or(person.pay_value, |w| w.value);
    let day = |at| first(tashkent(at).0);
    // Ishga kirmagan yoki ketgan oyiga qat'iy maosh yozilmaydi.
    let works =
        day(person.created_at) <= month && person.archived_at.is_none_or(|a| day(a) >= month);
    let live = match kind {
        Some(Pay::Fixed) if !works => 0,
        Some(k) => k.count(value, base),
        None => 0,
    };
    let amount = shut.map_or(live, |w| w.amount);
    WageMonth {
        month,
        kind,
        value,
        lessons: shut.map_or(base.lessons, |w| w.lessons),
        money: match kind {
            Some(Pay::Percent) => shut.map_or(base.money, |w| w.money),
            _ => 0,
        },
        amount,
        extra: shut.map_or(0, |w| w.extra),
        note: shut.map(|w| w.note.clone()).unwrap_or_default(),
        closed: shut.is_some(),
        // Qat'iy maosh yozuvlarga bog'liq emas.
        late: if kind == Some(Pay::Fixed) {
            0
        } else {
            live - amount
        },
        paid,
    }
}
fn paid_of(list: &[expense::Model], id: i64, month: NaiveDate) -> i64 {
    list.iter()
        .filter(|x| (x.paid_to, x.paid_month) == (Some(id), Some(month)))
        .map(|x| {
            if x.reverses_id.is_some() {
                -x.amount
            } else {
                x.amount
            }
        })
        .sum()
}

#[derive(Deserialize, IntoParams)]
pub struct WageFilter {
    /// Oyning istalgan kuni. Bo'sh: joriy oy
    pub month: Option<NaiveDate>,
}
#[derive(Serialize, ToSchema)]
pub struct WageRow {
    pub id: i64,
    pub name: String,
    pub branch_id: Option<i64>,
    pub now: WageMonth,
}
#[utoipa::path(get, path = "/api/wages", params(WageFilter), responses((status = 200, description = "Bajarildi", body = [WageRow]), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn wages(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<WageFilter>,
) -> Result<Json<Vec<WageRow>>, ApiError> {
    let only = seen(&me)?;
    let month = month_of(f.month, 240)?;
    let end = month + Months::new(1);
    let owner = role::Entity::find()
        .filter(role::Column::Key.eq("owner"))
        .one(&s.db)
        .await?
        .map(|r| r.id);
    let mut base: BTreeMap<i64, Base> = BTreeMap::new();
    for ((id, ..), b) in bases(&s.db, month, end).await? {
        let own = base.entry(id).or_default();
        own.lessons += b.lessons;
        own.money += b.money;
    }
    let shut: BTreeMap<i64, wage::Model> = wage::Entity::find()
        .filter(wage::Column::Month.eq(month))
        .all(&s.db)
        .await?
        .into_iter()
        .map(|w| (w.staff_id, w))
        .collect();
    let paid = expense::Entity::find().filter(expense::Column::PaidMonth.eq(month));
    let paid = paid.all(&s.db).await?;
    let people = staff::Entity::find()
        .filter(only)
        .order_by_asc(staff::Column::Name)
        .order_by_asc(staff::Column::Id);
    let rows = people.all(&s.db).await?.into_iter().filter_map(|p| {
        let own = base.get(&p.id).copied();
        let given = paid.iter().any(|x| x.paid_to == Some(p.id));
        let some = own.is_some() || given || shut.contains_key(&p.id);
        let boss = Some(p.role_id) == owner && p.pay_kind.is_none();
        let here = p.archived_at.is_none() && first(tashkent(p.created_at).0) <= month && !boss;
        let sum = paid_of(&paid, p.id, month);
        let now = month_row(&p, month, own.unwrap_or_default(), shut.get(&p.id), sum);
        // Rahbar ham dars o'tishi mumkin, lekin stavkasi bo'lmasa ro'yxatda turmaydi.
        (here || (some && (!boss || given || now.closed)) || now.amount != 0).then_some(WageRow {
            id: p.id,
            name: p.name,
            branch_id: p.branch_id,
            now,
        })
    });
    Ok(Json(rows.collect()))
}

#[derive(Serialize, ToSchema)]
pub struct WageGroup {
    pub name: String,
    pub lessons: i64,
    /// Faqat foizda ishlaydiganda, aks holda nol
    pub money: i64,
}
#[derive(Serialize, ToSchema)]
pub struct Payout {
    pub id: i64,
    pub day: NaiveDate,
    pub amount: i64,
    pub cash: bool,
    pub note: String,
    pub who: String,
    pub cancelled: bool,
}
#[derive(Serialize, ToSchema)]
pub struct WagePerson {
    pub id: i64,
    pub name: String,
    pub branch_id: Option<i64>,
    /// Hozirgi stavkasi. Yopilgan oyniki `months` ichida
    pub kind: Option<Pay>,
    pub value: i64,
    /// Tanlangan oy va undan oldingi beshtasi, yangisi birinchi
    pub months: Vec<WageMonth>,
    /// Tanlangan oy qaysi guruhlardan yig'ilgan
    pub groups: Vec<WageGroup>,
    /// Tanlangan oy uchun berilgani, yangisi birinchi
    pub payouts: Vec<Payout>,
}
/// Bitta xodimning shu oydan orqaga `count` oyi, hisobning o'zi va berilgan pullari (yangisi birinchi).
async fn history<C: ConnectionTrait>(
    db: &C,
    person: &staff::Model,
    month: NaiveDate,
    count: u32,
) -> Result<(Vec<WageMonth>, Bases, Vec<expense::Model>), DbErr> {
    let id = person.id;
    // ponytail: hammanikini yig'ib, bittasini oladi. Yuzlab guruhda sekinlashsa, so'rovga xodim filtri.
    let mut base = bases(db, month - Months::new(count - 1), month + Months::new(1)).await?;
    base.retain(|k, _| k.0 == id);
    let shut = wage::Entity::find().filter(wage::Column::StaffId.eq(id));
    let shut = shut.all(db).await?;
    let paid = expense::Entity::find()
        .filter(expense::Column::PaidTo.eq(id))
        .order_by_desc(expense::Column::Day)
        .order_by_desc(expense::Column::Id)
        .all(db)
        .await?;
    let months = (0..count).map(|n| {
        let m = month - Months::new(n);
        let own = base.iter().filter(|x| x.0.1 == m).map(|x| x.1);
        let own = own.fold(Base::default(), |a, b| Base {
            lessons: a.lessons + b.lessons,
            money: a.money + b.money,
        });
        let shut = shut.iter().find(|w| w.month == m);
        month_row(person, m, own, shut, paid_of(&paid, id, m))
    });
    Ok((months.collect(), base, paid))
}
/// Botdagi «Maoshim»: shu oy va o'tgan oy.
pub async fn told<C: ConnectionTrait>(db: &C, person: &staff::Model) -> Result<String, DbErr> {
    let (months, ..) = history(db, person, first(today()), 2).await?;
    let mut text = String::from("\u{1}💰 Maoshim");
    for m in months.iter().filter(|m| m.kind.is_some()) {
        text += &format!("\n\n📆 {}", month_text(m.month));
        text += if m.closed { "" } else { ", hali yopilmagan" };
        if m.lessons > 0 {
            text += &format!("\n📚 O'tgan darslari: {} ta", m.lessons);
        }
        text += &format!("\n📈 Hisoblandi: {} so'm", money(m.amount));
        if m.extra != 0 {
            let word = if m.extra > 0 {
                "Qo'shildi"
            } else {
                "Ushlab qolindi"
            };
            text += &format!("\n📌 {word}: {} so'm. {}", money(m.extra.abs()), m.note);
        }
        text += &format!("\n✅ Berildi: {} so'm", money(m.paid));
        let left = m.amount + m.extra - m.paid;
        text += &match left {
            0 => String::new(),
            1.. => format!("\n💸 Qoldi: {} so'm", money(left)),
            _ => format!("\n💸 Ortiqcha berilgan: {} so'm", money(-left)),
        };
    }
    Ok(text)
}
#[utoipa::path(get, path = "/api/wages/{id}", params(("id" = i64, Path), WageFilter), responses((status = 200, description = "Bajarildi", body = WagePerson), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn wage_one(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Query(f): Query<WageFilter>,
) -> Result<Json<WagePerson>, ApiError> {
    let only = seen(&me)?;
    let month = month_of(f.month, 240)?;
    let person = staff::Entity::find_by_id(id)
        .filter(only)
        .one(&s.db)
        .await?;
    let person = person.ok_or(ApiError::NotFound)?;
    let (months, base, paid) = history(&s.db, &person, month, 6).await?;
    let names: BTreeMap<i64, String> = study_group::Entity::find()
        .filter(study_group::Column::Id.is_in(base.keys().map(|k| k.2)))
        .all(&s.db)
        .await?
        .into_iter()
        .map(|g| (g.id, g.name))
        .collect();
    let percent = months[0].kind == Some(Pay::Percent);
    let parts = base
        .iter()
        .filter(|x| x.0.1 == month)
        .map(|(k, b)| WageGroup {
            name: names.get(&k.2).cloned().unwrap_or_default(),
            lessons: b.lessons,
            money: if percent { b.money } else { 0 },
        });
    let gone: BTreeSet<i64> = paid.iter().filter_map(|x| x.reverses_id).collect();
    let given = paid
        .iter()
        .filter(|x| x.paid_month == Some(month) && x.reverses_id.is_none())
        .map(|x| Payout {
            id: x.id,
            day: x.day,
            amount: x.amount,
            cash: x.cash,
            note: x.note.clone(),
            who: x.who.clone(),
            cancelled: gone.contains(&x.id),
        });
    Ok(Json(WagePerson {
        groups: parts.filter(|g| g.lessons != 0 || g.money != 0).collect(),
        payouts: given.collect(),
        id,
        name: person.name,
        branch_id: person.branch_id,
        kind: person.pay_kind,
        value: person.pay_value,
        months,
    }))
}

#[derive(Deserialize, ToSchema)]
pub struct RateForm {
    /// Bo'sh: maosh hisoblanmaydi
    pub kind: Option<Pay>,
    pub value: i64,
}
/// Yopilmagan hamma oylar yangi stavkada hisoblanadi.
#[utoipa::path(put, path = "/api/wages/{id}/rate", params(("id" = i64, Path)), request_body = RateForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn save_rate(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<RateForm>,
) -> Result<(), ApiError> {
    me.owner()?;
    let value = match f.kind {
        None => 0,
        Some(Pay::Percent) if !(1..=100).contains(&f.value) => {
            return Err(ApiError::Invalid("Foiz 1 dan 100 gacha bo'lsin"));
        }
        Some(_) if !(1..=100_000_000).contains(&f.value) => {
            return Err(ApiError::Invalid("Summani yozing"));
        }
        Some(_) => f.value,
    };
    let txn = groups::lock(&s.db).await?;
    let person = staff::Entity::find_by_id(id).one(&txn).await?;
    let person = person.ok_or(ApiError::NotFound)?;
    let text = |k: Option<Pay>, v| k.map(|k| k.text(v)).unwrap_or_default();
    let (old, new) = (text(person.pay_kind, person.pay_value), text(f.kind, value));
    let changes = diff([("Stavkasi", &old, &new)]);
    if changes.is_empty() {
        return Ok(());
    }
    let what = format!("Maosh stavkasi: {}", person.name);
    let mut row: staff::ActiveModel = person.into();
    row.pay_kind = Set(f.kind);
    row.pay_value = Set(value);
    staff::Entity::update(row).exec(&txn).await?;
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}

#[derive(Deserialize, ToSchema)]
pub struct PayoutForm {
    /// Qaysi oy uchun
    pub month: NaiveDate,
    pub amount: i64,
    pub cash: bool,
    /// Qaysi filial kassasidan. Kartada xodimning o'z filiali yoziladi
    pub branch_id: Option<i64>,
    pub day: NaiveDate,
    pub note: String,
    /// Tugma ikki marta bosilsa ham bitta yozuv
    pub key: String,
}
#[utoipa::path(post, path = "/api/wages/{id}/pay", params(("id" = i64, Path)), request_body = PayoutForm, responses((status = 200, description = "Bajarildi", body = i64), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn pay_wage(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<PayoutForm>,
) -> Result<Json<i64>, ApiError> {
    let person = payee(&s.db, &me, id).await?;
    let month = month_of(Some(f.month), 12)?;
    let kind = list_item::Entity::find()
        .filter(list_item::Column::List.eq("costs"))
        .filter(list_item::Column::Key.eq("salary"))
        .one(&s.db)
        .await?
        .ok_or(ApiError::NotFound)?;
    let form = ExpenseForm {
        kind_id: kind.id,
        amount: f.amount,
        branch_id: if f.cash {
            f.branch_id
        } else {
            person.branch_id
        },
        cash: f.cash,
        day: f.day,
        note: f.note,
        key: f.key,
    };
    spend::write(&s.db, &me, form, Some((&person, month))).await
}

#[derive(Deserialize, ToSchema)]
pub struct WageCloseForm {
    pub month: NaiveDate,
    /// Ekranda ko'ringan summa: shu orada o'zgargan bo'lsa, yopilmaydi
    pub amount: i64,
    /// Mukofot yoki ushlab qolingan (manfiy). Bo'lsa, izohi majburiy
    pub extra: i64,
    pub note: String,
}
#[utoipa::path(post, path = "/api/wages/{id}/close", params(("id" = i64, Path)), request_body = WageCloseForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn close_wage(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<WageCloseForm>,
) -> Result<(), ApiError> {
    let month = month_of(Some(f.month), 12)?;
    if month == first(today()) {
        return Err(ApiError::Invalid("Oy hali tugamagan"));
    }
    if !(-100_000_000..=100_000_000).contains(&f.extra) {
        return Err(ApiError::Invalid("Summani tekshiring"));
    }
    let note = f.note.trim().to_owned();
    if f.extra != 0 || !note.is_empty() {
        clean(&note, 300, "Qo'shimcha yoki ushlanma sababini yozing")?;
    }
    let txn = groups::lock(&s.db).await?;
    let person = payee(&txn, &me, id).await?;
    let old = wage::Entity::find()
        .filter(wage::Column::StaffId.eq(id))
        .filter(wage::Column::Month.eq(month));
    if old.one(&txn).await?.is_some() {
        return Err(ApiError::Conflict("Bu oy yopilgan"));
    }
    let own = bases(&txn, month, month + Months::new(1)).await?;
    let own = own.iter().filter(|x| x.0.0 == id);
    let base = own.fold(Base::default(), |a, (_, b)| Base {
        lessons: a.lessons + b.lessons,
        money: a.money + b.money,
    });
    let now = month_row(&person, month, base, None, 0);
    let kind = now
        .kind
        .ok_or(ApiError::Invalid("Avval stavkasini belgilang"))?;
    if now.amount != f.amount {
        return Err(ApiError::Conflict(
            "Shu orada hisob o'zgardi, yangi summani ko'ring",
        ));
    }
    let mut changes = vec![
        format!("Hisoblandi: {} so'm", money(now.amount)),
        format!("Stavkasi: {}", kind.text(now.value)),
    ];
    if f.extra != 0 {
        let word = if f.extra > 0 {
            "Qo'shildi"
        } else {
            "Ushlab qolindi"
        };
        changes.push(format!("{word}: {} so'm", money(f.extra.abs())));
    }
    if !note.is_empty() {
        changes.push(format!("Izoh: {note}"));
    }
    wage::Entity::insert(wage::ActiveModel {
        staff_id: Set(id),
        month: Set(month),
        kind: Set(kind),
        value: Set(now.value),
        lessons: Set(base.lessons),
        money: Set(base.money),
        amount: Set(now.amount),
        extra: Set(f.extra),
        note: Set(note),
        who: Set(me.name.clone()),
        at: Set(Utc::now()),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    let what = format!("Maosh yopildi: {}, {}", person.name, month_text(month));
    audit::write(&txn, Some(&me), Kind::Add, what, changes).await?;
    Ok(txn.commit().await?)
}

#[derive(Deserialize, ToSchema)]
pub struct ReopenForm {
    pub month: NaiveDate,
}
/// Qotgan hisob olib tashlanadi, eski summasi tarixda qoladi.
#[utoipa::path(post, path = "/api/wages/{id}/reopen", params(("id" = i64, Path)), request_body = ReopenForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn reopen_wage(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(f): Json<ReopenForm>,
) -> Result<(), ApiError> {
    me.need(Area::Arxiv, 1)?;
    let txn = groups::lock(&s.db).await?;
    let person = payee(&txn, &me, id).await?;
    let old = wage::Entity::find()
        .filter(wage::Column::StaffId.eq(id))
        .filter(wage::Column::Month.eq(first(f.month)));
    let old = old.one(&txn).await?.ok_or(ApiError::NotFound)?;
    let sum = |n: i64| format!("{}{} so'm", if n < 0 { "-" } else { "" }, money(n.abs()));
    let mut changes = vec![format!("Yopilgan hisob: {}", sum(old.amount))];
    if old.extra != 0 {
        changes.push(format!("Qo'shimcha: {}, {}", sum(old.extra), old.note));
    }
    let month = month_text(old.month);
    wage::Entity::delete_by_id(old.id).exec(&txn).await?;
    let what = format!("Maosh qayta ochildi: {}, {month}", person.name);
    audit::write(&txn, Some(&me), Kind::Edit, what, changes).await?;
    Ok(txn.commit().await?)
}
