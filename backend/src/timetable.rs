//! Jadval hisobi: qaysi kuni dars bor, kim band, qayerga ko'chirsa bo'ladi. Bazaga murojaat yo'q:
//! bugun va soat ham tashqaridan beriladi, shuning uchun hamma qoida shu yerda sinaladi.
use std::collections::{BTreeMap, BTreeSet};

use chrono::{DateTime, Datelike, Days, FixedOffset, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::entity::{group_plan, holiday, lesson_change, lesson_move};

/// Server UTC'da ishlaydi, markaz esa Toshkentda: yarim tundan 05:00 gacha sana farq qiladi.
/// Toshkentda shu kun boshlangan payt.
pub fn midnight(day: NaiveDate) -> DateTime<Utc> {
    // Imkonsiz yil hisobdan chiqib ketmasin.
    let year = |y| NaiveDate::from_ymd_opt(y, 1, 1).expect("yil boshi");
    let day = day.clamp(year(1), year(9999));
    day.and_time(chrono::NaiveTime::MIN).and_utc() - chrono::Duration::hours(5)
}
pub fn tashkent(at: DateTime<Utc>) -> (NaiveDate, String) {
    let local = at.with_timezone(&FixedOffset::east_opt(5 * 3600).expect("UTC+5"));
    (local.date_naive(), local.format("%H:%M").to_string())
}
pub fn today() -> NaiveDate {
    tashkent(Utc::now()).0
}
pub fn plus(day: NaiveDate, n: u64) -> NaiveDate {
    day.checked_add_days(Days::new(n)).unwrap_or(NaiveDate::MAX)
}

pub const WEEK: [&str; 7] = ["Du", "Se", "Cho", "Pa", "Ju", "Sha", "Yak"];
const MONTHS: [&str; 12] = [
    "yanvar", "fevral", "mart", "aprel", "may", "iyun", "iyul", "avgust", "sentabr", "oktabr",
    "noyabr", "dekabr",
];
/// "05.01.2026"
pub fn day_text(d: NaiveDate) -> String {
    d.format("%d.%m.%Y").to_string()
}
/// "05.01.2026, dushanba"
pub fn long_day(d: NaiveDate) -> String {
    const DAYS: [&str; 7] = [
        "dushanba",
        "seshanba",
        "chorshanba",
        "payshanba",
        "juma",
        "shanba",
        "yakshanba",
    ];
    let name = DAYS[d.weekday().num_days_from_monday() as usize];
    format!("{}, {name}", day_text(d))
}
/// "yanvar 2026"
pub fn month_text(d: NaiveDate) -> String {
    format!("{} {}", MONTHS[d.month0() as usize], d.year())
}
fn minutes(time: &str) -> i32 {
    let (h, m) = time.split_once(':').unwrap_or_default();
    h.parse().unwrap_or(0) * 60 + m.parse().unwrap_or(0)
}
fn clock(minutes: i32) -> String {
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}
/// "09:30". Matn bo'lib solishtirsa ham tartibi to'g'ri chiqadi.
pub fn valid_time(time: &str) -> bool {
    let b = time.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && [0, 1, 3, 4].iter().all(|i| b[*i].is_ascii_digit())
        && &time[..2] < "24"
        && &time[3..] < "60"
}

/// Bir darsning vaqti va xonasi.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
pub struct Slot {
    pub day: NaiveDate,
    /// "09:00"
    pub start: String,
    pub end: String,
    pub room_id: i64,
}
impl Slot {
    fn meets(&self, other: &Slot) -> bool {
        self.day == other.day && self.start < other.end && other.start < self.end
    }
}

/// `from` kunidan keyingi versiyagacha amal qiladigan doimiy jadval.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Plan {
    pub from: NaiveDate,
    /// "135": dushanba, chorshanba, juma
    pub days: String,
    pub start: String,
    pub end: String,
    pub room_id: i64,
}
impl From<group_plan::Model> for Plan {
    fn from(p: group_plan::Model) -> Self {
        Self {
            from: p.from_day,
            days: p.days,
            start: p.start,
            end: p.end,
            room_id: p.room_id,
        }
    }
}
impl Plan {
    pub fn on(&self, d: NaiveDate) -> bool {
        let n = d.weekday().number_from_monday().to_string();
        self.days.contains(&n)
    }
    pub fn same(&self, o: &Plan) -> bool {
        (&self.days, &self.start, &self.end, self.room_id) == (&o.days, &o.start, &o.end, o.room_id)
    }
}

