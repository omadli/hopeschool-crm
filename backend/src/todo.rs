//! Xodimning eslatmalari: o'ziga yoki boshqa xodimga, bir marta yoki takrorlanadigan.
use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, Duration, Months, NaiveDate, NaiveTime, Utc};
use sea_orm::{ActiveValue::Set, Condition, QueryOrder, QuerySelect, entity::prelude::*};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind},
    auth::{Area, Me},
    bot::{Bot, Fail},
    entity::{staff, todo},
    look::BOLD,
    notice,
    timetable::{long_day, tashkent, valid_time},
};

#[derive(
    Clone, Copy, PartialEq, Debug, EnumIter, DeriveActiveEnum, Serialize, Deserialize, ToSchema,
)]
#[sea_orm(
    rs_type = "String",
    db_type = "String(StringLen::None)",
    rename_all = "lowercase"
)]
#[serde(rename_all = "lowercase")]
pub enum Repeat {
    Bir,
    Kun,
    Hafta,
    Oy,
}
/// `now` dan keyingi navbat. 31-kuni qo'yilgani qisqa oyda oxirgi kuni keladi va keyin yana 31 ga qaytadi.
fn following(start: DateTime<Utc>, repeat: Repeat, now: DateTime<Utc>) -> Option<DateTime<Utc>> {
    if start > now {
        return Some(start);
    }
    let days = |step: i64| start + Duration::days(((now - start).num_days() / step + 1) * step);
    match repeat {
        Repeat::Bir => None,
        Repeat::Kun => Some(days(1)),
        Repeat::Hafta => Some(days(7)),
        // Oy Toshkent sanasi bo'yicha sanaladi.
        Repeat::Oy => (1..1200).find_map(|n| {
            let local = (start + Duration::hours(5)).checked_add_months(Months::new(n))?;
            Some(local - Duration::hours(5)).filter(|t| *t > now)
        }),
    }
}
fn is_due(t: &todo::Model, now: DateTime<Utc>) -> bool {
    t.due_at.is_some() || t.next_at.is_some_and(|n| n <= now)
}

