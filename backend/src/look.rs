//! Botning ko'rinishi: animatsion emojilar, ikonli tugmalar va xabar ichidagi widgetlar.
//! Emojilar Telegram'ning tayyor to'plamlaridan. Ular bot egasida Telegram Premium bor paytda ishlaydi.
use chrono::{Datelike, Days, NaiveDate};
use serde_json::{Value, json};

use crate::{
    entity::mark::Came,
    family::Family,
    timetable::{day_text, month_text},
};

/// Matnda shu belgilar turadi, yuborishda animatsion nusxasiga almashadi.
const EMOJI: [(char, &str); 46] = [
    ('💰', "5350452584119279096"),
    ('➕', "5226945370684140473"),
    ('🗂', "5431736674147114227"),
    ('🔄', "5264727218734524899"),
    ('✅', "5427009714745517609"),
    ('❌', "5465665476971471368"),
    ('⏰', "5413704112220949842"),
    ('⏳', "5451732530048802485"),
    ('⭐', "5435957248314579621"),
    ('📆', "5431897022456145283"),
    ('📝', "5334882760735598374"),
    ('📚', "5373098009640836781"),
    ('👤', "5373012449597335010"),
    ('👋', "5472055112702629499"),
    ('👇', "5470177992950946662"),
    ('🎓', "5375163339154399459"),
    ('🏠', "5465226866321268133"),
    ('🔐', "5472308992514464048"),
    ('🔔', "5242628160297641831"),
    ('📱', "5407025283456835913"),
    ('📞', "5467539229468793355"),
    ('📣', "5469903029144657419"),
    ('💬', "5465300082628763143"),
    ('🌐', "5447410659077661506"),
    ('📍', "5391032818111363540"),
    ('🖼', "5375074927252621134"),
    ('✏', "5334673106202010226"),
    ('⛔', "5260293700088511294"),
    ('ℹ', "5334544901428229844"),
    ('🎉', "5436040291507247633"),
    ('👏', "5471921242866981303"),
    ('❗', "5379748062124056162"),
    ('⚠', "5447644880824181073"),
    ('🔎', "5309965701241379366"),
    ('💻', "5350554349074391003"),
    ('👥', "5372926953978341366"),
    ('📈', "5350305691942788490"),
    ('📉', "5350713563512052787"),
    ('📊', "5431577498364158238"),
    ('📌', "5397782960512444700"),
    ('📥', "5433811242135331842"),
    ('💸', "5309929258443874898"),
    ('❄', "5431895003821513760"),
    ('🏖', "5433645645376264953"),
    ('💼', "5348227245599105972"),
    ('🎁', "5199749070830197566"),
];
fn icon(c: char) -> Option<&'static str> {
    EMOJI.iter().find(|(e, _)| *e == c).map(|(_, id)| *id)
}

/// Qator boshida tursa: qalin yoki iqtibos. Odam yozgan matnda bunday belgi bo'lmaydi.
pub const BOLD: char = '\u{1}';
pub const QUOTE: char = '\u{2}';

/// Ko'p qatorli matnni iqtibos qiladi.
/// Xabar kim haqida: ota-onaga farzandi ekani aytiladi, o'quvchining o'ziga faqat ismi.
pub fn whose(names: &str, parent: bool) -> String {
    match (parent, names.contains(", ")) {
        (false, _) => format!("🎓 {names}"),
        (true, false) => format!("🎓 Farzandingiz: {names}"),
        (true, true) => format!("🎓 Farzandlaringiz: {names}"),
    }
}
pub fn quote(text: &str) -> String {
    let lines = text.lines().map(|l| format!("{QUOTE}{l}"));
    lines.collect::<Vec<_>>().join("\n")
}
fn escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
/// Tayyor matn Telegram HTML'iga o'tadi. Kesish va uzunlikni o'lchash shundan oldin bo'ladi.
pub fn html(text: &str) -> String {
    // Bitta xabarda 100 tagacha emoji bo'ladi, qolgani oddiy ko'rinadi.
    let mut left = 90;
    let mut out: Vec<String> = vec![];
    let mut quoted = false;
    for line in text.lines() {
        let (bold, quote) = (line.starts_with(BOLD), line.starts_with(QUOTE));
        let mut one = String::new();
        let mut chars = escape(line.trim_start_matches([BOLD, QUOTE]))
            .chars()
            .collect::<Vec<_>>()
            .into_iter()
            .peekable();
        let mut joined = false;
        while let Some(c) = chars.next() {
            let mut whole = String::from(c);
            whole.extend(chars.next_if_eq(&'\u{fe0f}'));
            // Bir nechta emojidan yig'ilgani (oila kabi) bo'linib ketmasin.
            let part = joined || chars.peek() == Some(&'\u{200d}');
            joined = c == '\u{200d}';
            match icon(c).filter(|_| !part && left > 0) {
                Some(id) => {
                    left -= 1;
                    one += &format!("<tg-emoji emoji-id=\"{id}\">{whole}</tg-emoji>");
                }
                None => one += &whole,
            }
        }
        if bold {
            one = format!("<b>{one}</b>");
        }
        if quote && !quoted {
            one.insert_str(0, "<blockquote>");
        }
        if quoted && !quote {
            out.last_mut()
                .expect("iqtibos qatori")
                .push_str("</blockquote>");
        }
        quoted = quote;
        out.push(one);
    }
    if quoted {
        out.last_mut()
            .expect("iqtibos qatori")
            .push_str("</blockquote>");
    }
    out.join("\n")
}

