//! Botdagi tugmalar: ota-ona, o'quvchi, xodim va mehmon uchun. Ma'lumot kabinetdagi bilan bitta joydan olinadi.
use std::collections::BTreeMap;

use sea_orm::{QueryOrder, entity::prelude::*};
use serde_json::{Value, json};

use crate::{
    audit,
    auth::{Area, parse_can},
    entity::{account, branch, course, enroll, mark, mark::Came, role, staff, student},
    family::{self, Family, Kid},
    groups, journal,
    look::{self, BOLD, Widget, blue, key, quote, whose},
    nudge, settings,
    timetable::{day_text, today},
};

const PLAN: &str = "Dars jadvali";
const VISITS: &str = "Davomat";
const GRADES: &str = "Baholar";
const TASKS: &str = "Uyga vazifa";
const PAY: &str = "To'lov";
const LESSONS: &str = "Bugungi darslar";
const WAGE: &str = "Maoshim";
const CABINET: &str = "Kabinet";
const PARENT: &str = "Ota-onasiman";
const PUPIL: &str = "O'zim o'qiyman";
const ABOUT: &str = "Markaz haqida";

type Write = fn(&Family) -> String;

/// Botga yozgan odam kim: farzandlari va ishlaydigan bo'lsa, xodimligi.
pub struct Person {
    kids: Vec<Kid>,
    /// Xodim va roli
    worker: Option<(staff::Model, role::Model)>,
}
impl Person {
    pub async fn find<C: ConnectionTrait>(db: &C, phone: &str) -> Result<Self, DbErr> {
        let account = account::Entity::find()
            .filter(account::Column::Phone.eq(phone))
            .one(db)
            .await?;
        let worker = match account {
            Some(a) => {
                let own = staff::Entity::find()
                    .filter(staff::Column::AccountId.eq(a.id))
                    .filter(staff::Column::ArchivedAt.is_null())
                    .one(db)
                    .await?;
                match own {
                    Some(w) => role::Entity::find_by_id(w.role_id)
                        .one(db)
                        .await?
                        .map(|r| (w, r)),
                    None => None,
                }
            }
            None => None,
        };
        let kids = family::kids(db, phone).await?;
        Ok(Self { kids, worker })
    }
    pub fn is_owner(&self) -> bool {
        let role = self.worker.as_ref().and_then(|(_, r)| r.key.as_deref());
        role == Some("owner")
    }
    /// Jadvalni saytda ham ko'ra oladigan xodim.
    fn schedule(&self) -> Option<&(staff::Model, role::Model)> {
        self.worker.as_ref().filter(|(_, r)| {
            let can = parse_can(&r.can);
            let sees = |a| can.get(&a).is_some_and(|v| *v >= 1);
            r.key.as_deref() == Some("owner") || sees(Area::Guruhlar) || sees(Area::Davomat)
        })
    }
    /// Stavkasi bor va maoshini saytda ham ko'ra oladigan xodim.
    fn paid(&self) -> Option<&staff::Model> {
        let (w, r) = self.worker.as_ref()?;
        let sees = r.key.as_deref() == Some("owner")
            || parse_can(&r.can).get(&Area::Maosh).is_some_and(|v| *v >= 1);
        (sees && w.pay_kind.is_some()).then_some(w)
    }
    pub fn menu(&self) -> Value {
        let mut rows = vec![];
        if !self.kids.is_empty() {
            rows.push(vec![key('📆', PLAN), key('✅', VISITS)]);
            rows.push(vec![key('⭐', GRADES), key('📝', TASKS)]);
        }
        if self.kids.iter().any(|k| k.parent) {
            rows.push(vec![key('💰', PAY)]);
        }
        let mut work = vec![];
        if self.schedule().is_some() {
            work.push(key('📚', LESSONS));
        }
        if self.paid().is_some() {
            work.push(key('💰', WAGE));
        }
        if !work.is_empty() {
            rows.push(work);
        }
        rows.push(vec![blue(key('🔐', CABINET)), key('ℹ', ABOUT)]);
        json!({"keyboard": rows, "resize_keyboard": true, "is_persistent": true})
    }
    /// Bolaning o'z telefoni yo'q bo'lsa, uning raqami deb onasiniki yoziladi. Kimligini o'zidan so'raymiz.
    pub fn ask_who(&self) -> Option<(String, Value)> {
        let names = self.alone();
        let text = format!(
            "{BOLD}👋 Siz ota-onamisiz yoki o'quvchimisiz?\n\nMarkazda bu raqam shu o'quvchiga yozilgan: {}",
            names.join(", ")
        );
        let keys = json!({"keyboard": [[blue(key('👤', PARENT)), key('🎓', PUPIL)]], "resize_keyboard": true});
        (!names.is_empty()).then_some((text, keys))
    }
    fn alone(&self) -> Vec<&str> {
        let own = self.kids.iter().filter(|k| k.alone);
        own.map(|k| k.name.as_str()).collect()
    }
    /// Raqamni ota-onaga ham yozadi. Ota-ona raqami bor o'quvchiga tegmaydi: bola o'zini ota-ona qila olmaydi.
    pub async fn become_parent<C: ConnectionTrait>(
        &self,
        db: &C,
        phone: &str,
    ) -> Result<(), DbErr> {
        let alone = self.alone();
        if alone.is_empty() {
            return Ok(());
        }
        let own = self.kids.iter().filter(|k| k.alone);
        student::Entity::update_many()
            .col_expr(student::Column::ParentPhone, Expr::value(phone))
            .filter(student::Column::Phone.eq(phone))
            .filter(student::Column::ParentPhone.is_null())
            .filter(student::Column::Id.is_in(own.map(|k| k.id)))
            .filter(student::Column::ArchivedAt.is_null())
            .exec(db)
            .await?;
        let what = format!("O'quvchi: {}", alone.join(", "));
        let change = "Botda \"Ota-onasiman\" dedi: raqam ota-onaga ham yozildi";
        audit::write(db, None, audit::Kind::Edit, what, vec![change.into()]).await
    }
    pub fn hello(&self) -> String {
        let list = |parent: bool| {
            let own = self.kids.iter().filter(|k| k.parent == parent);
            own.map(|k| k.name.as_str()).collect::<Vec<_>>().join(", ")
        };
        let (children, own) = (list(true), list(false));
        if !children.is_empty() {
            format!(
                "{BOLD}🎉 Ulandi\n{}\n\nDavomat, baho, uyga vazifa va to'lov haqida shu yerga yozib turamiz.",
                whose(&children, true)
            )
        } else if !own.is_empty() {
            format!(
                "{BOLD}🎉 Ulandi\n🎓 {own}\n\nBaho, uyga vazifa va dars vaqtini shu yerga yozib turamiz."
            )
        } else if let Some((w, _)) = &self.worker {
            format!(
                "{BOLD}🎉 Ulandi\n\n👋 Assalomu alaykum, {}!\n\n🔔 Ishingizga oid eslatmalar shu yerga keladi.\n🔐 Kabinet pastdagi tugma bilan parolsiz ochiladi.",
                w.name
            )
        } else {
            "⚠️ Raqamingiz saqlandi, lekin markaz ro'yxatida topilmadi. Markazga shu raqamingizni ayting, qo'shilgach xabarlar o'zi kela boshlaydi.".into()
        }
    }
    /// Davomat va baholar chizma bo'lib boradi, har farzandga alohida.
    pub async fn widgets<C: ConnectionTrait>(
        &self,
        db: &C,
        button: &str,
    ) -> Result<Vec<Widget>, DbErr> {
        let draw = if is(button, VISITS) {
            look::month
        } else if is(button, GRADES) {
            look::grades
        } else {
            return Ok(vec![]);
        };
        let mut list = vec![];
        for kid in &self.kids {
            let f = family::view(db, kid).await?;
            let write = if is(button, VISITS) { visits } else { grades };
            let text = short(&format!("{BOLD}👤 {}\n\n{}", kid.name, write(&f)), 3900);
            // Chizadigan narsa bo'lmasa, oddiy javob boradi.
            let Some(w) = draw(&kid.name, &f, text) else {
                return Ok(vec![]);
            };
            list.push(w);
        }
        Ok(list)
    }
    /// Tugma bosilgan bo'lsa, javobi. Boshqa gap bo'lsa yoki tugma unga tegishli bo'lmasa, yo'q.
    pub async fn answer<C: ConnectionTrait>(
        &self,
        db: &C,
        button: &str,
    ) -> Result<Option<String>, DbErr> {
        if let (true, Some((w, r))) = (is(button, LESSONS), self.schedule()) {
            return lessons(db, w, r).await.map(Some);
        }
        if let (true, Some(w)) = (is(button, WAGE), self.paid()) {
            return crate::wage::told(db, w).await.map(Some);
        }
        let writers: [(&str, Write); 5] = [
            (PLAN, plan),
            (VISITS, visits),
            (GRADES, grades),
            (TASKS, tasks),
            (PAY, pay),
        ];
        let Some((_, write)) = writers.iter().find(|(name, _)| is(button, name)) else {
            return Ok(None);
        };
        let mut parts = vec![];
        // Qarzni faqat ota-ona ko'radi.
        let own = |k: &&Kid| k.parent || !is(button, PAY);
        for kid in self.kids.iter().filter(own) {
            let f = family::view(db, kid).await?;
            parts.push(format!("{BOLD}👤 {}\n\n{}", kid.name, write(&f)));
        }
        Ok((!parts.is_empty()).then(|| short(&parts.join("\n\n──────\n\n"), 3900)))
    }
}
/// Eski tugmalarda matn oldida belgisi ham bor edi.
fn is(text: &str, button: &str) -> bool {
    text.trim().ends_with(button)
}
pub fn is_about(text: &str) -> bool {
    is(text, ABOUT)
}
pub fn is_cabinet(text: &str) -> bool {
    is(text, CABINET)
}
pub fn is_parent(text: &str) -> bool {
    is(text, PARENT)
}
pub fn guest() -> Value {
    let mut contact = blue(key('📱', "Raqamimni yuborish"));
    contact["request_contact"] = json!(true);
    json!({
        "keyboard": [[contact], [key('ℹ', ABOUT)]],
        "resize_keyboard": true,
    })
}

