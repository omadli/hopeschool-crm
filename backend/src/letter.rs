//! Xodimning ota-ona va o'quvchilarga botdan yozgan xabari, uning tarixi va kelgan javoblar.
use std::collections::BTreeMap;

use axum::{
    Json,
    extract::{Path, Query, State},
};
use chrono::{DateTime, Utc};
use sea_orm::{ActiveValue::Set, QueryOrder, QuerySelect, QueryTrait, entity::prelude::*};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind, PAGE},
    auth::{Area, Me, Signed},
    bot::{Bot, Fail},
    entity::{album, chat, enroll, lesson, letter, letter_to, shot, staff, student, study_group},
    family::Parents,
    groups,
    look::{BOLD, whose},
    notice, settings, students,
};

#[derive(Clone, Copy, PartialEq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// O'zi ko'radigan hamma guruh
    Hamma,
    Guruhlar,
    Oquvchilar,
}
#[derive(Clone, Copy, PartialEq, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Side {
    Ota,
    Oquvchi,
    Ikkalasi,
}
#[derive(Deserialize, ToSchema)]
pub struct Target {
    pub scope: Scope,
    /// Guruh yoki o'quvchi raqamlari. "Hamma" uchun bo'sh
    pub ids: Vec<i64>,
    pub side: Side,
}
#[derive(Deserialize, ToSchema)]
pub struct LetterForm {
    #[serde(flatten)]
    pub to: Target,
    pub text: String,
}
#[derive(Serialize, ToSchema)]
pub struct Reach {
    /// Nechta odamga boradi
    pub people: usize,
    /// Botga ulanmagani uchun xabar yetmaydigan o'quvchilar
    pub missed: Vec<String>,
}

struct Found {
    title: String,
    /// Telegram → farzandlari ismi va ota-onami. Ikki farzandi bo'lsa ham bitta xabar boradi.
    chats: BTreeMap<i64, (Vec<String>, bool)>,
    missed: Vec<String>,
}
async fn find<C: ConnectionTrait>(db: &C, me: &Me, to: &Target) -> Result<Found, ApiError> {
    if to.scope != Scope::Hamma && (to.ids.is_empty() || to.ids.len() > 500) {
        return Err(ApiError::Invalid("Kimga yuborishni tanlang"));
    }
    let mut kids = student::Entity::find().filter(student::Column::ArchivedAt.is_null());
    let mut title = String::from("Hamma");
    if to.scope == Scope::Oquvchilar {
        kids = kids
            .filter(students::scope(me))
            .filter(student::Column::Id.is_in(to.ids.iter().copied()));
    } else {
        let some = (to.scope == Scope::Guruhlar).then_some(&to.ids);
        let list = study_group::Entity::find()
            .filter(groups::scope(me))
            .filter(study_group::Column::ArchivedAt.is_null())
            .apply_if(some, |q, ids| {
                q.filter(study_group::Column::Id.is_in(ids.iter().copied()))
            })
            .order_by_asc(study_group::Column::Name)
            .all(db)
            .await?;
        if some.is_some_and(|ids| ids.iter().any(|id| list.iter().all(|g| g.id != *id))) {
            return Err(ApiError::NotFound);
        }
        if some.is_some() {
            let names: Vec<_> = list.iter().map(|g| g.name.as_str()).collect();
            title = if names.len() > 4 {
                format!("{} ta guruh", names.len())
            } else {
                names.join(", ")
            };
        }
        let open = enroll::Entity::find()
            .select_only()
            .column(enroll::Column::StudentId)
            .filter(enroll::Column::GroupId.is_in(list.iter().map(|g| g.id)))
            .filter(enroll::Column::ToDay.is_null())
            .into_query();
        kids = kids.filter(student::Column::Id.in_subquery(open));
    }
    let kids = kids.order_by_asc(student::Column::Name).all(db).await?;
    if to.scope == Scope::Oquvchilar {
        if to.ids.iter().any(|id| kids.iter().all(|k| k.id != *id)) {
            return Err(ApiError::NotFound);
        }
        title = match kids.as_slice() {
            [one] => one.name.clone(),
            many => format!("{} ta o'quvchi", many.len()),
        };
    }
    let parents = Parents::of(db, kids.iter()).await?;
    let phones = kids.iter().filter_map(|s| s.phone.as_ref());
    let known = chat::Entity::find()
        .filter(chat::Column::Phone.is_in(phones.chain(parents.phones())))
        .filter(chat::Column::OffAt.is_null())
        .all(db)
        .await?;
    let (mut chats, mut missed) = (BTreeMap::<i64, (Vec<String>, bool)>::new(), vec![]);
    for kid in kids {
        let mut got = false;
        for c in &known {
            let parent = to.side != Side::Oquvchi && parents.has(kid.id, &c.phone);
            let own = to.side != Side::Ota && kid.phone.as_ref() == Some(&c.phone);
            if parent || own {
                got = true;
                let row = chats.entry(c.telegram_id).or_default();
                row.0.push(kid.name.clone());
                row.1 |= parent;
            }
        }
        if !got {
            missed.push(kid.name);
        }
    }
    Ok(Found {
        title,
        chats,
        missed,
    })
}

