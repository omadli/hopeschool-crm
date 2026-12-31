//! Ariza formalari: savollarni xodim tuzadi, to'ldirilgani Lidlarga tushadi.
//! Ochiq sahifadan kelgan hech narsaga ishonilmaydi: hamma qoida shu yerda qayta tekshiriladi.
use std::collections::{BTreeMap, BTreeSet};

use axum::{
    Json,
    extract::{Path, State},
};
use chrono::{DateTime, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, DatabaseTransaction, ExprTrait, PaginatorTrait, QueryOrder,
    QuerySelect, entity::prelude::*, sea_query::Expr,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, Archive, ErrorBody,
    audit::{self, Kind},
    auth::{Area, Me, parse_phone},
    clean,
    entity::{branch, course, form, form_sent},
    groups, lead,
    timetable::{day_text, today},
    todo::TodoPerson,
};

#[derive(Clone, Copy, PartialEq, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Ask {
    Text,
    Area,
    Number,
    Phone,
    Email,
    Date,
    Time,
    Radio,
    Select,
    Checks,
    Yesno,
    Rate,
    Agree,
    /// Savol emas: tushuntirish matni
    Info,
    /// Savol emas: shu yerdan yangi sahifa
    Step,
}
impl Ask {
    fn picks(self) -> bool {
        matches!(
            self,
            Self::Radio | Self::Select | Self::Checks | Self::Yesno
        )
    }
    fn quiet(self) -> bool {
        matches!(self, Self::Info | Self::Step)
    }
}
/// Javobi lidning o'z maydoniga tushadigan savol.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Std {
    Name,
    Phone,
    ParentName,
    ParentPhone,
    Course,
    Branch,
    Source,
    Note,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, ToSchema)]
pub struct Choice {
    /// Nomi o'zgarsa ham raqami o'zgarmaydi: shart buzilmaydi
    pub id: String,
    pub name: String,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, ToSchema)]
pub struct When {
    /// Tepadagi qaysi savolga
    pub id: String,
    /// Shu variantlardan biri tanlansa
    pub any: Vec<String>,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, ToSchema)]
pub struct Question {
    pub id: String,
    pub kind: Ask,
    pub std: Option<Std>,
    pub label: String,
    pub hint: String,
    /// Bo'sh maydonda turadigan namuna
    pub place: String,
    pub req: bool,
    pub opts: Vec<Choice>,
    /// «Boshqa», o'zi yozadi
    pub other: bool,
    /// Sonning qiymati, matnning uzunligi yoki tanlanganlar soni
    pub min: Option<i32>,
    pub max: Option<i32>,
    /// Kurs yoki filialning faqat shulari
    pub only: Vec<i64>,
    pub when: Option<When>,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, ToSchema)]
pub struct Done {
    pub title: String,
    pub text: String,
    pub url: String,
    /// Markazning Telegram kanali tugmasi
    pub channel: bool,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, ToSchema)]
pub struct Rule {
    /// Bo'sh: «Yangi»
    pub stage_id: Option<i64>,
    pub staff_id: Option<i64>,
    /// Necha daqiqadan keyin eslatiladi
    pub mins: i64,
    /// Shu raqamda ochiq lid bo'lsa, o'shanga qo'shiladi
    pub merge: bool,
    pub from: Option<NaiveDate>,
    pub till: Option<NaiveDate>,
    pub limit: Option<u64>,
    /// Yopilganda chiqadigan yozuv
    pub closed: String,
}
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize, ToSchema)]
pub struct FormDef {
    pub title: String,
    pub text: String,
    /// Bo'sh: sarlavhadan olinadi
    pub slug: String,
    pub button: String,
    /// Bo'sh: markaz rangi
    pub color: String,
    pub logo: bool,
    pub on: bool,
    /// Belgilansa, formada so'ralmaydi
    pub course_id: Option<i64>,
    pub branch_id: Option<i64>,
    pub qs: Vec<Question>,
    pub done: Done,
    pub rule: Rule,
}
#[derive(Serialize, ToSchema)]
pub struct FormPage {
    pub forms: Vec<FormRow>,
    /// Lidga mas'ul bo'la oladiganlar
    pub people: Vec<TodoPerson>,
}
#[derive(Serialize, ToSchema)]
pub struct FormRow {
    pub id: i64,
    pub def: FormDef,
    /// Hozir ariza olmasa, sababi
    pub shut: Option<String>,
    pub views: i64,
    pub sent: u64,
    pub archived: bool,
}