fn short(text: &str, most: usize) -> String {
    if text.chars().count() <= most {
        return text.into();
    }
    text.chars().take(most).chain(['…']).collect()
}
fn group(f: &Family, id: i64) -> &str {
    f.groups.iter().find(|g| g.id == id).map_or("", |g| &g.name)
}
fn or(lines: Vec<String>, empty: &str) -> String {
    if lines.is_empty() {
        return empty.into();
    }
    lines.join("\n")
}

fn plan(f: &Family) -> String {
    const DAYS: [&str; 7] = ["Du", "Se", "Cho", "Pa", "Ju", "Sha", "Yak"];
    let week = f.today + chrono::Days::new(7);
    let next = f.coming.iter().filter(|c| c.day < week);
    let lines = next.map(|c| {
        let day = if c.day == f.today {
            "Bugun".into()
        } else {
            let name = DAYS[chrono::Datelike::weekday(&c.day).num_days_from_monday() as usize];
            format!("{name}, {}", day_text(c.day))
        };
        let place = group(f, c.group_id);
        format!("⏰ {day}: {}–{}, {place}, {}", c.start, c.end, c.room)
    });
    or(lines.collect(), "Yaqin 7 kunda dars yo'q")
}
fn visits(f: &Family) -> String {
    let came: Vec<_> = f
        .marks
        .iter()
        .filter_map(|m| Some((m.mark.came?, m)))
        .collect();
    let count = |kind: Came| {
        let month = |d: chrono::NaiveDate| {
            d.format("%Y-%m").to_string() == f.today.format("%Y-%m").to_string()
        };
        came.iter()
            .filter(|(c, m)| *c == kind && month(m.mark.day))
            .count()
    };
    let lines = came.iter().take(12).map(|(c, m)| {
        let what = match c {
            Came::Keldi => "✅ keldi".into(),
            Came::Kechikdi => "⏰ kechikdi".into(),
            Came::Kelmadi if m.mark.reason.is_empty() => "❌ kelmadi".into(),
            Came::Kelmadi => format!("❌ kelmadi ({})", m.mark.reason),
        };
        format!("{} {what}, {}", day_text(m.mark.day), group(f, m.group_id))
    });
    let lines: Vec<String> = lines.collect();
    if lines.is_empty() {
        return "Davomat hali belgilanmagan".into();
    }
    format!(
        "Shu oyda: {} marta keldi, {} marta kechikdi, {} marta kelmadi\n\n{}",
        count(Came::Keldi),
        count(Came::Kechikdi),
        count(Came::Kelmadi),
        lines.join("\n")
    )
}
/// Izoh o'quvchining o'ziga kelmaydi: `family::view` uni bo'sh qoldiradi.
fn grades(f: &Family) -> String {
    let with = f.marks.iter().filter(|m| m.mark.score().is_some());
    let lines = with.take(12).map(|m| {
        let grade = m.mark.score().map(|s| s.to_string()).unwrap_or_default();
        let note = if m.mark.remark.is_empty() {
            String::new()
        } else {
            format!("\n{}", quote(&m.mark.remark))
        };
        format!(
            "⭐ {}: {grade}, {}{note}",
            day_text(m.mark.day),
            group(f, m.group_id)
        )
    });
    or(lines.collect(), "Hali baho qo'yilmagan")
}
fn pay(f: &Family) -> String {
    let lines = f.money.iter().map(|d| nudge::line(d, group(f, d.group_id)));
    or(lines.collect(), "✅ Hammasi to'langan")
}
fn tasks(f: &Family) -> String {
    let lines = f.tasks.iter().take(5).map(|t| {
        let mut text = format!("{BOLD}📝 {}, {}", day_text(t.day), group(f, t.group_id));
        if !t.text.is_empty() {
            text += &format!("\n{}", quote(&short(&t.text, 400)));
        }
        if !t.photos.is_empty() {
            text += &format!(
                "\n🖼 {} ta rasmi bor, kabinetda: crm.hopeschool.uz",
                t.photos.len()
            );
        }
        text + "\n"
    });
    or(lines.collect(), "Hali uyga vazifa berilmagan")
}

