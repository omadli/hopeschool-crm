//! Arxivdan butunlay o'chirish, faqat rahbar. Puli, davomati yoki boshqa tarixi bor narsa o'chmaydi:
//! unga bog'langan yozuvni bazaning o'zi (tashqi kalit) ushlab qoladi.
use axum::{Json, extract::State};
use sea_orm::{SqlErr, Statement, entity::prelude::*};
use serde::Deserialize;
use utoipa::ToSchema;

use crate::{
    ApiError, AppState, ErrorBody,
    audit::{self, Kind},
    auth::Me,
    entity::{account, staff},
    family, groups,
};

#[derive(Clone, Copy, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Thing {
    Oquvchi,
    Lid,
    Guruh,
    Kurs,
    Bayram,
    Xodim,
    Rol,
    Filial,
    Royxat,
}
/// Jadvali, tarixdagi nomi, avval nimalar ketadi, bo'lmasa nega.
struct Plan(
    &'static str,
    &'static str,
    &'static [&'static str],
    &'static str,
);
const USED: &str = "Boshqa yozuvlarda ishlatilgan, shuning uchun arxivda qoladi";
impl Thing {
    fn plan(self) -> Plan {
        match self {
            Self::Oquvchi => Plan(
                "student",
                "O'quvchi",
                &[
                    "DELETE FROM student_note WHERE student_id = $1",
                    "DELETE FROM relative WHERE student_id = $1",
                    "DELETE FROM discount WHERE student_id = $1",
                    "DELETE FROM pause WHERE enroll_id IN (SELECT id FROM enroll WHERE student_id = $1)",
                    "DELETE FROM message WHERE enroll_id IN (SELECT id FROM enroll WHERE student_id = $1)",
                    "DELETE FROM charge WHERE student_id = $1",
                    "DELETE FROM enroll WHERE student_id = $1",
                    "UPDATE lead SET student_id = NULL WHERE student_id = $1",
                ],
                "To'lovi yoki davomati bor, hisob buzilmasligi uchun arxivda qoladi",
            ),
            Self::Lid => Plan(
                "lead",
                "Lid",
                &[
                    "DELETE FROM lead_event WHERE lead_id = $1",
                    "DELETE FROM form_sent WHERE lead_id = $1",
                    "DELETE FROM site_lead WHERE lead_id = $1",
                    "UPDATE todo SET lead_id = NULL WHERE lead_id = $1",
                ],
                USED,
            ),
            Self::Guruh => Plan(
                "study_group",
                "Guruh",
                &[
                    "DELETE FROM group_plan WHERE group_id = $1",
                    "DELETE FROM lesson_move WHERE group_id = $1",
                    "DELETE FROM lesson_change WHERE group_id = $1",
                    "DELETE FROM reminder WHERE group_id = $1",
                    "DELETE FROM discount WHERE group_id = $1",
                    "DELETE FROM pause WHERE enroll_id IN (SELECT id FROM enroll WHERE group_id = $1)",
                    "DELETE FROM charge WHERE group_id = $1",
                    "UPDATE student_note SET enroll_id = NULL WHERE enroll_id IN (SELECT id FROM enroll WHERE group_id = $1)",
                    "DELETE FROM enroll WHERE group_id = $1",
                ],
                "Bu guruhda dars yoki to'lov bo'lgan, shuning uchun arxivda qoladi",
            ),
            Self::Xodim => Plan(
                "staff",
                "Xodim",
                &[],
                "Nomida guruh, dars, pul yoki boshqa yozuvlar bor, shuning uchun arxivda qoladi",
            ),
            Self::Filial => Plan(
                "branch",
                "Filial",
                &["DELETE FROM room WHERE branch_id = $1"],
                USED,
            ),
            Self::Kurs => Plan("course", "Kurs", &[], USED),
            Self::Bayram => Plan("holiday", "Bayram", &[], USED),
            Self::Rol => Plan("role", "Rol", &[], USED),
            Self::Royxat => Plan("list_item", "Ro'yxat", &[], USED),
        }
    }
}
#[derive(Deserialize, ToSchema)]
pub struct EraseForm {
    pub what: Thing,
    pub id: i64,
}
/// Arxivdagi yozuvni butunlay o'chiradi. Qaytarib bo'lmaydi.
#[utoipa::path(post, path = "/api/erase", request_body = EraseForm, responses((status = 200, description = "Bajarildi"), (status = 403, description = "Xato", body = ErrorBody), (status = 404, description = "Xato", body = ErrorBody), (status = 409, description = "Xato", body = ErrorBody)))]
pub async fn erase(
    State(s): State<AppState>,
    me: Me,
    Json(form): Json<EraseForm>,
) -> Result<(), ApiError> {
    me.owner()?;
    let Plan(table, title, first, why) = form.what.plan();
    let txn = groups::lock(&s.db).await?;
    let on = |sql: String| {
        Statement::from_sql_and_values(s.db.get_database_backend(), sql, [form.id.into()])
    };
    // Dasturning o'zi tayanadigan rol va bosqichlar (`key`) o'chmaydi.
    let own = match form.what {
        Thing::Rol | Thing::Royxat => "AND key IS NULL",
        _ => "",
    };
    let find = format!("SELECT name FROM {table} WHERE id = $1 AND archived_at IS NOT NULL {own}");
    let row = txn.query_one_raw(on(find)).await?;
    let name: String = row.ok_or(ApiError::NotFound)?.try_get_by_index(0)?;
    let refuse = |e: DbErr| match e.sql_err() {
        Some(SqlErr::ForeignKeyConstraintViolation(_)) => ApiError::Conflict(why),
        _ => e.into(),
    };
    for sql in first {
        txn.execute_raw(on((*sql).into())).await.map_err(refuse)?;
    }
    let mut login = None;
    if matches!(form.what, Thing::Xodim) {
        // Tushum kimning guruhidan kelgani: bu ustunda tashqi kalit yo'q.
        let paid = on("SELECT 1 FROM receipt WHERE teacher_id = $1 LIMIT 1".into());
        if txn.query_one_raw(paid).await?.is_some() {
            return Err(ApiError::Conflict(why));
        }
        let who = staff::Entity::find_by_id(form.id).one(&txn).await?;
        login = who.map(|w| w.account_id);
    }
    txn.execute_raw(on(format!("DELETE FROM {table} WHERE id = $1")))
        .await
        .map_err(refuse)?;
    if let Some(id) = login {
        let account = account::Entity::find_by_id(id).one(&txn).await?;
        let phone = account.map(|a| a.phone).unwrap_or_default();
        // Farzandi shu markazda o'qisa, kabineti qoladi.
        if family::kids(&txn, &phone).await?.is_empty() {
            for sql in [
                "DELETE FROM session WHERE account_id = $1",
                "UPDATE login SET account_id = NULL WHERE account_id = $1",
                "DELETE FROM account WHERE id = $1",
            ] {
                let backend = s.db.get_database_backend();
                txn.execute_raw(Statement::from_sql_and_values(backend, sql, [id.into()]))
                    .await?;
            }
        }
    }
    audit::write(
        &txn,
        Some(&me),
        Kind::Erase,
        format!("{title}: {name}"),
        vec![],
    )
    .await?;
    Ok(txn.commit().await?)
}