// --- ro'yxat va saqlash ---
/// Filial xodimi faqat o'z filialining formalarini yuritadi.
fn scope(me: &Me) -> Condition {
    match me.branch_id {
        Some(b) => Condition::all().add(form::Column::BranchId.eq(b)),
        None => Condition::all(),
    }
}
async fn find<C: ConnectionTrait>(db: &C, me: &Me, id: i64) -> Result<form::Model, ApiError> {
    let one = form::Entity::find_by_id(id).filter(scope(me)).one(db);
    one.await?.ok_or(ApiError::NotFound)
}
fn def_of(f: &form::Model) -> Result<FormDef, DbErr> {
    serde_json::from_str(&f.body).map_err(|e| DbErr::Json(format!("forma {}: {e}", f.id)))
}
fn shut(d: &FormDef, sent: u64) -> Option<String> {
    if !d.on {
        return Some("O'chirilgan".into());
    }
    let r = &d.rule;
    match (r.from, r.till, r.limit) {
        (Some(x), _, _) if today() < x => Some(format!("{}dan ochiladi", day_text(x))),
        (_, Some(x), _) if today() > x => Some("Muddati tugagan".into()),
        (_, _, Some(n)) if sent >= n => Some(format!("{n} ta ariza to'ldi")),
        _ => None,
    }
}
async fn count<C: ConnectionTrait>(db: &C, id: i64) -> Result<u64, DbErr> {
    let sent = form_sent::Entity::find().filter(form_sent::Column::FormId.eq(id));
    sent.count(db).await
}
#[utoipa::path(get, path = "/api/forms", responses((status = 200, description = "Bajarildi", body = FormPage), (status = 403, description = "Xato", body = ErrorBody)))]
pub async fn forms(State(s): State<AppState>, me: Me) -> Result<Json<FormPage>, ApiError> {
    me.need(Area::Marketing, 1)?;
    let all = form::Entity::find().filter(scope(&me));
    let all = all.order_by_desc(form::Column::Id).all(&s.db).await?;
    let sent: Vec<(i64, i64)> = form_sent::Entity::find()
        .select_only()
        .column(form_sent::Column::FormId)
        .column_as(form_sent::Column::Id.count(), "n")
        .group_by(form_sent::Column::FormId)
        .into_tuple()
        .all(&s.db)
        .await?;
    let sent: BTreeMap<i64, i64> = sent.into_iter().collect();
    let mut rows = vec![];
    for f in all {
        let def = def_of(&f)?;
        let sent = sent.get(&f.id).map_or(0, |n| n.unsigned_abs());
        rows.push(FormRow {
            id: f.id,
            shut: shut(&def, sent),
            def,
            views: f.views,
            sent,
            archived: f.archived_at.is_some(),
        });
    }
    let people = lead::people(&s.db, &me).await?.into_iter();
    let people = people.map(|p| TodoPerson {
        id: p.id,
        name: p.name,
    });
    Ok(Json(FormPage {
        forms: rows,
        people: people.collect(),
    }))
}