#[utoipa::path(post, path = "/api/letters/reach", request_body = Target, responses((status = 200, description = "Bajarildi", body = Reach), (status = 404, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn letter_reach(
    State(s): State<AppState>,
    me: Me,
    Json(to): Json<Target>,
) -> Result<Json<Reach>, ApiError> {
    me.need(Area::Xabarlar, 1)?;
    let f = find(&s.db, &me, &to).await?;
    Ok(Json(Reach {
        people: f.chats.len(),
        missed: f.missed,
    }))
}

#[utoipa::path(post, path = "/api/letters", request_body = LetterForm, responses((status = 200, description = "Bajarildi"), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody), (status = 422, description = "Xato", body = ErrorBody)))]
pub async fn send_letter(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<LetterForm>,
) -> Result<(), ApiError> {
    me.need(Area::Xabarlar, 1)?;
    // Boshqaruv belgilari bot matnida qalin va iqtibosni bildiradi.
    let text = form.text.replace("\r\n", "\n");
    let text = text.replace(|c: char| c.is_control() && c != '\n', "");
    let text = text.trim();
    if text.is_empty() {
        return Err(ApiError::Invalid("Xabarni yozing"));
    }
    if text.chars().count() > 1000 {
        return Err(ApiError::Invalid("Xabar 1000 belgidan oshmasin"));
    }
    // Navbat: ikki marta bosilsa, ikkinchisi birinchisini ko'radi.
    let txn = groups::lock(&s.db).await?;
    let f = find(&txn, &me, &form.to).await?;
    if f.chats.is_empty() {
        return Err(ApiError::Conflict("Bu odamlar hali botga ulanmagan"));
    }
    let now = Utc::now();
    let twin = letter::Entity::find()
        .filter(letter::Column::StaffId.eq(me.staff_id))
        .filter(letter::Column::At.gt(now - chrono::Duration::minutes(1)))
        .filter(letter::Column::Title.eq(&f.title))
        .filter(letter::Column::Text.eq(text));
    if twin.one(&txn).await?.is_some() {
        return Err(ApiError::Conflict("Bu xabar hozirgina yuborildi"));
    }
    let what = format!("Xabar yuborildi: {}, {} kishiga", f.title, f.chats.len());
    save(&txn, &me, text, f, None).await?;
    audit::write(&txn, Some(&me), Kind::Add, what, vec![text.to_owned()]).await?;
    Ok(txn.commit().await?)
}