#[derive(Clone, Debug)]
pub struct Class {
    pub id: i64,
    pub name: String,
    pub branch_id: i64,
    pub teacher_id: i64,
    /// Boshlanish kuni bo'yicha tartiblangan
    pub plans: Vec<Plan>,
}
impl Class {
    pub fn plan_on(&self, d: NaiveDate) -> Option<&Plan> {
        self.plans.iter().rev().find(|p| p.from <= d)
    }
    /// `from` dan amal qiladigan yangi jadval. Undan keyingi versiyalar bekor bo'ladi.
    pub fn set_plan(&mut self, plan: Plan) {
        self.plans.retain(|p| p.from < plan.from);
        if !self.plans.last().is_some_and(|p| p.same(&plan)) {
            self.plans.push(plan);
        }
    }
}

/// Nima band: xona yoki o'qituvchi, qaysi guruh bilan.
#[derive(Clone, Copy, Debug)]
pub enum Busy<'a> {
    Room(&'a Class),
    Teacher(&'a Class),
}

/// Davomati, bahosi yoki vazifasi kiritilgan dars.
#[derive(Clone, Debug)]
pub struct Held {
    pub slot: Slot,
    /// Davomat kiritilgan (faqat vazifa emas)
    pub marked: bool,
}

pub struct Table {
    pub today: NaiveDate,
    pub now: String,
    pub classes: Vec<Class>,
    pub moves: Vec<lesson_move::Model>,
    /// Bekor qilingan va qo'shimcha darslar
    pub changes: Vec<lesson_change::Model>,
    pub holidays: Vec<holiday::Model>,
    /// Filialdagi ishlayotgan xonalar
    pub rooms: BTreeMap<i64, Vec<i64>>,
    /// O'tilgan darslar. Keyin jadval yoki bayram o'zgarsa ham joyida qoladi
    pub held: BTreeMap<(i64, NaiveDate), Held>,
    /// Guruhda hozir o'qiyotganlar
    pub members: BTreeMap<i64, BTreeSet<i64>>,
}

impl Table {
    pub fn class(&self, id: i64) -> Option<&Class> {
        self.classes.iter().find(|c| c.id == id)
    }
    /// Bugundan keyin shu xonada darsi bor guruh.
    pub fn uses_room(&self, room: i64) -> Option<&str> {
        let plan = |c: &&Class| {
            let now = c.plan_on(self.today);
            c.plans
                .iter()
                .filter(|p| p.from > self.today)
                .chain(now)
                .any(|p| p.room_id == room)
        };
        let by_move = self
            .moves
            .iter()
            .find(|m| m.room_id == room && m.to_day >= self.today)
            .and_then(|m| self.class(m.group_id));
        let mut extra = self.changes.iter().filter(|x| x.extra);
        let by_extra = extra
            .find(|x| x.room_id == room && x.day >= self.today)
            .and_then(|x| self.class(x.group_id));
        self.classes
            .iter()
            .find(plan)
            .or(by_move)
            .or(by_extra)
            .map(|c| c.name.as_str())
    }
    pub fn holiday(&self, d: NaiveDate) -> Option<&holiday::Model> {
        self.holidays
            .iter()
            .find(|h| h.from_day <= d && d <= h.to_day)
    }
    pub fn move_to(&self, class: i64, d: NaiveDate) -> Option<&lesson_move::Model> {
        self.moves
            .iter()
            .find(|m| m.group_id == class && m.to_day == d)
    }
    pub fn move_from(&self, class: i64, d: NaiveDate) -> Option<&lesson_move::Model> {
        self.moves
            .iter()
            .find(|m| m.group_id == class && m.from_day == d)
    }
    fn change(&self, class: i64, d: NaiveDate, extra: bool) -> Option<&lesson_change::Model> {
        self.changes
            .iter()
            .find(|x| x.group_id == class && x.day == d && x.extra == extra)
    }
    /// Shu kungi dars bekor qilingan.
    pub fn off(&self, class: i64, d: NaiveDate) -> Option<&lesson_change::Model> {
        self.change(class, d, false)
    }
    pub fn extra(&self, class: i64, d: NaiveDate) -> Option<&lesson_change::Model> {
        self.change(class, d, true)
    }
    /// Doimiy jadval bo'yicha, ko'chirishlarni hisobga olmay.
    fn planned(&self, c: &Class, d: NaiveDate) -> Option<Slot> {
        let p = c.plan_on(d).filter(|p| p.on(d))?;
        Some(Slot {
            day: d,
            start: p.start.clone(),
            end: p.end.clone(),
            room_id: p.room_id,
        })
    }
    /// Shu kungi haqiqiy dars. Bayramda dars yo'q.
    pub fn lesson(&self, c: &Class, d: NaiveDate) -> Option<Slot> {
        if let Some(h) = self.held.get(&(c.id, d)) {
            return Some(h.slot.clone());
        }
        if self.holiday(d).is_some() || self.off(c.id, d).is_some() {
            return None;
        }
        self.set(c, d)
    }
    /// Bekor qilinmaganda shu kuni bo'ladigan dars.
    pub fn set(&self, c: &Class, d: NaiveDate) -> Option<Slot> {
        if let Some(m) = self.move_to(c.id, d) {
            return Some(Slot {
                day: d,
                start: m.start.clone(),
                end: m.end.clone(),
                room_id: m.room_id,
            });
        }
        if let Some(x) = self.extra(c.id, d) {
            return Some(Slot {
                day: d,
                start: x.start.clone(),
                end: x.end.clone(),
                room_id: x.room_id,
            });
        }
        if self.move_from(c.id, d).is_some() {
            return None;
        }
        self.planned(c, d)
    }
    /// O'tmay qolgan dars 14 kun ichida ko'chiriladi. Davomati kiritilgani ko'chmaydi.
    pub fn can_move(&self, c: &Class, d: NaiveDate) -> bool {
        plus(d, 14) >= self.today
            && self.lesson(c, d).is_some()
            && !self.held.contains_key(&(c.id, d))
    }

    fn others(&self, c: &Class, d: NaiveDate) -> Vec<(&Class, Slot)> {
        let rest = self.classes.iter().filter(|x| x.id != c.id);
        rest.filter_map(|x| Some((x, self.lesson(x, d)?))).collect()
    }
    fn busy<'a>(c: &Class, slot: &Slot, others: &[(&'a Class, Slot)]) -> Option<Busy<'a>> {
        let over = || others.iter().filter(|(_, s)| s.meets(slot));
        over()
            .find(|(x, _)| x.teacher_id == c.teacher_id)
            .map(|(x, _)| Busy::Teacher(x))
            .or_else(|| {
                over()
                    .find(|(_, s)| s.room_id == slot.room_id)
                    .map(|(x, _)| Busy::Room(x))
            })
    }
    /// Shu vaqtda boshqa guruhda darsi bor o'quvchilar soni.
    pub fn kids(&self, c: &Class, slot: &Slot) -> usize {
        self.kids_in(c, slot, &self.others(c, slot.day))
    }
    fn kids_in(&self, c: &Class, slot: &Slot, others: &[(&Class, Slot)]) -> usize {
        let Some(mine) = self.members.get(&c.id) else {
            return 0;
        };
        let over = others.iter().filter(|(_, s)| s.meets(slot));
        let theirs: BTreeSet<_> = over
            .filter_map(|(x, _)| self.members.get(&x.id))
            .flatten()
            .collect();
        mine.iter().filter(|id| theirs.contains(id)).count()
    }

    fn passed(&self, slot: &Slot) -> bool {
        slot.day == self.today && slot.start <= self.now
    }
    /// Darsni shu joyga ko'chirishga nima xalaqit beradi.
    pub fn move_error(&self, c: &Class, from: NaiveDate, to: &Slot) -> Option<MoveError<'_>> {
        use MoveError::Text;
        let Some(now) = self.lesson(c, from) else {
            return Some(Text(format!(
                "{} kuni bu guruhda dars yo'q",
                day_text(from)
            )));
        };
        if !self.can_move(c, from) {
            return Some(Text("Bu darsni endi ko'chirib bo'lmaydi".into()));
        }
        if *to == now {
            return Some(Text(
                "Hech narsa o'zgarmadi, boshqa kun yoki vaqt tanlang".into(),
            ));
        }
        self.place_error(c, Some(from), to)
    }
    /// Shu joyga dars qo'yishga nima xalaqit beradi. `from`: dars shu kundan ko'chyapti, berilmasa yangi dars.
    pub fn place_error(
        &self,
        c: &Class,
        from: Option<NaiveDate>,
        to: &Slot,
    ) -> Option<MoveError<'_>> {
        use MoveError::Text;
        if to.day < self.today {
            return Some(Text("Yangi kun bugundan oldin bo'lmasin".into()));
        }
        if to.day > plus(self.today, 180) {
            return Some(Text("Ko'pi bilan 6 oy keyingi kun tanlanadi".into()));
        }
        if let Some(h) = self.holiday(to.day) {
            return Some(Text(format!("Bu kun bayram: {}", h.name)));
        }
        if self.off(c.id, to.day).is_some() {
            return Some(Text(
                "Bu kungi dars bekor qilingan, avval uni tiklang".into(),
            ));
        }
        if from != Some(to.day) && self.lesson(c, to.day).is_some() {
            return Some(Text("Bu kuni guruhning o'z darsi bor".into()));
        }
        if self.passed(to) {
            return Some(Text("Bu vaqt o'tib ketgan".into()));
        }
        Self::busy(c, to, &self.others(c, to.day)).map(MoveError::Busy)
    }
    /// O'qituvchi ham, xona ham bo'sh yaqin kunlar.
    pub fn free_days(&self, c: &Class, from: Option<NaiveDate>, like: &Slot) -> Vec<NaiveDate> {
        (0..21)
            .map(|i| plus(self.today, i))
            .filter(|d| Some(*d) != from)
            .filter(|d| {
                let slot = Slot {
                    day: *d,
                    ..like.clone()
                };
                match from {
                    Some(from) => self.move_error(c, from, &slot).is_none(),
                    None => self.place_error(c, None, &slot).is_none(),
                }
            })
            .take(5)
            .collect()
    }
    /// Eng yaqin bo'sh joy: avval bir hafta ichida o'z vaqti va xonasi, topilmasa boshqa vaqt yoki xona.
    pub fn free_slot(
        &self,
        c: &Class,
        from: NaiveDate,
        after: NaiveDate,
        taken: &[NaiveDate],
    ) -> Option<Slot> {
        let now = self.lesson(c, from)?;
        let first = after.max(self.today);
        let days: Vec<_> = (0..21)
            .map(|i| plus(first, i))
            .filter(|d| !taken.contains(d) && self.holiday(*d).is_none())
            .filter(|d| self.lesson(c, *d).is_none() && self.off(c.id, *d).is_none())
            .map(|d| (d, self.others(c, d)))
            .collect();
        let fits = |s: &Slot, others: &[(&Class, Slot)], alone: bool| {
            !self.passed(s)
                && Self::busy(c, s, others).is_none()
                && (!alone || self.kids_in(c, s, others) == 0)
        };
        let own = |alone: bool| {
            days.iter().find_map(|(d, others)| {
                let s = Slot {
                    day: *d,
                    ..now.clone()
                };
                (*d <= plus(first, 6) || !alone)
                    .then_some(s)
                    .filter(|s| fits(s, others, alone))
            })
        };
        if let Some(s) = own(true) {
            return Some(s);
        }
        let (start, long) = (minutes(&now.start), minutes(&now.end) - minutes(&now.start));
        let mut starts: Vec<i32> = (0..23)
            .map(|i| 9 * 60 + i * 30)
            .filter(|t| t + long <= 20 * 60)
            .collect();
        starts.sort_by_key(|t| (t - start).abs());
        let mut rooms = vec![now.room_id];
        let more = self.rooms.get(&c.branch_id).into_iter().flatten();
        rooms.extend(more.filter(|r| **r != now.room_id));
        for (day, others) in &days {
            for start in &starts {
                for room in &rooms {
                    let s = Slot {
                        day: *day,
                        start: clock(*start),
                        end: clock(start + long),
                        room_id: *room,
                    };
                    if fits(&s, others, true) {
                        return Some(s);
                    }
                }
            }
        }
        own(false)
    }
    /// O'z vaqtiga qaytarishga nima xalaqit beradi.
    pub fn undo_error(&self, m: &lesson_move::Model) -> Option<MoveError<'_>> {
        use MoveError::Text;
        let c = self.class(m.group_id)?;
        let day = day_text(m.from_day);
        if self.move_to(c.id, m.from_day).is_some_and(|x| x.id != m.id) {
            return Some(Text(format!(
                "{day} kuniga boshqa dars ko'chirilgan, avval uni qaytaring"
            )));
        }
        if self.extra(c.id, m.from_day).is_some() {
            return Some(Text(format!(
                "{day} kuniga qo'shimcha dars qo'yilgan, avval uni bekor qiling"
            )));
        }
        if let Some(h) = self.holiday(m.from_day) {
            return Some(Text(format!("{day} endi bayram: {}", h.name)));
        }
        if m.from_day < self.today {
            return None;
        }
        let slot = self.planned(c, m.from_day)?;
        Self::busy(c, &slot, &self.others(c, m.from_day)).map(MoveError::Busy)
    }

    /// Bekor qilingan darsni tiklashga nima xalaqit beradi.
    pub fn restore_error(&self, x: &lesson_change::Model) -> Option<MoveError<'_>> {
        use MoveError::Text;
        if plus(x.day, 14) < self.today {
            return Some(Text("Bu darsni endi tiklab bo'lmaydi".into()));
        }
        if let Some(h) = self.holiday(x.day) {
            return Some(Text(format!("Bu kun bayram: {}", h.name)));
        }
        let c = self.class(x.group_id)?;
        let slot = self.set(c, x.day).filter(|_| x.day >= self.today)?;
        Self::busy(c, &slot, &self.others(c, x.day)).map(MoveError::Busy)
    }

    /// Guruhning `from` dan keyingi doimiy jadvali va ko'chirilgan darslari boshqalar bilan to'qnashadimi.
    pub fn clash(&self, c: &Class, from: NaiveDate) -> Option<Busy<'_>> {
        let spans = |x: &Class| -> Vec<(Plan, Option<NaiveDate>)> {
            let next = |i: usize| x.plans.get(i + 1).map(|p: &Plan| p.from);
            let all = x.plans.iter().cloned().enumerate();
            all.map(|(i, p)| (p, next(i)))
                .filter(|(_, till)| till.is_none_or(|t| t > from))
                .collect()
        };
        let mine = spans(c);
        for x in self.classes.iter().filter(|x| x.id != c.id) {
            for (a, a_till) in &mine {
                for (b, b_till) in spans(x) {
                    let start = a.from.max(b.from).max(from);
                    let apart = [*a_till, b_till].iter().flatten().any(|t| *t <= start);
                    let day = a.days.chars().any(|d| b.days.contains(d));
                    if apart || !day || a.start >= b.end || b.start >= a.end {
                        continue;
                    }
                    if x.teacher_id == c.teacher_id {
                        return Some(Busy::Teacher(x));
                    }
                    if a.room_id == b.room_id {
                        return Some(Busy::Room(x));
                    }
                }
            }
        }
        // Bir martalik o'zgarishlar: ikkala tomonniki ham.
        let extra = self.changes.iter().filter(|x| x.extra).map(|x| x.day);
        let moved = self.moves.iter().map(|m| m.to_day);
        moved
            .chain(extra)
            .filter(|d| *d >= from)
            .find_map(|d| Self::busy(c, &self.lesson(c, d)?, &self.others(c, d)))
    }
    /// Yangi jadval ko'chirilgan dars ustiga tushmasin.
    pub fn plan_error(&self, class: i64, plan: &Plan) -> Option<String> {
        if plan.from < self.today {
            return Some("Yangi jadval bugundan oldin boshlanmasin".into());
        }
        let mut extra = self.changes.iter().filter(|x| x.extra);
        if let Some(x) = extra.find(|x| x.group_id == class && x.day >= plan.from && plan.on(x.day))
        {
            return Some(format!(
                "{} kuniga qo'shimcha dars qo'yilgan, avval uni bekor qiling",
                day_text(x.day)
            ));
        }
        self.moves
            .iter()
            .filter(|m| m.group_id == class && m.from_day < plan.from && m.to_day >= plan.from)
            .find(|m| plan.on(m.to_day))
            .map(|m| {
                format!(
                    "{} kuniga ko'chirilgan dars bor, avval uni qaytaring",
                    day_text(m.to_day)
                )
            })
    }
}