/// "O'quv yili: qabul!" → "oquv-yili-qabul"
fn slug_of(title: &str) -> String {
    let mut out = String::new();
    for c in title.to_lowercase().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !matches!(c, '\'' | '‘' | '’' | 'ʻ' | 'ʼ' | '`') && !out.ends_with('-') {
            out.push('-');
        }
    }
    let out: String = out.trim_matches('-').chars().take(50).collect();
    let out = out.trim_matches('-');
    if out.is_empty() { "forma" } else { out }.into()
}
async fn taken(txn: &DatabaseTransaction, slug: &str, but: i64) -> Result<bool, DbErr> {
    let same = form::Entity::find()
        .filter(form::Column::Slug.eq(slug))
        .filter(form::Column::Id.ne(but));
    Ok(same.count(txn).await? > 0)
}
fn short(text: &str, max: usize) -> Result<String, ApiError> {
    match text.trim() {
        "" => Ok(String::new()),
        t => clean(t, max, ""),
    }
}
fn wrong(q: &Question, why: &str) -> ApiError {
    let name = if q.label.is_empty() {
        "Nomsiz savol"
    } else {
        &q.label
    };
    ApiError::Refused(format!("«{name}»: {why}"))
}
fn valid_id(id: &str) -> bool {
    (1..=24).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric())
}
/// Savollarni tartibga soladi yoki qaysi savolda nima xato ekanini aytadi.
fn check_questions(qs: Vec<Question>) -> Result<Vec<Question>, ApiError> {
    if qs.len() > 60 {
        return Err(ApiError::Invalid("Savollar 60 tadan oshmasin"));
    }
    let mut done: Vec<Question> = vec![];
    let mut stds = BTreeSet::new();
    for mut q in qs {
        q.label = q.label.trim().into();
        let max = if q.kind == Ask::Info { 1000 } else { 200 };
        if q.label.is_empty() {
            return Err(wrong(&q, "savolni yozing"));
        }
        if q.label.chars().count() > max {
            return Err(ApiError::Invalid("Savol juda uzun"));
        }
        if !valid_id(&q.id) || done.iter().any(|x| x.id == q.id) {
            return Err(wrong(&q, "qaytadan qo'shing"));
        }
        q.hint = short(&q.hint, 200)?;
        q.place = short(&q.place, 100)?;
        if let Some(std) = q.std {
            if !stds.insert(std) {
                return Err(wrong(&q, "bu savol ikki marta qo'shilgan"));
            }
            let list = q.kind == Ask::Radio || q.kind == Ask::Select;
            q.kind = match std {
                Std::Name | Std::ParentName => Ask::Text,
                Std::Phone | Std::ParentPhone => Ask::Phone,
                Std::Note => Ask::Area,
                _ if list => q.kind,
                _ => Ask::Select,
            };
            (q.other, q.min, q.max) = (false, None, None);
            q.opts.clear();
        }
        if matches!(q.std, Some(Std::Name | Std::Phone)) {
            (q.req, q.when) = (true, None);
        }
        if !matches!(q.std, Some(Std::Course | Std::Branch)) {
            q.only.clear();
        }
        match q.kind {
            Ask::Radio | Ask::Select | Ask::Checks if q.std.is_none() => {
                let (mut ids, mut names) = (BTreeSet::new(), BTreeSet::new());
                for o in &mut q.opts {
                    o.name = o.name.trim().into();
                }
                q.opts.retain(|o| !o.name.is_empty());
                if q.opts.len() < 2 {
                    return Err(wrong(&q, "kamida ikkita variant yozing"));
                }
                for o in &q.opts {
                    if !names.insert(o.name.to_lowercase()) {
                        return Err(wrong(&q, "variantlar takrorlangan"));
                    }
                    if !valid_id(&o.id) || !ids.insert(o.id.clone()) || o.name.chars().count() > 100
                    {
                        return Err(wrong(&q, "variantni qaytadan yozing"));
                    }
                }
                if q.opts.len() > 50 {
                    return Err(wrong(&q, "variantlar 50 tadan oshmasin"));
                }
            }
            Ask::Yesno => q.opts = yes_no(),
            _ => q.opts.clear(),
        }
        if !matches!(q.kind, Ask::Radio | Ask::Select | Ask::Checks) {
            q.other = false;
        }
        if !matches!(q.kind, Ask::Number | Ask::Text | Ask::Area | Ask::Checks) {
            (q.min, q.max) = (None, None);
        }
        if q.min.zip(q.max).is_some_and(|(a, b)| a > b) {
            return Err(wrong(&q, "eng ko'pi eng kamidan katta bo'lsin"));
        }
        if q.kind.quiet() {
            q.req = false;
        }
        if q.kind == Ask::Step {
            q.when = None;
        }
        if let Some(w) = &q.when {
            // Shart faqat tepadagi savolga bog'lanadi: aylanib qolish mumkin emas.
            let up = done.iter().find(|x| x.id == w.id && x.kind.picks());
            let up = up.ok_or_else(|| wrong(&q, "shart tepadagi tanlovli savolga bog'lanadi"))?;
            let known = |x: &String| match up.std {
                Some(_) => x.parse::<i64>().is_ok(),
                None => up.opts.iter().any(|o| o.id == *x),
            };
            if w.any.is_empty() || !w.any.iter().all(known) {
                return Err(wrong(&q, "shart uchun javobni tanlang"));
            }
        }
        done.push(q);
    }
    if !stds.contains(&Std::Name) || !stds.contains(&Std::Phone) {
        return Err(ApiError::Invalid("Ism va telefon doim so'raladi"));
    }
    Ok(done)
}
fn yes_no() -> Vec<Choice> {
    let one = |id: &str, name: &str| Choice {
        id: id.into(),
        name: name.into(),
    };
    vec![one("ha", "Ha"), one("yoq", "Yo'q")]
}
async fn check(
    txn: &DatabaseTransaction,
    me: &Me,
    mut d: FormDef,
    old: Option<&form::Model>,
) -> Result<FormDef, ApiError> {
    d.title = clean(&d.title, 120, "Sarlavhani yozing")?;
    d.text = short(&d.text, 1000)?;
    d.button = short(&d.button, 40)?;
    if d.button.is_empty() {
        d.button = "Yuborish".into();
    }
    if !["", "blue", "teal", "violet", "pink"].contains(&d.color.as_str()) {
        return Err(ApiError::Invalid("Rangni ro'yxatdan tanlang"));
    }
    d.done.title = short(&d.done.title, 120)?;
    if d.done.title.is_empty() {
        d.done.title = "Arizangiz qabul qilindi".into();
    }
    d.done.text = short(&d.done.text, 1000)?;
    d.done.url = crate::settings::link(&d.done.url)?;
    d.rule.closed = short(&d.rule.closed, 300)?;
    if d.rule.closed.is_empty() {
        d.rule.closed = "Qabul yakunlandi".into();
    }
    if !(1..=600).contains(&d.rule.mins) {
        return Err(ApiError::Invalid("Eslatma 1 dan 600 daqiqagacha bo'ladi"));
    }
    if d.rule.from.zip(d.rule.till).is_some_and(|(a, b)| a > b) {
        return Err(ApiError::Invalid("Oxirgi kuni ochilishidan keyin bo'lsin"));
    }
    if d.rule.limit == Some(0) {
        d.rule.limit = None;
    }
    let was = old.map(def_of).transpose()?;
    if let Some(b) = me.branch_id {
        d.branch_id = Some(b);
    }
    if let Some(id) = d.branch_id {
        let b = branch::Entity::find_by_id(id).one(txn).await?;
        let kept = was.as_ref().and_then(|w| w.branch_id) == Some(id);
        if !b.is_some_and(|b| kept || b.archived_at.is_none()) {
            return Err(ApiError::Invalid("Filialni tanlang"));
        }
    }
    if let Some(id) = d.course_id {
        let c = course::Entity::find_by_id(id).one(txn).await?;
        let kept = was.as_ref().and_then(|w| w.course_id) == Some(id);
        if !c.is_some_and(|c| kept || c.archived_at.is_none()) {
            return Err(ApiError::Invalid("Kursni tanlang"));
        }
    }
    let kept = was
        .as_ref()
        .is_some_and(|w| w.rule.staff_id == d.rule.staff_id);
    let staff = d.rule.staff_id.filter(|_| !kept);
    lead::check_rule(txn, me, d.rule.stage_id, staff).await?;
    d.qs = check_questions(d.qs)?;
    let own = old.map_or(0, |f| f.id);
    d.slug = d.slug.trim().to_lowercase();
    if d.slug.is_empty() {
        let base = slug_of(&d.title);
        d.slug = base.clone();
        let mut n = 2;
        while taken(txn, &d.slug, own).await? {
            d.slug = format!("{base}-{n}");
            n += 1;
        }
    }
    let fine = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-';
    if d.slug.len() > 60 || !d.slug.bytes().all(fine) {
        return Err(ApiError::Invalid(
            "Manzilda faqat kichik lotin harf, son va chiziqcha bo'ladi",
        ));
    }
    if taken(txn, &d.slug, own).await? {
        return Err(ApiError::Conflict("Bu manzil band, boshqasini yozing"));
    }
    Ok(d)
}
fn body_of(d: &FormDef) -> String {
    serde_json::to_string(d).expect("forma JSON bo'ladi")
}
#[utoipa::path(post, path = "/api/forms", request_body = FormDef, responses((status = 200, description = "Bajarildi", body = i64), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn create_form(
    State(s): State<AppState>,
    me: Me,
    Json(d): Json<FormDef>,
) -> Result<Json<i64>, ApiError> {
    me.need(Area::Marketing, 2)?;
    let txn = groups::lock(&s.db).await?;
    let d = check(&txn, &me, d, None).await?;
    let row = form::ActiveModel {
        slug: Set(d.slug.clone()),
        body: Set(body_of(&d)),
        branch_id: Set(d.branch_id),
        author_id: Set(me.staff_id),
        views: Set(0),
        created_at: Set(Utc::now()),
        ..Default::default()
    };
    let id = form::Entity::insert(row).exec(&txn).await?.last_insert_id;
    let changes = vec![format!("Manzili: /f/{}", d.slug)];
    audit::write(
        &txn,
        Some(&me),
        Kind::Add,
        format!("Forma: {}", d.title),
        changes,
    )
    .await?;
    txn.commit().await?;
    Ok(Json(id))
}
#[utoipa::path(put, path = "/api/forms/{id}", params(("id" = i64, Path)), request_body = FormDef, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn update_form(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(d): Json<FormDef>,
) -> Result<(), ApiError> {
    me.need(Area::Marketing, 2)?;
    let txn = groups::lock(&s.db).await?;
    let f = find(&txn, &me, id).await?;
    if f.archived_at.is_some() {
        return Err(ApiError::Conflict("Forma arxivda, avval uni qaytaring"));
    }
    let old = def_of(&f)?;
    let d = check(&txn, &me, d, Some(&f)).await?;
    if d == old {
        return Ok(());
    }
    let on = |x: bool| if x { "yoqilgan" } else { "o'chirilgan" };
    let mut changes = audit::diff([
        ("Sarlavha", old.title.as_str(), d.title.as_str()),
        ("Manzili", old.slug.as_str(), d.slug.as_str()),
        ("Holati", on(old.on), on(d.on)),
    ]);
    if old.qs != d.qs {
        changes.push(format!("Savollari o'zgardi, hozir {} ta", asks(&d)));
    }
    if old.rule != d.rule {
        changes.push("Qoidalari o'zgardi".into());
    }
    let row = form::ActiveModel {
        id: Set(id),
        slug: Set(d.slug.clone()),
        body: Set(body_of(&d)),
        branch_id: Set(d.branch_id),
        ..Default::default()
    };
    form::Entity::update(row).exec(&txn).await?;
    audit::write(
        &txn,
        Some(&me),
        Kind::Edit,
        format!("Forma: {}", d.title),
        changes,
    )
    .await?;
    Ok(txn.commit().await?)
}
fn asks(d: &FormDef) -> usize {
    d.qs.iter().filter(|q| !q.kind.quiet()).count()
}
#[utoipa::path(post, path = "/api/forms/{id}/archive", params(("id" = i64, Path)), request_body = Archive, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn archive_form(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
    Json(a): Json<Archive>,
) -> Result<(), ApiError> {
    me.need(Area::Marketing, 2)?;
    me.need(Area::Arxiv, 1)?;
    let txn = groups::lock(&s.db).await?;
    let f = find(&txn, &me, id).await?;
    if f.archived_at.is_some() == a.archived {
        return Ok(());
    }
    let what = format!("Forma: {}", def_of(&f)?.title);
    let mut row: form::ActiveModel = f.into();
    row.archived_at = Set(a.archived.then(Utc::now));
    form::Entity::update(row).exec(&txn).await?;
    let kind = if a.archived {
        Kind::Archive
    } else {
        Kind::Restore
    };
    audit::write(&txn, Some(&me), kind, what, vec![]).await?;
    Ok(txn.commit().await?)
}