/// Kunning hisobi: darslar, davomati belgilanmaganlari va kelmaganlar.
/// O'qituvchiga o'z darslari, filial xodimiga filialiniki, qolganlarga hammasi.
async fn lessons<C: ConnectionTrait>(
    db: &C,
    w: &staff::Model,
    r: &role::Model,
) -> Result<String, DbErr> {
    let teacher = r.key.as_deref() == Some("teacher");
    let day = today();
    let t = groups::load_since(db, day, None).await?;
    let rooms = groups::room_names(db).await?;
    let names: BTreeMap<i64, String> = staff::Entity::find()
        .all(db)
        .await?
        .into_iter()
        .map(|s| (s.id, s.name))
        .collect();
    let mut list: Vec<_> = t
        .classes
        .iter()
        .filter(|c| !teacher || c.teacher_id == w.id)
        .filter(|c| teacher || w.branch_id.is_none_or(|b| b == c.branch_id))
        .filter_map(|c| Some((t.lesson(c, day)?, c)))
        .collect();
    list.sort_by(|a, b| (&a.0.start, &a.1.name).cmp(&(&b.0.start, &b.1.name)));
    let can = parse_can(&r.can);
    let sees =
        r.key.as_deref() == Some("owner") || can.get(&Area::Davomat).is_some_and(|v| *v >= 1);
    let marks = if sees {
        came(db, day, list.iter().map(|x| x.1.id)).await?
    } else {
        vec![]
    };
    let marked = |id: i64| t.held.get(&(id, day)).is_some_and(|h| h.marked);
    let (mut done, mut late) = (0, 0);
    let mut lines = vec![];
    for (s, c) in &list {
        let who = if teacher {
            String::new()
        } else {
            format!(", {}", names.get(&c.teacher_id).map_or("", String::as_str))
        };
        let room = rooms.get(&s.room_id).map_or("", String::as_str);
        let own = || marks.iter().filter(|m| m.0 == c.id);
        let (sign, more) = if marked(c.id) {
            done += 1;
            let here = own().filter(|m| m.2 != Came::Kelmadi).count();
            let text = format!(", {} tadan {here} tasi keldi", own().count());
            ("✅", if sees { text } else { String::new() })
        } else if s.end <= t.now {
            late += 1;
            ("⛔", ", davomat belgilanmagan".into())
        } else {
            ("⏳", String::new())
        };
        lines.push(format!(
            "{sign} {}–{} {}, {room}{who}{more}",
            s.start, s.end, c.name
        ));
    }
    let mut head = format!("{BOLD}📚 {}", day_text(day));
    if !list.is_empty() {
        head += &format!(
            "\n\n{} ta dars, {done} tasida davomat belgilangan",
            list.len()
        );
    }
    if late > 0 {
        head += &format!("\n⛔ {late} ta dars tugagan, lekin davomat belgilanmagan");
    }
    let mut text = format!("{head}\n\n{}", or(lines, "Bugun dars yo'q"));
    let gone = marks.iter().filter(|m| m.2 == Came::Kelmadi);
    let gone: Vec<String> = gone
        .map(|(id, name, _, reason)| {
            let group = list
                .iter()
                .find(|x| x.1.id == *id)
                .map_or("", |x| &x.1.name);
            let why = if reason.is_empty() {
                String::new()
            } else {
                format!(" ({reason})")
            };
            format!("• {name}, {group}{why}")
        })
        .collect();
    if !gone.is_empty() {
        text += &format!("\n\n❌ Kelmaganlar: {}\n{}", gone.len(), gone.join("\n"));
    }
    Ok(short(&text, 3900))
}
/// Shu kungi belgilar: guruh, o'quvchi, keldimi, sababi.
pub(crate) async fn came<C: ConnectionTrait>(
    db: &C,
    day: chrono::NaiveDate,
    groups: impl Iterator<Item = i64>,
) -> Result<Vec<(i64, String, Came, String)>, DbErr> {
    let open: BTreeMap<i64, (i64, i64)> = enroll::Entity::find()
        .filter(enroll::Column::GroupId.is_in(groups))
        .filter(journal::on_day(day))
        .all(db)
        .await?
        .into_iter()
        .map(|e| (e.id, (e.group_id, e.student_id)))
        .collect();
    let marks = mark::Entity::find()
        .filter(mark::Column::Day.eq(day))
        .filter(mark::Column::Came.is_not_null())
        .filter(mark::Column::EnrollId.is_in(open.keys().copied()))
        .all(db)
        .await?;
    let names: BTreeMap<i64, String> = student::Entity::find()
        .filter(student::Column::Id.is_in(open.values().map(|x| x.1)))
        .all(db)
        .await?
        .into_iter()
        .map(|s| (s.id, s.name))
        .collect();
    let rows = marks.into_iter().filter_map(|m| {
        let (group, kid) = open.get(&m.enroll_id)?;
        Some((*group, names.get(kid)?.clone(), m.came?, m.reason))
    });
    let mut rows: Vec<_> = rows.collect();
    rows.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(rows)
}