#[derive(Debug)]
pub enum MoveError<'a> {
    Text(String),
    Busy(Busy<'a>),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> NaiveDate {
        text.parse().unwrap()
    }
    fn plan(from: &str, days: &str, start: &str, end: &str, room_id: i64) -> Plan {
        Plan {
            from: d(from),
            days: days.into(),
            start: start.into(),
            end: end.into(),
            room_id,
        }
    }
    fn slot(day: &str, start: &str, end: &str, room_id: i64) -> Slot {
        Slot {
            day: d(day),
            start: start.into(),
            end: end.into(),
            room_id,
        }
    }
    fn class(id: i64, teacher_id: i64, plan: Plan) -> Class {
        Class {
            id,
            name: format!("G{id}"),
            branch_id: 1,
            teacher_id,
            plans: vec![plan],
        }
    }
    fn moved(id: i64, group_id: i64, from: &str, to: Slot) -> lesson_move::Model {
        lesson_move::Model {
            id,
            group_id,
            from_day: d(from),
            to_day: to.day,
            start: to.start,
            end: to.end,
            room_id: to.room_id,
            reason: String::new(),
            who: String::new(),
            at: Utc::now(),
            cancelled_at: None,
        }
    }
    fn holiday(from: &str, to: &str) -> holiday::Model {
        holiday::Model {
            id: 1,
            name: "Navro'z".into(),
            from_day: d(from),
            to_day: d(to),
            archived_at: None,
        }
    }
    /// 2027-03-01 dushanba. 1-guruh Du-Cho-Ju 09:00, 2-guruh shu kunlari 11:00, ikkalasi 1-xonada.
    fn table() -> Table {
        Table {
            today: d("2027-03-01"),
            now: "08:00".into(),
            classes: vec![
                class(1, 10, plan("2027-01-01", "135", "09:00", "10:30", 1)),
                class(2, 20, plan("2027-01-01", "135", "11:00", "12:30", 1)),
            ],
            moves: vec![],
            changes: vec![],
            holidays: vec![],
            held: BTreeMap::new(),
            rooms: BTreeMap::from([(1, vec![1, 2])]),
            members: BTreeMap::from([(1, BTreeSet::from([5, 6])), (2, BTreeSet::from([6]))]),
        }
    }
    fn text(e: Option<MoveError>) -> String {
        match e {
            None => String::new(),
            Some(MoveError::Text(t)) => t,
            Some(MoveError::Busy(Busy::Room(c))) => format!("xona {}", c.id),
            Some(MoveError::Busy(Busy::Teacher(c))) => format!("o'qituvchi {}", c.id),
        }
    }

    #[test]
    fn tashkent_day_starts_before_utc() {
        let at = "2027-02-28T19:30:00Z".parse().unwrap();
        assert_eq!(tashkent(at), (d("2027-03-01"), "00:30".into()));
        assert!(valid_time("09:05") && valid_time("23:59"));
        for bad in ["24:00", "9:05", "09:60", "09-05", "", "0a:00", "ў9:0"] {
            assert!(!valid_time(bad), "{bad}");
        }
    }

    #[test]
    fn a_moved_lesson_leaves_its_day() {
        let mut t = table();
        let to = slot("2027-03-04", "18:00", "19:30", 2);
        assert_eq!(text(t.move_error(&t.classes[0], d("2027-03-03"), &to)), "");
        t.moves.push(moved(1, 1, "2027-03-03", to.clone()));
        let c = &t.classes[0];
        assert!(t.lesson(c, d("2027-03-03")).is_none());
        assert_eq!(t.lesson(c, d("2027-03-04")), Some(to));
        assert_eq!(text(t.undo_error(&t.moves[0])), "");
        // Bo'shagan joyiga boshqa darsi ko'chsa, qaytib bo'lmaydi.
        let back = slot("2027-03-03", "09:00", "10:30", 1);
        t.moves.push(moved(2, 1, "2027-03-05", back));
        assert!(text(t.undo_error(&t.moves[0])).contains("03.03."));
    }

    fn change(id: i64, group_id: i64, extra: bool, at: Slot) -> lesson_change::Model {
        lesson_change::Model {
            id,
            group_id,
            day: at.day,
            extra,
            start: at.start,
            end: at.end,
            room_id: at.room_id,
            reason: String::new(),
            who: String::new(),
            at: Utc::now(),
            cancelled_at: None,
        }
    }
    #[test]
    fn a_cancelled_lesson_frees_its_place() {
        let mut t = table();
        let (day, own) = (d("2027-03-03"), slot("2027-03-03", "09:00", "10:30", 1));
        t.changes.push(change(1, 1, false, own.clone()));
        assert!(t.lesson(&t.classes[0], day).is_none());
        // Kelasi hafta joyida, bekor qilingan kunga esa boshqa dars qo'yilmaydi.
        assert!(t.lesson(&t.classes[0], d("2027-03-10")).is_some());
        let later = slot("2027-03-03", "15:00", "16:00", 1);
        let from = d("2027-03-05");
        assert!(text(t.move_error(&t.classes[0], from, &later)).contains("bekor"));
        assert!(!t.free_days(&t.classes[0], None, &own).contains(&day));
        assert_eq!(text(t.restore_error(&t.changes[0])), "");
        // Bo'shagan xonani boshqa guruh oldi: endi tiklab bo'lmaydi.
        assert_eq!(text(t.place_error(&t.classes[1], Some(day), &own)), "");
        t.moves.push(moved(1, 2, "2027-03-03", own));
        assert_eq!(text(t.restore_error(&t.changes[0])), "xona 2");
    }
    #[test]
    fn an_extra_lesson_takes_a_place() {
        let mut t = table();
        let to = slot("2027-03-02", "09:00", "10:30", 1);
        assert_eq!(text(t.place_error(&t.classes[0], None, &to)), "");
        let own = slot("2027-03-03", "15:00", "16:00", 1);
        let e = text(t.place_error(&t.classes[0], None, &own));
        assert!(e.contains("o'z darsi bor"), "{e}");
        t.changes.push(change(1, 1, true, to.clone()));
        assert_eq!(t.lesson(&t.classes[0], to.day), Some(to.clone()));
        assert_eq!(text(t.place_error(&t.classes[1], None, &to)), "xona 1");
        assert!(t.uses_room(1).is_some());
        let e = t.plan_error(1, &plan("2027-03-02", "24", "09:00", "10:30", 1));
        assert!(e.unwrap().contains("qo'shimcha"));
        // Ko'chirilgan darsning eski kuniga qo'yilgani ham ko'rinadi.
        t.moves.push(moved(
            1,
            1,
            "2027-03-03",
            slot("2027-03-04", "09:00", "10:30", 1),
        ));
        t.changes.push(change(2, 1, true, own.clone()));
        assert_eq!(t.lesson(&t.classes[0], own.day), Some(own));
        assert!(text(t.undo_error(&t.moves[0])).contains("qo'shimcha"));
    }

    #[test]
    fn a_held_lesson_stays() {
        let mut t = table();
        let kept = slot("2027-03-01", "09:00", "10:30", 1);
        let held = Held {
            slot: kept.clone(),
            marked: true,
        };
        t.held.insert((1, kept.day), held);
        let c = t.classes[0].clone();
        assert!(!t.can_move(&c, kept.day));
        assert!(t.can_move(&t.classes[1], kept.day));
        // Keyin bayram qo'yilsa ham, jadval o'zgarsa ham o'tilgan dars o'chmaydi.
        t.holidays.push(holiday("2027-03-01", "2027-03-01"));
        t.classes[0].set_plan(plan("2027-03-01", "246", "09:00", "10:30", 1));
        assert_eq!(t.lesson(&t.classes[0], kept.day), Some(kept.clone()));
        assert_eq!(t.lesson(&t.classes[1], kept.day), None);
        // Uning kuniga boshqa dars ko'chmaydi.
        t.holidays.clear();
        let e = t.move_error(&t.classes[0], d("2027-03-02"), &kept);
        assert!(text(e).contains("o'z darsi"));
    }

    #[test]
    fn refuses_bad_places() {
        let mut t = table();
        t.holidays.push(holiday("2027-03-09", "2027-03-10"));
        let from = d("2027-03-03");
        for (to, want) in [
            (slot("2027-03-01", "11:30", "12:00", 2), "o'z darsi"),
            (slot("2027-02-28", "09:00", "10:00", 1), "oldin"),
            (slot("2027-03-05", "18:00", "19:00", 2), "o'z darsi"),
            (slot("2027-03-09", "09:00", "10:30", 1), "Navro'z"),
            (slot("2027-03-03", "09:00", "10:30", 1), "o'zgarmadi"),
            (slot("2027-03-03", "11:30", "13:00", 1), "xona 2"),
            (slot("2028-03-02", "09:00", "10:30", 1), "6 oy"),
        ] {
            let got = text(t.move_error(&t.classes[0], from, &to));
            assert!(got.contains(want), "{to:?}: {got}");
        }
        // O'z kunida boshqa vaqt va boshqa xona bo'ladi, dars tugagan daqiqada boshlansa ham.
        let edge = slot("2027-03-03", "12:30", "14:00", 1);
        assert_eq!(text(t.move_error(&t.classes[0], from, &edge)), "");
        // O'tib ketgan soat, eski va yo'q dars.
        let c = &t.classes[0];
        let past = slot("2027-03-01", "07:00", "08:30", 2);
        assert!(text(t.move_error(c, d("2027-03-01"), &past)).contains("o'tib ketgan"));
        let to = slot("2027-03-02", "09:00", "10:30", 1);
        assert!(text(t.move_error(c, d("2027-02-12"), &to)).contains("endi"));
        assert_eq!(text(t.move_error(c, d("2027-02-15"), &to)), "");
        assert!(text(t.move_error(c, d("2027-03-02"), &to)).contains("dars yo'q"));
        assert!(!t.can_move(c, d("2027-03-10")), "bayramda dars yo'q");
        // Bir o'qituvchi ikki xonada bo'la olmaydi.
        t.classes[1].teacher_id = 10;
        let other = slot("2027-03-03", "11:30", "13:00", 2);
        assert_eq!(
            text(t.move_error(&t.classes[0], from, &other)),
            "o'qituvchi 2"
        );
        assert_eq!(t.kids(&t.classes[0], &other), 1);
    }

    #[test]
    fn suggests_the_nearest_free_place() {
        let mut t = table();
        let (from, after) = (d("2027-03-03"), d("2027-03-06"));
        let c = t.classes[0].clone();
        let days = t.free_days(&c, Some(from), &t.lesson(&c, from).unwrap());
        assert_eq!(days[..2], [d("2027-03-02"), d("2027-03-04")]);
        let first = t.free_slot(&c, from, after, &[]).unwrap();
        assert_eq!(first, slot("2027-03-06", "09:00", "10:30", 1));
        let second = t.free_slot(&c, from, after, &[first.day]).unwrap();
        assert_eq!(second.day, d("2027-03-07"));
        // Hamma bo'sh kuni o'z vaqti band: yaqinroq vaqt yoki boshqa xona.
        let busy = plan("2027-01-01", "246", "08:00", "10:00", 1);
        t.classes.push(class(3, 30, busy.clone()));
        t.classes.push(class(
            4,
            40,
            Plan {
                days: "7".into(),
                ..busy
            },
        ));
        let got = t.free_slot(&c, from, after, &[]).unwrap();
        assert_eq!(got, slot("2027-03-06", "09:00", "10:30", 2));
        // O'quvchisi band vaqt oxirgi navbatda.
        t.members.insert(3, BTreeSet::from([5]));
        let got = t.free_slot(&c, from, after, &[]).unwrap();
        assert_eq!(got, slot("2027-03-06", "10:00", "11:30", 1));
    }

    #[test]
    fn a_new_plan_keeps_old_lessons() {
        let mut t = table();
        let new = plan("2027-03-15", "246", "17:00", "18:30", 2);
        assert!(t.plan_error(1, &new).is_none());
        assert!(
            t.plan_error(1, &plan("2027-02-28", "2", "09:00", "10:00", 1))
                .is_some()
        );
        // Yangi jadval kuniga ko'chirilgan eski dars bilan ustma-ust tushmaydi.
        let to = slot("2027-03-16", "09:00", "10:30", 2);
        t.moves.push(moved(1, 1, "2027-03-12", to));
        assert!(t.plan_error(1, &new).unwrap().contains("16.03."));
        t.moves.clear();

        let old = t.classes[0].plans[0].clone();
        t.classes[0].set_plan(new.clone());
        let c = &t.classes[0];
        assert!(t.lesson(c, d("2027-03-12")).is_some());
        assert!(t.lesson(c, d("2027-03-15")).is_none());
        assert_eq!(t.lesson(c, d("2027-03-16")).unwrap().room_id, 2);
        // Oldingisiga qaytarilsa, bitta versiya qoladi.
        let back = Plan {
            from: new.from,
            ..old
        };
        t.classes[0].set_plan(back);
        assert_eq!(t.classes[0].plans.len(), 1);
    }

    #[test]
    fn finds_clashes_with_plans_and_moves() {
        let mut t = table();
        let now = t.today;
        assert!(t.clash(&t.classes[0], now).is_none());
        let new = |p: Plan, teacher: i64| class(0, teacher, p);
        let same = new(plan("2027-03-01", "3", "10:00", "11:00", 1), 99);
        assert!(matches!(t.clash(&same, now), Some(Busy::Room(_))));
        let teacher = new(plan("2027-03-01", "3", "10:00", "11:00", 2), 10);
        assert!(matches!(t.clash(&teacher, now), Some(Busy::Teacher(c)) if c.id == 1));
        // 1-guruh 15-martdan boshqa jadvalga o'tadi: undan keyin joyi bo'sh, ungacha band.
        t.classes[0].set_plan(plan("2027-03-15", "2", "17:00", "18:00", 2));
        let p = plan("2027-03-15", "3", "09:00", "10:00", 1);
        assert!(t.clash(&new(p.clone(), 99), d("2027-03-15")).is_none());
        let early = Plan {
            from: d("2027-03-08"),
            ..p
        };
        assert!(t.clash(&new(early, 99), d("2027-03-08")).is_some());
        // Ko'chirilgan bitta dars ham joyni band qiladi.
        let to = slot("2027-03-06", "15:00", "16:00", 2);
        t.moves.push(moved(1, 2, "2027-03-05", to));
        let sat = new(plan("2027-03-01", "6", "15:30", "17:00", 2), 99);
        assert!(matches!(t.clash(&sat, now), Some(Busy::Room(c)) if c.id == 2));
    }
}