// --- ochiq sahifa: kirmagan odam ---
#[derive(Serialize, ToSchema)]
pub struct OpenForm {
    pub title: String,
    pub text: String,
    pub button: String,
    pub color: String,
    pub logo: bool,
    pub qs: Vec<Question>,
    pub done: Done,
    /// Ariza olinmasa, o'rniga shu yozuv chiqadi
    pub closed: Option<String>,
}
/// Odam ko'radigan savollar: variantlari to'ldirilgan, belgilab qo'yilgan kurs va filial so'ralmaydi.
async fn resolve<C: ConnectionTrait>(db: &C, d: &FormDef) -> Result<Vec<Question>, DbErr> {
    let courses = course::Entity::find()
        .filter(course::Column::ArchivedAt.is_null())
        .order_by_asc(course::Column::Id)
        .all(db)
        .await?;
    let branches = branch::Entity::find()
        .filter(branch::Column::ArchivedAt.is_null())
        .order_by_asc(branch::Column::Id)
        .all(db)
        .await?;
    let sources = lead::items(db, "sources").await?;
    let sources = sources.into_iter().filter(|x| x.archived_at.is_none());
    let sources: Vec<_> = sources.map(|x| (x.id, x.name)).collect();
    let courses: Vec<_> = courses.into_iter().map(|x| (x.id, x.name)).collect();
    let branches: Vec<_> = branches.into_iter().map(|x| (x.id, x.name)).collect();
    let mut out: Vec<Question> = vec![];
    // Belgilab qo'yilgan savolning javobi: unga bog'liq shart shu yerda hal bo'ladi.
    let mut fixed: BTreeMap<String, Option<i64>> = BTreeMap::new();
    for q in &d.qs {
        let mut q = q.clone();
        let (all, own) = match q.std {
            Some(Std::Course) => (&courses, d.course_id),
            Some(Std::Branch) => (&branches, d.branch_id),
            Some(Std::Source) => (&sources, None),
            _ => (&vec![], None),
        };
        if matches!(q.std, Some(Std::Course | Std::Branch | Std::Source)) {
            // Tanlab qo'yilganlari arxivga ketsa, hammasi chiqadi.
            let some = all.iter().any(|x| q.only.contains(&x.0));
            let show = all.iter().filter(|x| !some || q.only.contains(&x.0));
            q.opts = show
                .map(|(id, name)| Choice {
                    id: id.to_string(),
                    name: name.clone(),
                })
                .collect();
            if own.is_some() || q.opts.is_empty() {
                fixed.insert(q.id, own);
                continue;
            }
        }
        if let Some(w) = &q.when {
            if let Some(own) = fixed.get(&w.id) {
                if own.is_some_and(|id| !w.any.contains(&id.to_string())) {
                    fixed.insert(q.id, None);
                    continue;
                }
                q.when = None;
            } else {
                // Kutilgan javob ro'yxatdan ketgan bo'lsa, savol yo'qolib qolmaydi.
                let up = out.iter().find(|x| x.id == w.id);
                if !up.is_some_and(|x| x.opts.iter().any(|o| w.any.contains(&o.id))) {
                    q.when = None;
                }
            }
        }
        out.push(q);
    }
    Ok(out)
}
async fn by_slug<C: ConnectionTrait>(db: &C, slug: &str) -> Result<form::Model, ApiError> {
    form::Entity::find()
        .filter(form::Column::Slug.eq(slug))
        .filter(form::Column::ArchivedAt.is_null())
        .one(db)
        .await?
        .ok_or(ApiError::NotFound)
}
#[utoipa::path(get, path = "/api/open/forms/{slug}", params(("slug" = String, Path)), responses((status = 200, description = "Bajarildi", body = OpenForm), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn open_form(
    State(s): State<AppState>,
    Path(slug): Path<String>,
) -> Result<Json<OpenForm>, ApiError> {
    let f = by_slug(&s.db, &slug).await?;
    let d = def_of(&f)?;
    let closed = shut(&d, count(&s.db, f.id).await?).map(|_| d.rule.closed.clone());
    let qs = if closed.is_some() {
        vec![]
    } else {
        resolve(&s.db, &d).await?
    };
    form::Entity::update_many()
        .col_expr(
            form::Column::Views,
            ExprTrait::add(Expr::col(form::Column::Views), 1),
        )
        .filter(form::Column::Id.eq(f.id))
        .exec(&s.db)
        .await?;
    Ok(Json(OpenForm {
        title: d.title,
        text: d.text,
        button: d.button,
        color: d.color,
        logo: d.logo,
        qs,
        done: d.done,
        closed,
    }))
}

