//! Pul haqidagi kunlik xabarlar: ota-onaga to'lov eslatmasi, xodimga yopilmagan kassa, guruhga kunlik hisobot.
//! Kimga qachon yuborilgani `bot_state` da turadi. Bugungi ish tugagan bo'lsa, og'ir so'rovlar qilinmaydi.
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike, Days, NaiveDate, Utc};
use sea_orm::{
    Condition, DatabaseConnection, DbErr, QueryOrder, QuerySelect, QueryTrait, entity::prelude::*,
};
use serde_json::Value;

use crate::{
    auth::{Area, parse_can},
    bot::{Bot, Fail, get, put},
    entity::{
        branch, chat, enroll, expense, lead, list_item, mark, pause, receipt, role, staff, student,
        study_group,
    },
    groups, journal,
    look::{BOLD, whose},
    money::{self, Due},
    notice,
    panel::{came, money as sum},
    settings, till,
    timetable::{day_text, long_day, midnight, tashkent},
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
        parts.push(format!("❗️ {group}: {} so'm, muddati o'tgan", sum(d.debt)));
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
    let phone = settings::load_center(db).await?.phone;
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
            format!(
                "{}\n{}",
                whose(&k.name, true),
                lines.collect::<Vec<_>>().join("\n")
            )
        });
        let mut text = format!(
            "{BOLD}💰 To'lov eslatmasi\n{}",
            parts.collect::<Vec<_>>().join("\n")
        );
        if all()
            .map(|d| usize::from(d.debt > 0) + usize::from(d.left > 0))
            .sum::<usize>()
            > 1
        {
            let total = all().map(|d| d.debt + d.left).sum();
            text += &format!("\n💸 Jami: {} so'm", sum(total));
        }
        if !phone.is_empty() {
            text += &format!("\n📞 To'lagan bo'lsangiz yoki savol bo'lsa: +998{phone}");
        }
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
async fn open_tills(db: &DatabaseConnection) -> Result<Vec<(branch::Model, till::Till)>, DbErr> {
    let mut out = vec![];
    let list = branch::Entity::find().order_by_asc(branch::Column::Id);
    for b in list.all(db).await? {
        let t = till::count(db, b.id).await?.0;
        if (t.income, t.outgo, t.spent) != (0, 0, 0) {
            out.push((b, t));
        }
    }
    Ok(out)
}
fn till_text(b: &branch::Model, t: &till::Till) -> String {
    let mut text = format!("📍 {}", b.name);
    for (sign, what, amount) in [
        ("🔐", "Oldingi qoldiq", t.opening),
        ("📈", "Naqd tushdi", t.income),
        ("📉", "Naqd qaytarildi", t.outgo),
        ("💸", "Xarajatga berildi", t.spent),
    ] {
        if amount != 0 {
            text += &format!("\n{sign} {what}: {} so'm", sum(amount));
        }
    }
    text + &format!("\n💰 Kassada bo'lishi kerak: {} so'm", sum(t.must))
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
        let (owners, clerks) = keepers(db, Area::Kassa, 2).await?;
        for (b, t) in &open {
            let here = |own: &Option<i64>| own.is_none_or(|x| x == b.id);
            let mut to: BTreeSet<i64> = clerks.iter().filter(|c| here(&c.1)).map(|c| c.0).collect();
            if to.is_empty() {
                to = owners.iter().map(|c| c.0).collect();
            }
            for c in to {
                letters.entry(c).or_default().push(till_text(b, t));
            }
        }
    }
    for (to, lines) in letters {
        let key = format!("kassa:{to}");
        if get(db, &key).await? == Some(today) {
            continue;
        }
        let text = format!(
            "{BOLD}⚠️ Kassa hali yopilmagan\n\n{}\n\nPulni sanab, kassani yoping.",
            lines.join("\n\n")
        );
        let page = bot.open("Kassani yopish", "/kassa");
        send(db, bot, to, &[(key, today)], &text, page, now).await?;
    }
    put(db, DONE, today).await
}

/// Xodimning chati va filiali. Filiali bo'sh bo'lsa, hammasiga qaraydi.
type Desk = (i64, Option<i64>);
/// Botga ulangan rahbarlar va shu ruxsati bor boshqa xodimlar.
async fn keepers(
    db: &DatabaseConnection,
    area: Area,
    level: u8,
) -> Result<(Vec<Desk>, Vec<Desk>), DbErr> {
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
        if owner || parse_can(&r.can).get(&area).is_some_and(|v| *v >= level) {
            let chats = notice::staff_chats(db, p.id).await?;
            let list = if owner { &mut owners } else { &mut clerks };
            list.extend(chats.into_iter().map(|c| (c, p.branch_id)));
        }
    }
    Ok((owners, clerks))
}