#[derive(Deserialize, ToSchema)]
pub struct TodoForm {
    pub text: String,
    pub day: NaiveDate,
    pub time: String,
    pub repeat: Repeat,
    /// Kimga. Bo'sh: o'ziga
    pub staff_id: Option<i64>,
    /// Lid kartasidan qo'yilsa. Keyin o'zgarmaydi
    #[serde(default)]
    pub lead_id: Option<i64>,
}
#[derive(Serialize, ToSchema)]
pub struct TodoRow {
    pub id: i64,
    pub text: String,
    pub day: NaiveDate,
    pub time: String,
    pub repeat: Repeat,
    /// Vaqti kelgan, bajarilishini kutmoqda
    pub due: bool,
    pub done: bool,
    pub staff_id: i64,
    /// O'zinikida kim bergani, berganida kimga. O'zi o'ziga qo'ygan bo'lsa bo'sh
    pub who: String,
    pub lead_id: Option<i64>,
}
#[derive(Serialize, ToSchema)]
pub struct TodoPerson {
    pub id: i64,
    pub name: String,
}
#[derive(Serialize, ToSchema)]
pub struct Todos {
    pub mine: Vec<TodoRow>,
    /// Boshqalarga berganlari
    pub given: Vec<TodoRow>,
    /// Kimlarga bera oladi
    pub people: Vec<TodoPerson>,
}
#[utoipa::path(get, path = "/api/todos", responses((status = 200, description = "Bajarildi", body = Todos)))]
pub async fn todos(State(s): State<AppState>, me: Me) -> Result<Json<Todos>, ApiError> {
    let now = Utc::now();
    let own = Condition::any()
        .add(todo::Column::StaffId.eq(me.staff_id))
        .add(todo::Column::AuthorId.eq(me.staff_id));
    // Bajarilgani bir hafta ko'rinib turadi.
    let fresh = Condition::any()
        .add(todo::Column::DoneAt.is_null())
        .add(todo::Column::DoneAt.gt(now - Duration::days(7)));
    let rows = todo::Entity::find()
        .filter(own)
        .filter(fresh)
        .filter(todo::Column::ArchivedAt.is_null())
        .order_by_asc(todo::Column::Id)
        .all(&s.db)
        .await?;
    let ids = rows.iter().flat_map(|t| [t.staff_id, t.author_id]);
    let names = staff::Entity::find()
        .filter(staff::Column::Id.is_in(ids))
        .all(&s.db)
        .await?;
    let name = |id: i64| {
        let found = names.iter().find(|p| p.id == id);
        found.map_or(String::new(), |p| p.name.clone())
    };
    let (mut mine, mut given) = (vec![], vec![]);
    for t in rows {
        let at = t.due_at.or(t.next_at).or(t.done_at).unwrap_or(t.start_at);
        let (day, time) = tashkent(at);
        let to_me = t.staff_id == me.staff_id;
        let other = if to_me { t.author_id } else { t.staff_id };
        let row = TodoRow {
            due: is_due(&t, now),
            done: t.done_at.is_some(),
            who: if other == me.staff_id {
                String::new()
            } else {
                name(other)
            },
            id: t.id,
            text: t.text,
            day,
            time,
            repeat: t.repeat,
            staff_id: t.staff_id,
            lead_id: t.lead_id,
        };
        if to_me { &mut mine } else { &mut given }.push(row);
    }
    for list in [&mut mine, &mut given] {
        list.sort_by_cached_key(|t| (t.done, !t.due, t.day, t.time.clone()));
    }
    let people = if me.can(Area::Topshir, 2) {
        reachable(&me)
            .order_by_asc(staff::Column::Name)
            .all(&s.db)
            .await?
    } else {
        vec![]
    };
    let people = people.into_iter().filter(|p| p.id != me.staff_id);
    Ok(Json(Todos {
        mine,
        given,
        people: people
            .map(|p| TodoPerson {
                id: p.id,
                name: p.name,
            })
            .collect(),
    }))
}
/// Filial xodimi faqat o'z filialidagilarga topshiradi.
fn reachable(me: &Me) -> Select<staff::Entity> {
    let all = staff::Entity::find().filter(staff::Column::ArchivedAt.is_null());
    match me.branch_id {
        Some(b) => all.filter(staff::Column::BranchId.eq(b)),
        None => all,
    }
}