#[derive(Clone, Deserialize, ToSchema)]
pub struct Reply {
    pub id: String,
    /// Tanlovda variant raqamlari, qolganida bitta matn
    pub values: Vec<String>,
    /// «Boshqa» tanlansa, o'zi yozgani
    #[serde(default)]
    pub other: String,
}
#[derive(Deserialize, ToSchema)]
pub struct SendForm {
    pub slug: String,
    /// Havoladagi manba
    pub source: Option<i64>,
    /// Havoladagi reklama nomi
    #[serde(default)]
    pub ad: String,
    pub replies: Vec<Reply>,
}
/// Lid kartasida turadigan javob. Savol keyin o'zgarsa ham o'zgarmaydi.
#[derive(Clone, Debug, Serialize, Deserialize, ToSchema)]
pub struct Told {
    pub id: String,
    pub label: String,
    pub kind: Ask,
    pub text: String,
}
/// Bitta javobni tekshirib, odam o'qiydigan matnga aylantiradi. Bo'sh javob: `None`.
fn read(q: &Question, r: Option<&Reply>) -> Result<Option<(Vec<String>, String)>, ApiError> {
    let values = r.map(|r| r.values.as_slice()).unwrap_or_default();
    let mut values: Vec<String> = values.iter().map(|v| v.trim().to_owned()).collect();
    values.retain(|v| !v.is_empty());
    let other = r.map_or("", |r| r.other.trim());
    let other = if q.other { other } else { "" };
    if values.is_empty() && other.is_empty() {
        return if q.req {
            Err(wrong(q, "to'ldiring"))
        } else {
            Ok(None)
        };
    }
    if other.chars().count() > 200 {
        return Err(wrong(q, "javob juda uzun"));
    }
    let limit = |n: i64, unit: &str| {
        if q.min.is_some_and(|m| n < i64::from(m)) {
            return Err(wrong(q, &format!("kamida {}{unit}", q.min.unwrap_or(0))));
        }
        if q.max.is_some_and(|m| n > i64::from(m)) {
            return Err(wrong(
                q,
                &format!("ko'pi bilan {}{unit}", q.max.unwrap_or(0)),
            ));
        }
        Ok(())
    };
    if q.kind.picks() {
        let mut names = vec![];
        values.dedup();
        for v in &values {
            let o = q.opts.iter().find(|o| o.id == *v);
            names.push(
                o.ok_or_else(|| wrong(q, "ro'yxatdan tanlang"))?
                    .name
                    .clone(),
            );
        }
        let own = usize::from(!other.is_empty());
        if q.kind != Ask::Checks && names.len() + own > 1 || names.len() > q.opts.len() {
            return Err(wrong(q, "bittasini tanlang"));
        }
        if q.kind == Ask::Checks {
            limit((names.len() + own) as i64, " ta tanlang")?;
        }
        if own > 0 {
            names.push(format!("Boshqa: {other}"));
        }
        return Ok(Some((values, names.join(", "))));
    }
    let [one] = values.as_slice() else {
        return Err(wrong(q, "bitta javob yozing"));
    };
    let one = one.replace(|c: char| c.is_control() && c != '\n', "");
    let bad = || wrong(q, "noto'g'ri yozilgan");
    let text = match q.kind {
        Ask::Text | Ask::Area => {
            let n = one.chars().count();
            if n > if q.kind == Ask::Text { 200 } else { 1000 } {
                return Err(wrong(q, "javob juda uzun"));
            }
            limit(n as i64, " ta belgi")?;
            one
        }
        Ask::Number => {
            limit(
                one.parse::<i32>()
                    .map_err(|_| wrong(q, "son yozing"))?
                    .into(),
                "",
            )?;
            one
        }
        Ask::Phone => parse_phone(&one).map_err(|_| wrong(q, "raqamni to'liq yozing"))?,
        Ask::Email => {
            let ok = one.split_once('@').is_some_and(|(a, b)| {
                !a.is_empty() && b.contains('.') && !b.starts_with('.') && !b.ends_with('.')
            });
            if !ok || one.len() > 120 || one.contains(char::is_whitespace) {
                return Err(bad());
            }
            one
        }
        Ask::Date => day_text(one.parse::<NaiveDate>().map_err(|_| bad())?),
        Ask::Time => {
            chrono::NaiveTime::parse_from_str(&one, "%H:%M").map_err(|_| bad())?;
            one
        }
        Ask::Rate => match one.as_str() {
            "1" | "2" | "3" | "4" | "5" => one,
            _ => return Err(bad()),
        },
        Ask::Agree if one == "ha" => "Rozi".into(),
        _ => return Err(bad()),
    };
    Ok(Some((vec![text.clone()], text)))
}
#[utoipa::path(post, path = "/api/open/forms", request_body = SendForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn send_form(State(s): State<AppState>, Json(f): Json<SendForm>) -> Result<(), ApiError> {
    let row = by_slug(&s.db, &f.slug).await?;
    let d = def_of(&row)?;
    let refuse = || ApiError::Refused(d.rule.closed.clone());
    if shut(&d, count(&s.db, row.id).await?).is_some() {
        return Err(refuse());
    }
    // Hamma tekshiruv navbatdan oldin: begona odam boshqalarning ishini ushlab turmaydi.
    let mut said: BTreeMap<String, Vec<String>> = BTreeMap::new();
    let mut own: BTreeMap<Std, (Vec<String>, String)> = BTreeMap::new();
    let mut told = vec![];
    for q in resolve(&s.db, &d).await? {
        let seen = q.when.as_ref().is_none_or(|w| {
            let got = said.get(&w.id);
            got.is_some_and(|v| v.iter().any(|x| w.any.contains(x)))
        });
        // Ko'rinmagan savolga yuborilgan javob olinmaydi.
        if !seen || q.kind.quiet() {
            continue;
        }
        let Some(got) = read(&q, f.replies.iter().find(|r| r.id == q.id))? else {
            continue;
        };
        said.insert(q.id.clone(), got.0.clone());
        told.push(Told {
            id: q.id,
            label: q.label,
            kind: q.kind,
            text: got.1.clone(),
        });
        if let Some(std) = q.std {
            own.insert(std, got);
        }
    }
    let text = |k: Std| own.get(&k).map(|x| x.1.clone()).unwrap_or_default();
    let id = |k: Std| own.get(&k).and_then(|x| x.0.first()?.parse::<i64>().ok());
    let name: String = text(Std::Name).chars().take(80).collect();
    let ad: String = f.ad.trim().chars().take(60).collect();
    let came = lead::Came {
        title: d.title.clone(),
        name,
        phone: text(Std::Phone),
        parent_name: text(Std::ParentName).chars().take(80).collect(),
        parent_phone: Some(text(Std::ParentPhone)).filter(|x| !x.is_empty()),
        note: text(Std::Note),
        told: vec![],
        at: Utc::now(),
        course_id: d.course_id.or(id(Std::Course)),
        branch_id: d.branch_id.or(id(Std::Branch)),
        source_id: f.source,
        said_source: id(Std::Source),
        stage_id: d.rule.stage_id,
        staff_id: d.rule.staff_id,
        mins: d.rule.mins,
        merge: d.rule.merge,
        author_id: row.author_id,
    };
    let txn = groups::lock(&s.db).await?;
    // Navbat kutguncha oxirgi joy band bo'lgan bo'lishi mumkin.
    if shut(&d, count(&txn, row.id).await?).is_some() {
        return Err(refuse());
    }
    let lead_id = lead::receive(&txn, came).await?;
    form_sent::Entity::insert(form_sent::ActiveModel {
        form_id: Set(row.id),
        lead_id: Set(lead_id),
        ad: Set(ad),
        answers: Set(serde_json::to_string(&told).expect("javoblar JSON bo'ladi")),
        at: Set(Utc::now()),
        ..Default::default()
    })
    .exec(&txn)
    .await?;
    Ok(txn.commit().await?)
}

