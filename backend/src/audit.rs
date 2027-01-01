//! Amallar tarixi: o'zgarish bilan bitta tranzaksiyada yoziladi.
use axum::{
    Json,
    extract::{Query, State},
};
use chrono::{DateTime, Duration, NaiveDate, Utc};
use sea_orm::{
    ActiveValue::Set, Condition, ExprTrait, QueryOrder, QueryTrait, Statement, entity::prelude::*,
    sea_query::Func,
};
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};

use crate::{
    ApiError, AppState,
    auth::{Area, Me},
    entity::audit,
    timetable::midnight,
};

pub const PAGE: u64 = 20;
/// Manzildagi sahifa (1 dan) bazaniki (0 dan) bo'ladi. Haddan katta raqam bazaning soniga sig'maydi.
pub fn nth(page: Option<u64>) -> u64 {
    page.unwrap_or(1).clamp(1, 1_000_000) - 1
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Add,
    Edit,
    Archive,
    Restore,
    Erase,
}
impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Add => "add",
            Self::Edit => "edit",
            Self::Archive => "archive",
            Self::Restore => "restore",
            Self::Erase => "erase",
        }
    }
    pub fn archived(yes: bool) -> Self {
        if yes { Self::Archive } else { Self::Restore }
    }
}

/// O'zgargan maydonlar: "Ismi: A → B".
pub fn diff<const N: usize>(fields: [(&str, &str, &str); N]) -> Vec<String> {
    let show = |v: &str| {
        if v.is_empty() {
            "bo'sh".to_owned()
        } else {
            v.to_owned()
        }
    };
    fields
        .into_iter()
        .filter(|(_, old, new)| old != new)
        .map(|(name, old, new)| format!("{name}: {} → {}", show(old), show(new)))
        .collect()
}

pub async fn write<C: ConnectionTrait>(
    db: &C,
    me: Option<&Me>,
    kind: Kind,
    what: String,
    changes: Vec<String>,
) -> Result<(), DbErr> {
    audit::Entity::insert(audit::ActiveModel {
        at: Set(Utc::now()),
        staff_id: Set(me.map(|m| m.staff_id)),
        who: Set(me.map_or("Server".into(), |m| m.name.clone())),
        kind: Set(kind.as_str().into()),
        what: Set(what),
        changes: Set(serde_json::to_string(&changes).expect("matnlar JSON bo'ladi")),
        ..Default::default()
    })
    .exec_without_returning(db)
    .await?;
    Ok(())
}

#[derive(Deserialize, IntoParams)]
pub struct AuditFilter {
    pub q: Option<String>,
    pub who: Option<String>,
    #[param(inline)]
    pub kind: Option<Kind>,
    pub from: Option<NaiveDate>,
    pub to: Option<NaiveDate>,
    /// 1 dan boshlanadi
    pub page: Option<u64>,
}

#[derive(Serialize, ToSchema)]
pub struct AuditRow {
    pub id: i64,
    pub at: DateTime<Utc>,
    pub who: String,
    pub kind: Kind,
    pub what: String,
    pub changes: Vec<String>,
}
#[derive(Serialize, ToSchema)]
pub struct AuditPage {
    pub rows: Vec<AuditRow>,
    pub total: u64,
    pub pages: u64,
    /// Filtr uchun: tarixda bor hamma ismlar
    pub people: Vec<String>,
}

/// Toshkent kuni bo'yicha, ikkala kun ham kiradi.
pub fn between(at: impl ColumnTrait, from: Option<NaiveDate>, to: Option<NaiveDate>) -> Condition {
    Condition::all()
        .add_option(from.map(|d| at.gte(midnight(d))))
        .add_option(to.map(|d| at.lt(midnight(d) + Duration::days(1))))
}
pub fn has(column: impl sea_orm::IntoSimpleExpr, text: &str) -> Expr {
    Expr::expr(Func::lower(column.into_simple_expr())).like(format!("%{}%", text.to_lowercase()))
}

#[utoipa::path(get, path = "/api/audit", params(AuditFilter), responses((status = 200, description = "Bajarildi", body = AuditPage)))]
pub async fn actions(
    State(s): State<AppState>,
    me: Me,
    Query(f): Query<AuditFilter>,
) -> Result<Json<AuditPage>, ApiError> {
    me.everywhere(Area::Tarix, 1)?;
    let text = f.q.as_deref().map(str::trim).filter(|t| !t.is_empty());
    let query = audit::Entity::find()
        .filter(between(audit::Column::At, f.from, f.to))
        .apply_if(f.who, |q, v| q.filter(audit::Column::Who.eq(v)))
        .apply_if(f.kind, |q, v| q.filter(audit::Column::Kind.eq(v.as_str())))
        .apply_if((!me.can(Area::Maosh, 1)).then_some("Maosh%"), |q, v| {
            q.filter(audit::Column::What.not_like(v))
        })
        .apply_if(text, |q, v| {
            q.filter(
                Condition::any()
                    .add(has(audit::Column::What, v))
                    .add(has(audit::Column::Changes, v)),
            )
        });
    let pager = query.order_by_desc(audit::Column::Id).paginate(&s.db, PAGE);
    let count = pager.num_items_and_pages().await?;
    let rows = pager
        .fetch_page(nth(f.page))
        .await?
        .into_iter()
        .map(|a| AuditRow {
            id: a.id,
            at: a.at,
            who: a.who,
            kind: serde_json::from_value(a.kind.into()).unwrap_or(Kind::Edit),
            what: a.what,
            changes: serde_json::from_str(&a.changes).unwrap_or_default(),
        })
        .collect();
    // Indeks bo'ylab ismdan ismga sakraydi: DISTINCT butun tarixni o'qir edi.
    let names = "WITH RECURSIVE t(who) AS (SELECT min(who) FROM audit UNION ALL SELECT (SELECT min(who) FROM audit WHERE who > t.who) FROM t WHERE t.who IS NOT NULL) SELECT who FROM t WHERE who IS NOT NULL";
    let people =
        s.db.query_all_raw(Statement::from_string(s.db.get_database_backend(), names));
    let people = people.await?.into_iter().map(|r| r.try_get_by_index(0));
    let people = people.collect::<Result<Vec<String>, _>>()?;
    Ok(Json(AuditPage {
        rows,
        total: count.number_of_items,
        pages: count.number_of_pages,
        people,
    }))
}

/// Katta-kichik harfga qaramay tengmi?
pub fn same(column: impl sea_orm::IntoSimpleExpr, text: &str) -> Expr {
    ExprTrait::eq(
        Expr::expr(Func::lower(column.into_simple_expr())),
        text.to_lowercase(),
    )
}