/// Tekshirilgan forma va boshqa xodimga bo'lsa, uning ismi.
pub(crate) async fn check(
    s: &AppState,
    me: &Me,
    form: TodoForm,
) -> Result<(todo::ActiveModel, Option<String>), ApiError> {
    let text = form.text.replace("\r\n", "\n");
    let text = text.replace(|c: char| c.is_control() && c != '\n', "");
    let text = text.trim();
    if text.is_empty() {
        return Err(ApiError::Invalid("Nimani eslatishni yozing"));
    }
    if text.chars().count() > 500 {
        return Err(ApiError::Invalid("Eslatma 500 belgidan oshmasin"));
    }
    let now = Utc::now();
    let time = Some(&form.time).filter(|t| valid_time(t));
    let time = time.and_then(|t| NaiveTime::parse_from_str(t, "%H:%M").ok());
    let time = time.ok_or(ApiError::Invalid("Vaqtni to'liq yozing"))?;
    if form.day > tashkent(now + Duration::days(730)).0 {
        return Err(ApiError::Invalid("Kunni tekshiring"));
    }
    let start = form.day.and_time(time).and_utc() - Duration::hours(5);
    if start <= now {
        return Err(ApiError::Invalid(
            "Bu vaqt o'tib ketgan, keyinrog'ini tanlang",
        ));
    }
    let staff_id = form.staff_id.unwrap_or(me.staff_id);
    let mut other = None;
    if staff_id != me.staff_id {
        me.need(Area::Topshir, 2)?;
        let to = reachable(me).filter(staff::Column::Id.eq(staff_id));
        other = Some(to.one(&s.db).await?.ok_or(ApiError::NotFound)?.name);
    }
    let row = todo::ActiveModel {
        staff_id: Set(staff_id),
        text: Set(text.to_owned()),
        start_at: Set(start),
        next_at: Set(Some(start)),
        due_at: Set(None),
        done_at: Set(None),
        repeat: Set(form.repeat),
        ..Default::default()
    };
    Ok((row, other))
}
#[utoipa::path(post, path = "/api/todos", request_body = TodoForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_todo(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<TodoForm>,
) -> Result<(), ApiError> {
    let lead_id = form.lead_id;
    if let Some(id) = lead_id {
        me.need(Area::Lidlar, 2)?;
        crate::lead::find(&s.db, &me, id).await?;
    }
    let (mut row, other) = check(&s, &me, form).await?;
    row.lead_id = Set(lead_id);
    let open = todo::Entity::find()
        .filter(todo::Column::AuthorId.eq(me.staff_id))
        .filter(todo::Column::DoneAt.is_null())
        .filter(todo::Column::ArchivedAt.is_null());
    if open.count(&s.db).await? >= 200 {
        return Err(ApiError::Conflict(
            "Eslatmalar juda ko'p, avval eskilarini yoping",
        ));
    }
    row.author_id = Set(me.staff_id);
    let new = other.is_some();
    save(&s, &me, Kind::Add, row, other, new).await
}
/// Boshqa xodimga berilgani tarixga yoziladi, o'ziniki shaxsiy.
async fn save(
    s: &AppState,
    me: &Me,
    kind: Kind,
    row: todo::ActiveModel,
    other: Option<String>,
    tell: bool,
) -> Result<(), ApiError> {
    let txn = sea_orm::TransactionTrait::begin(&s.db).await?;
    let row = row.save(&txn).await?;
    if let Some(name) = other {
        let what = format!("Topshiriq: {name}");
        let text = row.text.clone().unwrap();
        audit::write(&txn, Some(me), kind, what, vec![text]).await?;
    }
    txn.commit().await?;
    if let Some(bot) = s.bot.clone().filter(|_| tell) {
        let (db, who, id) = (s.db.clone(), me.name.clone(), row.id.unwrap());
        // Javob Telegramni kutmaydi. Ketmay qolsa ham vaqti kelganda eslatiladi.
        tokio::spawn(async move {
            let sent = async {
                let t = todo::Entity::find_by_id(id).one(&db).await?;
                let Some(t) = t else { return Ok(()) };
                let body = about(&t, Some(t.start_at));
                let text = format!("{BOLD}🔔 Yangi topshiriq\n\n{body}\n👤 {who} topshirdi");
                deliver(&db, &bot, &t, &text, Utc::now()).await
            };
            if let Err(why) = sent.await {
                tracing::warn!("topshiriq xabari ketmadi: {why:?}");
            }
        });
    }
    Ok(())
}
/// Qo'ygan odamning o'zi o'zgartiradi va o'chiradi.
async fn written(s: &AppState, me: &Me, id: i64) -> Result<todo::Model, ApiError> {
    todo::Entity::find_by_id(id)
        .filter(todo::Column::AuthorId.eq(me.staff_id))
        .filter(todo::Column::ArchivedAt.is_null())
        .one(&s.db)
        .await?
        .ok_or(ApiError::NotFound)
}
#[utoipa::path(put, path = "/api/todos/{id}", params(("id" = i64, Path)), request_body = TodoForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_todo(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(form): Json<TodoForm>,
) -> Result<(), ApiError> {
    let old = written(&s, &me, id).await?;
    let (mut row, other) = check(&s, &me, form).await?;
    row.id = Set(id);
    let moved = other.is_some() && row.staff_id != Set(old.staff_id);
    save(&s, &me, Kind::Edit, row, other, moved).await
}
#[utoipa::path(post, path = "/api/todos/{id}/remove", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn remove_todo(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    let mut row: todo::ActiveModel = written(&s, &me, id).await?.into();
    row.archived_at = Set(Some(Utc::now()));
    row.next_at = Set(None);
    row.update(&s.db).await?;
    Ok(())
}
/// Bir martalik yopiladi, takrorlanadigani keyingi navbatini kutadi.
#[utoipa::path(post, path = "/api/todos/{id}/done", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn finish_todo(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<(), ApiError> {
    let now = Utc::now();
    let t = todo::Entity::find_by_id(id)
        .filter(todo::Column::StaffId.eq(me.staff_id))
        .filter(todo::Column::ArchivedAt.is_null())
        .one(&s.db)
        .await?
        .ok_or(ApiError::NotFound)?;
    if t.done_at.is_some() {
        return Ok(());
    }
    let once = t.repeat == Repeat::Bir;
    let next = following(t.start_at, t.repeat, now).filter(|_| !once);
    let mut row: todo::ActiveModel = t.into();
    row.due_at = Set(None);
    row.next_at = Set(next);
    row.done_at = Set(once.then_some(now));
    row.update(&s.db).await?;
    Ok(())
}

