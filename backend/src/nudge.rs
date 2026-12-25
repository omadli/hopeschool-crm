//! Pul haqidagi kunlik xabarlar: ota-onaga to'lov eslatmasi, xodimga yopilmagan kassa, guruhga kunlik hisobot.
//! Kimga qachon yuborilgani `bot_state` da turadi. Bugungi ish tugagan bo'lsa, og'ir so'rovlar qilinmaydi.
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use sea_orm::{Condition, DatabaseConnection, DbErr, QueryOrder, QuerySelect, entity::prelude::*};
use serde_json::Value;

use crate::{
    auth::{Area, parse_can},
    bot::{Bot, Fail, get, put},
    entity::{branch, chat, enroll, expense, mark, receipt, role, staff, student, study_group},
    groups, journal,
    look::BOLD,
    money::{self, Due},
    notice,
    panel::money as sum,
    till,
    timetable::{day_text, tashkent},
};

/// Muddatdan shuncha kun oldin eslatiladi.
const BEFORE: u64 = 3;
/// Muddati o'tgan qarz shuncha kunda bir marta eslatiladi.
const EVERY: i64 = 7;

fn stamp(day: NaiveDate) -> i64 {
    i64::from(day.num_days_from_ce())
}

/// Avval belgilanadi, keyin yuboriladi: dastur shu payt o'chsa, xabar ikki marta bormaydi.
async fn send(
    db: &DatabaseConnection,
    bot: &Bot,
    to: i64,
    marks: &[(String, i64)],
    text: &str,
    open: Option<Value>,
    now: DateTime<Utc>,
) -> Result<(), Fail> {
    let mut old = vec![];
    for (key, value) in marks {
        old.push(get(db, key).await?.unwrap_or(0));
        put(db, key, *value).await?;
    }
    match notice::send(bot, to, text, &[], open, now).await {
        Err(Fail::Refused(why)) if !why.contains("Unauthorized") => {
            Ok(notice::refused(db, to, &why).await?)
        }
        Err(e) => {
            for ((key, _), value) in marks.iter().zip(old) {
                put(db, key, value).await?;
            }
            Err(e)
        }
        Ok(()) => Ok(()),
    }
}

/// Bitta guruhning puli, bir qator.
pub fn line(d: &Due, group: &str) -> String {
    let mut parts = vec![];
    if d.debt > 0 {
        parts.push(format!("⏰ {group}: {} so'm, muddati o'tgan", sum(d.debt)));
    }
    if d.left > 0 {
        let until = d.due.map(|x| format!(", {} gacha", day_text(x)));
        parts.push(format!(
            "📆 {group}: {} so'm{}",
            sum(d.left),
            until.unwrap_or_default()
        ));
    }
    parts.join("\n")
}