async fn save<C: ConnectionTrait>(
    db: &C,
    me: &Me,
    text: &str,
    f: Found,
    album_id: Option<i64>,
) -> Result<(), DbErr> {
    let row = letter::ActiveModel {
        staff_id: Set(me.staff_id),
        branch_id: Set(me.branch_id),
        who: Set(me.name.clone()),
        title: Set(f.title.clone()),
        text: Set(text.to_owned()),
        missed: Set(i32::try_from(f.missed.len()).unwrap_or(i32::MAX)),
        at: Set(Utc::now()),
        album_id: Set(album_id),
        ..Default::default()
    };
    let id = row.insert(db).await?.id;
    let rows = f
        .chats
        .into_iter()
        .map(|(to, (names, parent))| letter_to::ActiveModel {
            letter_id: Set(id),
            telegram_id: Set(to),
            names: Set(names.join(", ")),
            parent: Set(parent),
            error: Set(String::new()),
            reply: Set(String::new()),
            ..Default::default()
        });
    // Bitta so'rovda o'zgaruvchilar soni cheklangan.
    for part in rows.collect::<Vec<_>>().chunks(500) {
        letter_to::Entity::insert_many(part.to_vec())
            .exec_without_returning(db)
            .await?;
    }
    Ok(())
}
const TEACHER: &str = "O'qituvchi: ";
/// Jadval o'zgarganini guruhdagilarga, ota-onasiga va o'qituvchisiga aytadi. O'zgarish bilan bitta tranzaksiyada.
pub async fn announce<C: ConnectionTrait>(
    db: &C,
    me: &Me,
    (group, teacher): (i64, i64),
    head: String,
    mut lines: Vec<String>,
) -> Result<(), ApiError> {
    let to = Target {
        scope: Scope::Guruhlar,
        ids: vec![group],
        side: Side::Ikkalasi,
    };
    let mut f = find(db, me, &to).await?;
    if teacher != me.staff_id {
        for chat in notice::staff_chats(db, teacher).await? {
            let row = f.chats.entry(chat).or_default();
            if row.0.is_empty() {
                row.0.push("O'qituvchi".into());
            }
        }
    }
    if f.chats.is_empty() && f.missed.is_empty() {
        return Ok(());
    }
    // Telegram xabari 4096 belgidan oshmaydi.
    if lines.len() > 20 {
        let more = lines.split_off(20).len();
        lines.push(format!("va yana {more} ta dars, jadvali kabinetda"));
    }
    if let Some(w) = staff::Entity::find_by_id(teacher).one(db).await? {
        lines.push(format!("{TEACHER}{}", w.name));
    }
    let text = format!("{head}\n\n{}", lines.join("\n"));
    Ok(save(db, me, &text, f, None).await?)
}
/// Dars lavhalarini guruhdagi ota-onalarga navbatga qo'yadi. Qaytadi: necha kishiga.
pub async fn share<C: ConnectionTrait>(
    db: &C,
    me: &Me,
    a: &album::Model,
    title: String,
) -> Result<usize, ApiError> {
    let to = Target {
        scope: Scope::Guruhlar,
        ids: vec![a.group_id],
        side: Side::Ota,
    };
    let mut f = find(db, me, &to).await?;
    if f.chats.is_empty() {
        return Err(ApiError::Conflict(
            "Bu guruhdagi ota-onalar hali botga ulanmagan",
        ));
    }
    f.title = title;
    let people = f.chats.len();
    save(db, me, &a.note, f, Some(a.id)).await?;
    Ok(people)
}

#[derive(Deserialize, IntoParams)]
pub struct LetterFilter {
    /// 1 dan boshlanadi
    pub page: Option<u64>,
}
#[derive(Serialize, ToSchema)]
pub struct LetterReply {
    pub names: String,
    pub parent: bool,
    pub text: String,
    pub at: Option<DateTime<Utc>>,
}
#[derive(Serialize, ToSchema)]
pub struct LetterRow {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub who: String,
    pub title: String,
    pub text: String,
    pub total: usize,
    pub sent: usize,
    pub failed: usize,
    /// Botga ulanmagan o'quvchilar soni
    pub missed: i32,
    pub replies: Vec<LetterReply>,
}
#[derive(Serialize, ToSchema)]
pub struct LetterPage {
    pub rows: Vec<LetterRow>,
    pub pages: u64,
}
#[utoipa::path(get, path = "/api/letters", params(LetterFilter), responses((status = 200, description = "Bajarildi", body = LetterPage)))]
pub async fn letters(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<LetterFilter>,
) -> Result<Json<LetterPage>, ApiError> {
    me.need(Area::Xabarlar, 1)?;
    // O'qituvchi faqat o'zinikini, filial xodimi o'z filialinikini ko'radi.
    let mut query = letter::Entity::find();
    if me.is_teacher() {
        query = query.filter(letter::Column::StaffId.eq(me.staff_id));
    } else if let Some(b) = me.branch_id {
        query = query.filter(letter::Column::BranchId.eq(b));
    }
    let pager = query
        .order_by_desc(letter::Column::Id)
        .paginate(&s.db, PAGE);
    let pages = pager.num_pages().await?;
    let list = pager.fetch_page(audit::nth(f.page)).await?;
    let mut to: BTreeMap<i64, Vec<letter_to::Model>> = BTreeMap::new();
    let all = letter_to::Entity::find()
        .filter(letter_to::Column::LetterId.is_in(list.iter().map(|l| l.id)))
        .order_by_asc(letter_to::Column::RepliedAt);
    for t in all.all(&s.db).await? {
        to.entry(t.letter_id).or_default().push(t);
    }
    let rows = list.into_iter().map(|l| {
        let to = to.remove(&l.id).unwrap_or_default();
        LetterRow {
            id: l.id,
            at: l.at,
            who: l.who,
            title: l.title,
            text: l.text,
            total: to.len(),
            sent: to.iter().filter(|t| t.sent_at.is_some()).count(),
            failed: to.iter().filter(|t| !t.error.is_empty()).count(),
            missed: l.missed,
            replies: to
                .into_iter()
                .filter(|t| !t.reply.is_empty())
                .map(|t| LetterReply {
                    names: t.names,
                    parent: t.parent,
                    text: t.reply,
                    at: t.replied_at,
                })
                .collect(),
        }
    });
    Ok(Json(LetterPage {
        rows: rows.collect(),
        pages,
    }))
}