/// Matni, vaqti va takrorlanishi.
fn about(t: &todo::Model, at: Option<DateTime<Utc>>) -> String {
    let mut text = format!("📌 {}\n", t.text);
    if let Some(at) = at {
        let (day, time) = tashkent(at);
        text += &format!("\n⏰ {}, soat {time}", long_day(day));
    }
    text += match t.repeat {
        Repeat::Bir => "",
        Repeat::Kun => "\n🔄 Har kuni eslatiladi",
        Repeat::Hafta => "\n🔄 Har hafta eslatiladi",
        Repeat::Oy => "\n🔄 Har oy eslatiladi",
    };
    text
}
async fn deliver(
    db: &DatabaseConnection,
    bot: &Bot,
    t: &todo::Model,
    text: &str,
    now: DateTime<Utc>,
) -> Result<(), Fail> {
    for to in notice::staff_chats(db, t.staff_id).await? {
        let open = match t.lead_id {
            Some(id) => bot.open("Lidni ochish", &format!("/lidlar?lid={id}")),
            None => bot.open("Eslatmalar", "/eslatmalar"),
        };
        match notice::send(bot, to, text, &[], open, now).await {
            Err(Fail::Refused(why)) if !why.contains("Unauthorized") => {
                notice::refused(db, to, &why).await?;
            }
            other => other?,
        }
    }
    Ok(())
}

/// Vaqti kelganini egasining botiga yuboradi. Botga ulanmagan bo'lsa, saytda ko'rinadi.
pub async fn tick(db: &DatabaseConnection, bot: &Bot, now: DateTime<Utc>) -> Result<(), Fail> {
    let rows = todo::Entity::find()
        .filter(todo::Column::NextAt.lte(now))
        .order_by_asc(todo::Column::NextAt)
        .limit(25)
        .all(db)
        .await?;
    for t in rows {
        let mut text = format!("{BOLD}🔔 Eslatma\n\n{}", about(&t, t.next_at));
        if t.author_id != t.staff_id {
            let author = staff::Entity::find_by_id(t.author_id).one(db).await?;
            let author = author.map_or(String::new(), |a| a.name);
            text += &format!("\n👤 {author} topshirgan");
        }
        deliver(db, bot, &t, &text, now).await?;
        // Shu orada bajarilgan yoki vaqti o'zgargan bo'lsa, tegilmaydi.
        todo::Entity::update_many()
            .col_expr(todo::Column::DueAt, Expr::value(t.next_at))
            .col_expr(
                todo::Column::NextAt,
                Expr::value(following(t.start_at, t.repeat, now)),
            )
            .filter(todo::Column::Id.eq(t.id))
            .filter(todo::Column::NextAt.eq(t.next_at))
            .exec(db)
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeats() {
        let at = |s: &str| s.parse::<DateTime<Utc>>().unwrap();
        let next = |start, repeat, now| following(at(start), repeat, at(now));
        let start = "2027-01-04T04:00:00Z";
        assert_eq!(next(start, Repeat::Bir, start), None);
        assert_eq!(
            next(start, Repeat::Kun, "2027-01-03T00:00:00Z"),
            Some(at(start))
        );
        assert_eq!(
            next(start, Repeat::Kun, start),
            Some(at("2027-01-05T04:00:00Z"))
        );
        assert_eq!(
            next(start, Repeat::Hafta, "2027-01-12T00:00:00Z"),
            Some(at("2027-01-18T04:00:00Z"))
        );
        // Toshkentda 31-yanvar 02:00, UTC'da hali 30-yanvar.
        let end = "2027-01-30T21:00:00Z";
        assert_eq!(next(end, Repeat::Oy, end), Some(at("2027-02-27T21:00:00Z")));
        assert_eq!(
            next(end, Repeat::Oy, "2027-03-01T00:00:00Z"),
            Some(at("2027-03-30T21:00:00Z"))
        );
    }
}