/// Ota-onaga: muddatdan oldin bir marta, muddati o'tsa haftada bir. Hamma farzandi bitta xabarda.
pub async fn debts(db: &DatabaseConnection, bot: &Bot, now: DateTime<Utc>) -> Result<(), Fail> {
    const DONE: &str = "eslatma:qarz";
    let started = std::time::Instant::now();
    let (day, time) = tashkent(now);
    let today = stamp(day);
    if !("10:00".."20:00").contains(&time.as_str()) || get(db, DONE).await? == Some(today) {
        return Ok(());
    }
    let soon = day + Days::new(BEFORE);
    let near = |d: &Due| d.left > 0 && d.due.is_some_and(|x| x <= soon);
    let mut dues = money::dues(db, None).await?;
    dues.retain(|d| d.debt > 0 || near(d));
    for d in &mut dues {
        // Uzoqdagi to'lov hali so'ralmaydi.
        if !near(d) {
            d.left = 0;
        }
    }
    let kids = student::Entity::find()
        .filter(student::Column::Id.is_in(dues.iter().map(|d| d.student_id)))
        .filter(student::Column::ArchivedAt.is_null())
        .filter(student::Column::ParentPhone.is_not_null())
        .order_by_asc(student::Column::Name)
        .order_by_asc(student::Column::Id)
        .all(db)
        .await?;
    let phones = kids.iter().filter_map(|k| k.parent_phone.as_deref());
    let chats = chat::Entity::find()
        .filter(chat::Column::Phone.is_in(phones))
        .filter(chat::Column::OffAt.is_null())
        .all(db)
        .await?;
    let names = group_names(db, dues.iter().map(|d| d.group_id)).await?;
    for c in chats {
        let own: Vec<&student::Model> = kids
            .iter()
            .filter(|k| k.parent_phone.as_ref() == Some(&c.phone))
            .collect();
        let of = |k: &student::Model| {
            let id = k.id;
            dues.iter().filter(move |d| d.student_id == id)
        };
        let all = || own.iter().flat_map(|k| of(k));
        let (late, ahead) = (
            format!("qarz:{}", c.telegram_id),
            format!("tolov:{}", c.telegram_id),
        );
        let mut marks = vec![];
        let mut fresh = false;
        if all().any(|d| d.debt > 0) {
            fresh |= today - get(db, &late).await?.unwrap_or(0) >= EVERY;
            marks.push((late, today));
        }
        if let Some(due) = all().filter(|d| near(d)).filter_map(|d| d.due).max() {
            fresh |= stamp(due) > get(db, &ahead).await?.unwrap_or(0);
            marks.push((ahead, stamp(due)));
        }
        if !fresh {
            continue;
        }
        // Navbatchilik 2 daqiqa: ulgurmaganini keyingi safar yuboradi.
        if started.elapsed().as_secs() > 50 {
            return Ok(());
        }
        let parts = own.iter().map(|k| {
            let lines = of(k).map(|d| line(d, names.get(&d.group_id).map_or("", |n| n)));
            format!("👤 {}\n{}", k.name, lines.collect::<Vec<_>>().join("\n"))
        });
        let text = format!(
            "{BOLD}🔔 To'lov eslatmasi\n\n{}\n\nTo'lagan bo'lsangiz, markazga xabar bering.",
            parts.collect::<Vec<_>>().join("\n\n")
        );
        let page = format!("/farzandlarim?farzand={}", own[0].id);
        let open = bot.open("Kabinetda ochish", &page);
        send(db, bot, c.telegram_id, &marks, &text, open, now).await?;
    }
    put(db, DONE, today).await
}
async fn group_names(
    db: &DatabaseConnection,
    ids: impl Iterator<Item = i64>,
) -> Result<BTreeMap<i64, String>, DbErr> {
    let rows = study_group::Entity::find()
        .filter(study_group::Column::Id.is_in(ids))
        .all(db)
        .await?;
    Ok(rows.into_iter().map(|g| (g.id, g.name)).collect())
}

/// Oxirgi yopishdan keyin naqd pul kirgan yoki chiqqan filiallar.
async fn open_tills(db: &DatabaseConnection) -> Result<Vec<(branch::Model, i64)>, DbErr> {
    let mut out = vec![];
    let list = branch::Entity::find().order_by_asc(branch::Column::Id);
    for b in list.all(db).await? {
        let t = till::count(db, b.id).await?.0;
        if (t.income, t.outgo, t.spent) != (0, 0, 0) {
            out.push((b, t.must));
        }
    }
    Ok(out)
}
/// Kassa yopilmagan bo'lsa, filial kassasiga javobgar xodimga. Undaylar botga ulanmagan bo'lsa, rahbarga.
pub async fn tills(db: &DatabaseConnection, bot: &Bot, now: DateTime<Utc>) -> Result<(), Fail> {
    const DONE: &str = "eslatma:kassa";
    let (day, time) = tashkent(now);
    let today = stamp(day);
    if time.as_str() < "20:00" || get(db, DONE).await? == Some(today) {
        return Ok(());
    }
    let open = open_tills(db).await?;
    let mut letters: BTreeMap<i64, Vec<String>> = BTreeMap::new();
    if !open.is_empty() {
        let roles = role::Entity::find().all(db).await?;
        let roles: BTreeMap<i64, role::Model> = roles.into_iter().map(|r| (r.id, r)).collect();
        let people = staff::Entity::find()
            .filter(staff::Column::ArchivedAt.is_null())
            .all(db)
            .await?;
        let (mut owners, mut clerks) = (vec![], vec![]);
        for p in &people {
            let Some(r) = roles.get(&p.role_id) else {
                continue;
            };
            let owner = r.key.as_deref() == Some("owner");
            let closes = parse_can(&r.can).get(&Area::Kassa).is_some_and(|v| *v >= 2);
            if owner || closes {
                let chats = notice::staff_chats(db, p.id).await?;
                let list = if owner { &mut owners } else { &mut clerks };
                list.extend(chats.into_iter().map(|c| (c, p.branch_id)));
            }
        }
        for (b, must) in &open {
            let here = |own: &Option<i64>| own.is_none_or(|x| x == b.id);
            let mut to: BTreeSet<i64> = clerks.iter().filter(|c| here(&c.1)).map(|c| c.0).collect();
            if to.is_empty() {
                to = owners.iter().map(|c| c.0).collect();
            }
            for c in to {
                let text = format!("📍 {}: kassada {} so'm bo'lishi kerak", b.name, sum(*must));
                letters.entry(c).or_default().push(text);
            }
        }
    }
    for (to, lines) in letters {
        let key = format!("kassa:{to}");
        if get(db, &key).await? == Some(today) {
            continue;
        }
        let text = format!(
            "{BOLD}⏰ Kassa hali yopilmagan\n\n{}\n\nPulni sanab, kassani yoping.",
            lines.join("\n")
        );
        let page = bot.open("Kassani yopish", "/kassa");
        send(db, bot, to, &[(key, today)], &text, page, now).await?;
    }
    put(db, DONE, today).await
}