// --- javoblar tahlili ---
#[derive(Serialize, ToSchema)]
pub struct FormAnswer {
    pub lead_id: i64,
    pub ad: String,
    pub at: DateTime<Utc>,
    pub answers: Vec<Told>,
}
/// Bitta formaga kelgan javoblar, yangisi oldinda. Raqam va email faqat ruxsati borga ko'rinadi.
// ponytail: oxirgi 2000 tasi, ko'paysa sana bo'yicha so'raladi.
#[utoipa::path(get, path = "/api/forms/{id}/answers", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = Vec<FormAnswer>), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn form_answers(
    State(s): State<AppState>,
    me: Me,
    Path(id): Path<i64>,
) -> Result<Json<Vec<FormAnswer>>, ApiError> {
    me.need(Area::Marketing, 1)?;
    me.need(Area::Lidlar, 1)?;
    let f = find(&s.db, &me, id).await?;
    let rows = form_sent::Entity::find()
        .filter(form_sent::Column::FormId.eq(f.id))
        .order_by_desc(form_sent::Column::Id)
        .limit(2000)
        .all(&s.db)
        .await?;
    let one = |r: form_sent::Model| FormAnswer {
        answers: told(&me, &r.answers),
        lead_id: r.lead_id,
        ad: r.ad,
        at: r.at,
    };
    Ok(Json(rows.into_iter().map(one).collect()))
}
fn told(me: &Me, saved: &str) -> Vec<Told> {
    let mut all: Vec<Told> = serde_json::from_str(saved).unwrap_or_default();
    all.retain(|a| me.can(Area::Telefon, 1) || !matches!(a.kind, Ask::Phone | Ask::Email));
    all
}