/// Klaviatura tugmasi: matni toza, oldida animatsion ikon.
pub fn key(sign: char, text: &str) -> Value {
    json!({"text": text, "icon_custom_emoji_id": icon(sign)})
}
pub fn blue(mut key: Value) -> Value {
    key["style"] = json!("primary");
    key
}

/// Xabar ichida chiziladigan karta. Eski ilovada uning o'rniga `caption` ko'rinadi.
pub struct Widget {
    pub html: String,
    pub caption: String,
    /// Widget o'tmasa, oddiy xabar bo'lib ketadi
    pub text: String,
}

// Ranglar suhbat mavzusidan olinadi, yorug' va tungi ko'rinishda ham o'qiladi.
const STYLE: &str = "<style>body{padding-bottom:14px}h3{margin:0 0 2px}.s{color:var(--tg-theme-hint-color);font-size:.87em}\
.k{display:flex;gap:7px;margin:11px 0}.k div{flex:1;border-radius:12px;padding:7px 9px;background:var(--tg-theme-secondary-bg-color);font-size:.8em}\
.k b{display:block;font-size:1.55em;line-height:1.2}\
.g{display:grid;grid-template-columns:repeat(7,1fr);gap:5px;text-align:center;font-size:.87em}.g i{font-style:normal;color:var(--tg-theme-hint-color);font-size:.85em}\
.g div{aspect-ratio:1;border-radius:10px;display:flex;align-items:center;justify-content:center}\
.a{background:#2f9e57;color:#fff}.l{background:#e8930c;color:#fff}.x{background:#d9403a;color:#fff}.e{background:#7b8794;color:#fff}\
.p{background:var(--tg-theme-secondary-bg-color)}.o{color:var(--tg-theme-hint-color)}.t{outline:2px solid var(--tg-theme-accent-text-color);outline-offset:1px}\
.b{display:flex;gap:6px;align-items:flex-end;height:132px;margin-top:12px}.b div{flex:1;text-align:center;font-size:.72em;color:var(--tg-theme-hint-color)}\
.b u{display:flex;justify-content:center;align-items:flex-start;padding-top:4px;margin-bottom:5px;border-radius:9px;text-decoration:none;color:#fff;font-weight:600;font-size:1.3em;transform-origin:bottom;animation:u .5s cubic-bezier(.2,.8,.3,1) backwards}\
.r{display:flex;flex-wrap:wrap;gap:4px 13px;margin-top:11px;font-size:.8em}.r s{display:inline-block;width:10px;height:10px;border-radius:3px;margin-right:5px;text-decoration:none}\
@keyframes c{from{transform:scale(.5)}}@keyframes u{from{transform:scaleY(.05)}}.g div{animation:c .35s backwards}\
@media(prefers-reduced-motion:reduce){.g div,.b u{animation:none}}</style>";

fn card(n: impl std::fmt::Display, what: &str) -> String {
    format!("<div><b>{n}</b>{what}</div>")
}