/// Kun yakuni, rahbar turgan guruhga. Hech narsa bo'lmagan kunda yo'q.
/// Maosh summasi yozilmaydi: kim qancha olishi guruhga chiqmaydi.
pub async fn report(db: &DatabaseConnection, now: DateTime<Utc>) -> Result<Option<String>, DbErr> {
    let (day, time) = tashkent(now);
    let t = groups::load_since(db, day, None).await?;
    let pupils: BTreeSet<i64> = enroll::Entity::find()
        .select_only()
        .column(enroll::Column::GroupId)
        .distinct()
        .filter(journal::on_day(day))
        .into_tuple()
        .all(db)
        .await?
        .into_iter()
        .collect();
    let lessons: Vec<_> = t
        .classes
        .iter()
        .filter(|c| pupils.contains(&c.id))
        .filter_map(|c| Some((c, t.lesson(c, day)?)))
        .collect();
    let marked = |id: i64| t.held.get(&(id, day)).is_some_and(|h| h.marked);
    let done = lessons.iter().filter(|(c, _)| marked(c.id)).count();
    let late: Vec<&str> = lessons
        .iter()
        .filter(|(c, s)| s.end <= time && !marked(c.id))
        .map(|(c, _)| c.name.as_str())
        .collect();
    let gone = mark::Entity::find()
        .filter(mark::Column::Day.eq(day))
        .filter(mark::Column::Came.eq(mark::Came::Kelmadi))
        .count(db)
        .await?;
    let paid = Condition::all().add(receipt::Column::Day.eq(day));
    let income = money::income(db, paid).await?;
    let spent: i64 = expense::Entity::find()
        .filter(expense::Column::Day.eq(day))
        .filter(expense::Column::PaidTo.is_null())
        .all(db)
        .await?
        .iter()
        .map(|x| match x.reverses_id {
            Some(_) => -x.amount,
            None => x.amount,
        })
        .sum();
    if lessons.is_empty() && (income, spent) == (0, 0) {
        return Ok(None);
    }
    let mut lines = vec![format!("{BOLD}📆 Kunlik hisobot, {}\n", day_text(day))];
    if lessons.is_empty() {
        lines.push("📚 Bugun dars yo'q".into());
    } else {
        let all = lessons.len();
        lines.push(format!(
            "📚 Darslar: {all} ta, {done} tasida davomat belgilangan"
        ));
    }
    if !late.is_empty() {
        lines.push(format!("⛔ Davomat belgilanmagan: {}", late.join(", ")));
    }
    if gone > 0 {
        lines.push(format!("❌ Kelmaganlar: {gone}"));
    }
    lines.push(format!("\n💰 To'lov tushdi: {} so'm", sum(income)));
    if spent != 0 {
        lines.push(format!("🗂 Xarajat, maoshsiz: {} so'm", sum(spent)));
    }
    let mut debts = money::dues(db, None).await?;
    debts.retain(|d| d.debt > 0);
    if !debts.is_empty() {
        let people: BTreeSet<i64> = debts.iter().map(|d| d.student_id).collect();
        let total = debts.iter().map(|d| d.debt).sum();
        lines.push(format!(
            "⏰ Muddati o'tgan qarz: {} so'm, {} o'quvchi",
            sum(total),
            people.len()
        ));
    }
    let open = open_tills(db).await?;
    if !open.is_empty() {
        let names: Vec<&str> = open.iter().map(|(b, _)| b.name.as_str()).collect();
        lines.push(format!("⛔ Kassa yopilmagan: {}", names.join(", ")));
    }
    let text = lines.join("\n");
    // Telegram chegarasi 4096 belgi, guruhlar ko'p bo'lsa ham sig'sin.
    Ok(Some(text.chars().take(3900).collect()))
}