// --- lid kartasida ---
#[derive(Serialize, ToSchema)]
pub struct Sent {
    pub title: String,
    pub ad: String,
    pub at: DateTime<Utc>,
    pub answers: Vec<Told>,
}
/// Lid to'ldirgan formalar, yangisi oldinda. Raqam va email faqat ruxsati borga ko'rinadi.
pub(crate) async fn sent_by(
    db: &DatabaseConnection,
    me: &Me,
    leads: Vec<i64>,
) -> Result<Vec<Sent>, DbErr> {
    let rows = form_sent::Entity::find()
        .filter(form_sent::Column::LeadId.is_in(leads))
        .order_by_desc(form_sent::Column::Id)
        .limit(20)
        .all(db)
        .await?;
    let ids = rows.iter().map(|r| r.form_id);
    let known = form::Entity::find().filter(form::Column::Id.is_in(ids));
    let mut titles = BTreeMap::new();
    for f in known.all(db).await? {
        titles.insert(f.id, def_of(&f)?.title);
    }
    let one = |r: form_sent::Model| Sent {
        title: titles.get(&r.form_id).cloned().unwrap_or_default(),
        answers: told(me, &r.answers),
        ad: r.ad,
        at: r.at,
    };
    Ok(rows.into_iter().map(one).collect())
}

#[cfg(test)]
mod tests {
    use super::slug_of;

    #[test]
    fn slug_from_uzbek_title() {
        assert_eq!(slug_of("O'quv yili: qabul!"), "oquv-yili-qabul");
        assert_eq!(slug_of("Bepul  sinov — darsi"), "bepul-sinov-darsi");
        assert_eq!(slug_of("«»"), "forma");
    }
}