/// Shu oy kalendari: har kun rangi bilan.
pub fn month(name: &str, f: &Family, text: String) -> Option<Widget> {
    let first = f.today.with_day(1)?;
    let days = first.iter_days().take_while(|d| d.month() == first.month());
    let own = |d: NaiveDate| {
        let day = f.marks.iter().filter(move |m| m.mark.day == d);
        day.filter_map(|m| Some((m.mark.came?, m.mark.reason.is_empty())))
    };
    let all: Vec<_> = days.clone().flat_map(own).collect();
    if all.is_empty() {
        return None;
    }
    let count = |c: Came| all.iter().filter(|m| m.0 == c).count();
    let (came, late, away) = (
        count(Came::Keldi),
        count(Came::Kechikdi),
        count(Came::Kelmadi),
    );
    let percent = ((came + late) * 100 + all.len() / 2) / all.len();
    let mut cells: String = ["Du", "Se", "Cho", "Pa", "Ju", "Sha", "Yak"]
        .map(|d| format!("<i>{d}</i>"))
        .concat();
    for d in days {
        // Bir kunda ikki dars bo'lsa, eng yomoni ko'rinadi.
        let worst = own(d).map(|(c, no_reason)| match c {
            Came::Kelmadi if no_reason => (0, "x"),
            Came::Kelmadi => (1, "e"),
            Came::Kechikdi => (2, "l"),
            Came::Keldi => (3, "a"),
        });
        let plan = f.coming.iter().any(|c| c.day == d);
        let kind = worst.min().map_or(if plan { "p" } else { "o" }, |(_, k)| k);
        let today = if d == f.today { " t" } else { "" };
        let place = if d == first {
            format!("grid-column:{};", d.weekday().num_days_from_monday() + 1)
        } else {
            String::new()
        };
        cells += &format!(
            "<div class=\"{kind}{today}\" style=\"{place}animation-delay:{}ms\">{}</div>",
            d.day() * 12,
            d.day()
        );
    }
    let key = [
        ("a", "keldi"),
        ("l", "kechikdi"),
        ("x", "kelmadi"),
        ("e", "sababli"),
        ("p", "dars bor"),
    ]
    .map(|(c, t)| format!("<span><s class=\"{c}\"></s>{t}</span>"))
    .concat();
    let html = format!(
        "{STYLE}<h3>{}</h3><div class=\"s\">{}, davomat {percent}%</div><div class=\"k\">{}{}{}</div><div class=\"g\">{cells}</div><div class=\"r\">{key}</div>",
        escape(name),
        month_text(first),
        card(came, "keldi"),
        card(late, "kechikdi"),
        card(away, "kelmadi"),
    );
    Some(Widget {
        html,
        caption: format!(
            "✅ {name}: shu oyda {came} marta keldi, {late} marta kechikdi, {away} marta kelmadi"
        ),
        text,
    })
}

/// Oxirgi baholar ustunchalarda, eskisidan yangisiga.
pub fn grades(name: &str, f: &Family, text: String) -> Option<Widget> {
    let all: Vec<_> = f
        .marks
        .iter()
        .filter_map(|m| Some((m.mark.grade?, m)))
        .collect();
    if all.is_empty() {
        return None;
    }
    let mean = |list: &[(i32, &crate::journal::StudentMark)]| {
        f64::from(list.iter().map(|x| x.0).sum::<i32>()) / list.len() as f64
    };
    let last = &all[..all.len().min(8)];
    let bars: String = last
        .iter()
        .rev()
        .enumerate()
        .map(|(i, (g, m))| {
            let kind = match g {
                5.. => "a",
                4 => "p\" style=\"background:#2f7de1",
                3 => "l",
                _ => "x",
            };
            let (kind, color) = kind.split_once("\" style=\"").unwrap_or((kind, ""));
            format!(
                "<div><u class=\"{kind}\" style=\"height:{}px;animation-delay:{}ms;{color}\">{g}</u>{}</div>",
                g.clamp(&1, &5) * 20,
                i * 60,
                m.mark.day.format("%d.%m")
            )
        })
        .collect();
    let recent = f.today - Days::new(30);
    let month = all.iter().filter(|x| x.1.mark.day > recent).count();
    let html = format!(
        "{STYLE}<h3>{}</h3><div class=\"s\">Oxirgi baholar</div><div class=\"k\">{}{}{}</div><div class=\"b\">{bars}</div>",
        escape(name),
        card(format!("{:.1}", mean(&all)), "o'rtacha"),
        card(all[0].0, "oxirgisi"),
        card(month, "30 kunda"),
    );
    let (g, m) = all[0];
    Some(Widget {
        html,
        caption: format!(
            "⭐ {name}: o'rtacha baho {:.1}, oxirgisi {g} ({})",
            mean(&all),
            day_text(m.mark.day)
        ),
        text,
    })
}

#[test]
fn html_is_safe() {
    assert_eq!(html("a < b & c > d"), "a &lt; b &amp; c &gt; d");
    let got = html(&format!("{BOLD}Ali <b>\n{QUOTE}bir\n{QUOTE}ikki\noxiri"));
    let want = "<b>Ali &lt;b&gt;</b>\n<blockquote>bir\nikki</blockquote>\noxiri";
    assert_eq!(got, want);
    assert_eq!(
        html("✏️ ok"),
        "<tg-emoji emoji-id=\"5334673106202010226\">✏️</tg-emoji> ok"
    );
    // Yig'ma emoji butun qoladi, haddan ortig'i oddiy ko'rinadi.
    assert_eq!(html("👤\u{200d}🎓"), "👤\u{200d}🎓");
    assert_eq!(html(&"✅".repeat(150)).matches("<tg-emoji").count(), 90);
}