#[derive(Serialize, ToSchema)]
pub struct Received {
    pub id: i64,
    pub at: Option<DateTime<Utc>>,
    pub who: String,
    pub text: String,
}
/// Kabinetda: shu odamning botiga farzandi haqida borgan oxirgi xabarlar.
#[utoipa::path(get, path = "/api/family/{id}/letters", params(("id" = i64, Path)), responses((status = 200, description = "Bajarildi", body = [Received]), (status = 404, description = "Xato", body = ErrorBody)))]
pub async fn family_letters(
    State(s): State<AppState>,
    who: Signed,
    Path(id): Path<i64>,
) -> Result<Json<Vec<Received>>, ApiError> {
    let kid = who.kids.iter().find(|k| k.id == id);
    let kid = kid.ok_or(ApiError::NotFound)?;
    let chats = chat::Entity::find()
        .filter(chat::Column::Phone.eq(&who.phone))
        .all(&s.db)
        .await?;
    let rows = letter_to::Entity::find()
        .find_also_related(letter::Entity)
        .filter(letter_to::Column::TelegramId.is_in(chats.iter().map(|c| c.telegram_id)))
        .filter(letter_to::Column::SentAt.is_not_null())
        .order_by_desc(letter_to::Column::Id)
        .limit(100)
        .all(&s.db)
        .await?;
    let own = rows.into_iter().filter_map(|(t, l)| {
        let l = l.filter(|_| t.names.split(", ").any(|n| n == kid.name))?;
        let text = l.text.replace("{ism}", &t.names);
        Some(Received {
            id: t.id,
            at: t.sent_at,
            who: l.who,
            text: match l.album_id {
                Some(_) => format!("{}\n{text}", l.title).trim_end().to_owned(),
                None => text,
            },
        })
    });
    Ok(Json(own.take(20).collect()))
}