/// Muzlatishning oxirgi kuni ertaga: ota-onaga va filialda muzlatadigan xodimga (bo'lmasa rahbarga).
pub async fn thaws(db: &DatabaseConnection, bot: &Bot, now: DateTime<Utc>) -> Result<(), Fail> {
    const DONE: &str = "eslatma:muzlatish";
    let (day, time) = tashkent(now);
    let today = stamp(day);
    if !("10:00".."20:00").contains(&time.as_str()) || get(db, DONE).await? == Some(today) {
        return Ok(());
    }
    let (last, back) = (day + Days::new(1), day + Days::new(2));
    // Ketma-ket yana muzlatilgan bo'lsa, hali qaytmaydi.
    let longer = pause::Entity::find()
        .select_only()
        .column(pause::Column::EnrollId)
        .filter(pause::Column::FromDay.eq(back))
        .into_query();
    let ends = pause::Entity::find()
        .select_only()
        .column(pause::Column::EnrollId)
        .filter(pause::Column::ToDay.eq(last))
        .into_query();
    let rows = enroll::Entity::find()
        .filter(enroll::Column::Id.in_subquery(ends))
        .filter(enroll::Column::Id.not_in_subquery(longer))
        .filter(enroll::Column::ToDay.is_null())
        .order_by_asc(enroll::Column::Id)
        .all(db)
        .await?;
    let mut letters: Vec<(i64, &str, String)> = vec![];
    if !rows.is_empty() {
        let kids = student::Entity::find()
            .filter(student::Column::Id.is_in(rows.iter().map(|e| e.student_id)))
            .filter(student::Column::ArchivedAt.is_null())
            .all(db)
            .await?;
        let rooms = study_group::Entity::find()
            .filter(study_group::Column::Id.is_in(rows.iter().map(|e| e.group_id)))
            .all(db)
            .await?;
        let phones = kids.iter().filter_map(|k| k.parent_phone.as_deref());
        let chats = chat::Entity::find()
            .filter(chat::Column::Phone.is_in(phones))
            .filter(chat::Column::OffAt.is_null())
            .all(db)
            .await?;
        let (owners, clerks) = keepers(db, Area::Muzlat, 1).await?;
        let from = day_text(back);
        let mut staff: BTreeMap<i64, Vec<String>> = BTreeMap::new();
        let mut parents: BTreeMap<i64, Vec<String>> = BTreeMap::new();
        for e in &rows {
            let kid = kids.iter().find(|k| k.id == e.student_id);
            let group = rooms.iter().find(|g| g.id == e.group_id);
            let (Some(k), Some(g)) = (kid, group) else {
                continue;
            };
            for c in chats
                .iter()
                .filter(|c| k.parent_phone.as_ref() == Some(&c.phone))
            {
                let text = format!("{}\n📚 {}", whose(&k.name, true), g.name);
                parents.entry(c.telegram_id).or_default().push(text);
            }
            let here = |d: &&Desk| d.1.is_none_or(|b| b == g.branch_id);
            let mut to: BTreeSet<i64> = clerks.iter().filter(here).map(|d| d.0).collect();
            if to.is_empty() {
                to = owners.iter().map(|d| d.0).collect();
            }
            for c in to {
                let line = format!("👤 {}, {}", k.name, g.name);
                staff.entry(c).or_default().push(line);
            }
        }
        for (to, lines) in parents {
            let text = format!(
                "{BOLD}🔔 Darslar yana boshlanadi\n{}\n📆 {from} kunidan kutamiz",
                lines.join("\n")
            );
            letters.push((to, "muz", text));
        }
        for (to, lines) in staff {
            let text = format!(
                "{BOLD}🔔 Muzlatish tugayapti\n\n{}\n\n📆 {from} kunidan yana davomat va to'lov hisoblanadi.",
                lines.join("\n")
            );
            letters.push((to, "muz-ish", text));
        }
    }
    for (to, kind, text) in letters {
        let key = format!("{kind}:{to}");
        if get(db, &key).await? == Some(today) {
            continue;
        }
        send(db, bot, to, &[(key, today)], &text, None, now).await?;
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
    let people = staff::Entity::find().all(db).await?;
    let teacher = |id: i64| {
        let found = people.iter().find(|p| p.id == id);
        found.map_or("", |p| p.name.as_str())
    };
    let late: Vec<String> = lessons
        .iter()
        .filter(|(c, s)| s.end <= time && !marked(c.id))
        .map(|(c, _)| format!("{} ({})", c.name, teacher(c.teacher_id)))
        .collect();
    let marks = came(db, day, lessons.iter().map(|(c, _)| c.id)).await?;
    let count = |kind| marks.iter().filter(|m| m.2 == kind).count();
    let on = |day: NaiveDate| Condition::all().add(receipt::Column::Day.eq(day));
    let income = money::income(db, on(day)).await?;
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
    let mut lines = vec![
        format!("{BOLD}📊 Kunlik hisobot"),
        format!("📆 {}\n", long_day(day)),
        format!("{BOLD}📚 Darslar"),
    ];
    if lessons.is_empty() {
        lines.push("Bugun dars yo'q".into());
    } else {
        let all = lessons.len();
        lines.push(format!("{all} ta dars, {done} tasida davomat belgilangan"));
    }
    if !late.is_empty() {
        lines.push(format!("⚠️ Davomat belgilanmagan: {}", late.join(", ")));
    }
    if !marks.is_empty() {
        let gone = count(mark::Came::Kelmadi);
        let here = marks.len() - gone;
        let percent = (here * 100 + marks.len() / 2) / marks.len();
        lines.push(format!("✅ Keldi: {here} ({percent}%)"));
        let slow = count(mark::Came::Kechikdi);
        if slow > 0 {
            lines.push(format!("⏰ Shundan kechikdi: {slow}"));
        }
        if gone > 0 {
            lines.push(format!("❌ Kelmadi: {gone}"));
        }
        let absent = marks.iter().filter(|m| m.2 == mark::Came::Kelmadi);
        for (group, name, _, reason) in absent.take(20) {
            let found = lessons.iter().find(|(c, _)| c.id == *group);
            let group = found.map_or("", |(c, _)| &c.name);
            let why = if reason.is_empty() {
                "sababi noma'lum"
            } else {
                reason
            };
            lines.push(format!("    {name}, {group} ({why})"));
        }
        if gone > 20 {
            lines.push(format!("    va yana {}", gone - 20));
        }
    }
    lines.push(format!("\n{BOLD}💰 Pul"));
    lines.push(format!("📈 To'lov tushdi: {} so'm", sum(income)));
    let methods = list_item::Entity::find()
        .filter(list_item::Column::List.eq("methods"))
        .order_by_asc(list_item::Column::Position);
    for m in methods.all(db).await? {
        let part = money::income(db, on(day).add(receipt::Column::MethodId.eq(m.id))).await?;
        if part != 0 {
            lines.push(format!("    {}: {} so'm", m.name, sum(part)));
        }
    }
    if spent != 0 {
        lines.push(format!(
            "📉 Xarajat (maoshdan tashqari): {} so'm",
            sum(spent)
        ));
    }
    let yesterday = money::income(db, on(day - Days::new(1))).await?;
    lines.push(format!("📌 Kecha tushgani: {} so'm", sum(yesterday)));
    let first = day.with_day(1).unwrap_or(day);
    let month = Condition::all().add(receipt::Column::Day.between(first, day));
    let month = money::income(db, month).await?;
    lines.push(format!("📌 Shu oyda jami: {} so'm", sum(month)));
    let mut debts = money::dues(db, None).await?;
    debts.retain(|d| d.debt > 0);
    if !debts.is_empty() {
        let people: BTreeSet<i64> = debts.iter().map(|d| d.student_id).collect();
        let total = debts.iter().map(|d| d.debt).sum();
        lines.push(format!(
            "❗️ Muddati o'tgan qarz: {} so'm, {} o'quvchi",
            sum(total),
            people.len()
        ));
    }
    let open = open_tills(db).await?;
    if !open.is_empty() {
        let names: Vec<&str> = open.iter().map(|(b, _)| b.name.as_str()).collect();
        lines.push(format!("⚠️ Kassa yopilmagan: {}", names.join(", ")));
    }
    let from = midnight(day);
    let pupils = student::Entity::find()
        .filter(student::Column::CreatedAt.gte(from))
        .count(db)
        .await?;
    let leads = lead::Entity::find()
        .filter(lead::Column::CreatedAt.gte(from))
        .count(db)
        .await?;
    if pupils + leads > 0 {
        lines.push(format!("\n{BOLD}👥 Yangi odamlar"));
        for (sign, what, n) in [("📥", "Lid", leads), ("🎓", "O'quvchi", pupils)] {
            if n > 0 {
                lines.push(format!("{sign} {what}: {n}"));
            }
        }
    }
    let text = lines.join("\n");
    // Telegram chegarasi 4096 belgi, guruhlar ko'p bo'lsa ham sig'sin.
    Ok(Some(text.chars().take(3900).collect()))
}