pub async fn about<C: ConnectionTrait>(db: &C) -> Result<String, DbErr> {
    let c = settings::load_center(db).await?;
    let mut text = format!("{BOLD}🎓 {}", c.name);
    let mut line = |sign: &str, what: &str| {
        if !what.is_empty() {
            text += &format!("\n{sign} {what}");
        }
    };
    line("⏰", &c.hours);
    for p in [&c.phone, &c.phone2] {
        if !p.is_empty() {
            line("📞", &format!("+998{p}"));
        }
    }
    line("🌐", &c.site);
    line("📣 Kanal:", &c.channel);
    line("💬 Guruh:", &c.group);
    let branches = branch::Entity::find()
        .filter(branch::Column::ArchivedAt.is_null())
        .order_by_asc(branch::Column::Id);
    for b in branches.all(db).await? {
        line("\n📍", &b.name);
        line("", &b.address);
        line("", &b.map_url);
    }
    let courses = course::Entity::find()
        .filter(course::Column::ArchivedAt.is_null())
        .order_by_asc(course::Column::Name);
    let courses = courses.all(db).await?;
    if !courses.is_empty() {
        line("\n📚", "Kurslar");
    }
    for c in courses {
        let price = c.price.map(|p| format!(", oyiga {} so'm", money(p)));
        line("•", &format!("{}{}", c.name, price.unwrap_or_default()));
    }
    Ok(short(&text, 3900))
}
pub(crate) fn money(n: i64) -> String {
    let digits = n.abs().to_string();
    let mut out = String::from(if n < 0 { "-" } else { "" });
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(d);
    }
    out
}

#[test]
fn money_is_grouped() {
    let got = [0, 950, 300_000, -1_250_000].map(money);
    assert_eq!(got, ["0", "950", "300 000", "-1 250 000"]);
}