/// Lavha olingan darsning o'qituvchisi: o'rniga boshqasi kirgan bo'lsa, o'sha.
async fn taught(db: &DatabaseConnection, album: i64) -> Result<String, DbErr> {
    let Some(a) = album::Entity::find_by_id(album).one(db).await? else {
        return Ok(String::new());
    };
    let held = lesson::Entity::find()
        .filter(lesson::Column::GroupId.eq(a.group_id))
        .filter(lesson::Column::Day.eq(a.day))
        .one(db)
        .await?;
    let id = match held {
        Some(l) => l.teacher_id,
        None => {
            let g = study_group::Entity::find_by_id(a.group_id).one(db).await?;
            g.map_or(0, |g| g.teacher_id)
        }
    };
    notice::teacher(db, id).await
}
fn letter_text(center: &str, l: &letter::Model, t: &letter_to::Model) -> String {
    let text = l.text.replace("{ism}", &t.names);
    // Jadval o'zgargani: sarlavhasi qalin, har bir darsi alohida ko'rinadi.
    let news = [
        ("🔄", "Dars ko'chirildi:"),
        ("✅", "Dars o'z vaqtiga qaytdi:"),
        ("❌", "Dars bekor qilindi:"),
        ("✅", "Dars tiklandi:"),
        ("📆", "Qo'shimcha dars:"),
        ("📆", "Dars jadvali o'zgardi:"),
    ];
    let found = news.iter().find(|(_, x)| text.starts_with(x));
    let body = match (found, text.split_once("\n\n")) {
        (Some((sign, head)), Some((title, lines))) => {
            let group = title.trim_start_matches(head).trim();
            let lines: Vec<_> = lines
                .lines()
                .map(|x| match x.split_once(" o'rniga ") {
                    Some((old, new)) => format!("❌ Eski vaqti: {old}\n✅ Yangi vaqti: {new}"),
                    None if x.starts_with(TEACHER) => format!("👤 {x}"),
                    None => format!("⏰ {x}"),
                })
                .collect();
            let kids = if t.parent {
                format!("\n{}", whose(&t.names, true))
            } else {
                String::new()
            };
            return format!(
                "{BOLD}{sign} {}{kids}\n📚 {group}\n{}",
                head.trim_end_matches(':'),
                lines.join("\n")
            );
        }
        _ => format!("{BOLD}📣 {center}\n\n{text}"),
    };
    format!("{body}\n\n👤 {}\n💬 Javobingizni shu yerga yozing", l.who)
}
/// Navbatdagilarni yuboradi. Bitta odamga ketmasa, qolganlari kutib qolmaydi.
pub async fn tick(db: &DatabaseConnection, bot: &Bot, now: DateTime<Utc>) -> Result<(), Fail> {
    let started = std::time::Instant::now();
    let rows = letter_to::Entity::find()
        .find_also_related(letter::Entity)
        .filter(letter_to::Column::SentAt.is_null())
        .filter(letter_to::Column::Error.eq(""))
        .order_by_asc(letter_to::Column::Id)
        .limit(25)
        .all(db)
        .await?;
    if rows.is_empty() {
        return Ok(());
    }
    let center = settings::load_center(db).await?.name;
    for (t, l) in rows {
        let Some(l) = l else { continue };
        // Davomat xabarlari ham shu navbatchida: ular ko'p kutib qolmaydi.
        if started.elapsed().as_secs() > 30 {
            break;
        }
        let row = || letter_to::Entity::update_many().filter(letter_to::Column::Id.eq(t.id));
        let sent = if let Some(id) = l.album_id {
            let own = shot::Entity::find().filter(shot::Column::AlbumId.eq(id));
            let own = own.order_by_asc(shot::Column::Id).all(db).await?;
            let media = own.into_iter().map(|x| notice::Media {
                video: x.video,
                file_id: x.file_id.unwrap_or_default(),
            });
            let place = l.title.trim_start_matches("Lavhalar: ");
            let kids = format!("\n{}", whose(&t.names, t.parent));
            let who = taught(db, id).await?;
            let text = crate::shot::caption(&kids, place, &who, &l.text);
            let media: Vec<_> = media.collect();
            notice::show(bot, || notice::plain(t.telegram_id, now), &media, &text).await
        } else {
            let text = letter_text(&center, &l, &t);
            notice::send(bot, t.telegram_id, &text, &[], None, now).await
        };
        match sent {
            Ok(()) => {
                row()
                    .col_expr(letter_to::Column::SentAt, Expr::value(Utc::now()))
                    .exec(db)
                    .await?;
            }
            Err(Fail::Refused(why)) if !why.contains("Unauthorized") => {
                notice::refused(db, t.telegram_id, &why).await?;
                row()
                    .col_expr(letter_to::Column::Error, Expr::value(why))
                    .exec(db)
                    .await?;
            }
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

/// Bir hafta ichida xabar olgan odam botga yozsa, bu unga javob. Qaytadi: xodimning chatlari va unga matn.
pub async fn reply<C: ConnectionTrait>(
    db: &C,
    from: i64,
    text: &str,
) -> Result<Option<(Vec<i64>, String)>, DbErr> {
    let now = Utc::now();
    let last = letter_to::Entity::find()
        .find_also_related(letter::Entity)
        .filter(letter_to::Column::TelegramId.eq(from))
        .filter(letter_to::Column::SentAt.gt(now - chrono::Duration::days(7)))
        .order_by_desc(letter_to::Column::Id)
        .one(db)
        .await?;
    let Some((t, Some(l))) = last else {
        return Ok(None);
    };
    let text = text.replace(|c: char| c.is_control() && c != '\n', "");
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    let whole = format!("{}\n{text}", t.reply);
    let whole: String = whole.trim().chars().take(4000).collect();
    letter_to::Entity::update_many()
        .col_expr(letter_to::Column::Reply, Expr::value(whole))
        .col_expr(letter_to::Column::RepliedAt, Expr::value(now))
        .filter(letter_to::Column::Id.eq(t.id))
        .exec(db)
        .await?;
    let who = if t.parent { " (ota-onasi)" } else { "" };
    let short: String = text.chars().take(1500).collect();
    let own: String = match l.album_id {
        Some(_) => l.title.clone(),
        None => l
            .text
            .replace("{ism}", &t.names)
            .lines()
            .next()
            .unwrap_or("")
            .chars()
            .take(150)
            .collect(),
    };
    let note = format!(
        "{BOLD}💬 Xabaringizga javob keldi\n\n👤 {}{who}\n📣 Siz yozgan edingiz: {own}\n\n{}",
        t.names,
        crate::look::quote(&short)
    );
    let chats = notice::staff_chats(db, l.staff_id).await?;
    Ok(Some((chats, note)))
}
