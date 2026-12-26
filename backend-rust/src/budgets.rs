//! Budget selection and storage (`common/budgets/budget-select.ts`).

use std::collections::HashMap;

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::{Map, Value};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    error::ApiError,
    http::{date, filled},
    js,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Owner {
    Category(Uuid),
    Subcategory(Uuid),
}

impl Owner {
    fn split(self) -> (Option<Uuid>, Option<Uuid>) {
        match self {
            Self::Category(id) => (Some(id), None),
            Self::Subcategory(id) => (None, Some(id)),
        }
    }
}

#[derive(Clone, Debug, sqlx::FromRow)]
pub struct Budget {
    pub id: Uuid,
    pub amount: Decimal,
    pub start_date: NaiveDate,
    pub end_date: NaiveDate,
    pub category_id: Option<Uuid>,
    pub subcategory_id: Option<Uuid>,
}

const COLUMNS: &str = "id, amount, start_date, end_date, category_id, subcategory_id";

pub fn wide_start() -> NaiveDate {
    NaiveDate::from_ymd_opt(1970, 1, 1).unwrap_or_default()
}

pub fn wide_end() -> NaiveDate {
    NaiveDate::from_ymd_opt(9999, 12, 31).unwrap_or_default()
}

/// "monthly" for an exact calendar month, "annual" for an exact calendar year.
pub fn derive_period(start: NaiveDate, end: NaiveDate) -> Option<&'static str> {
    if start == wide_start() && end == wide_end() {
        return None;
    }
    if start.day() == 1 && js::ymd(start.year(), i64::from(start.month()) + 1, 0) == Some(end) {
        return Some("monthly");
    }
    let year = start.year();
    (NaiveDate::from_ymd_opt(year, 1, 1) == Some(start) && NaiveDate::from_ymd_opt(year, 12, 31) == Some(end))
        .then_some("annual")
}

/// The most recently updated budget that covers `on`.
pub async fn active(db: &PgPool, owner: Owner, on: NaiveDate) -> Result<Option<Budget>, sqlx::Error> {
    let (category, subcategory) = owner.split();
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM budgets
         WHERE (category_id = $1 OR subcategory_id = $2) AND start_date <= $3 AND end_date >= $3
         ORDER BY updated_at DESC, created_at DESC, id DESC LIMIT 1"
    )))
    .bind(category)
    .bind(subcategory)
    .bind(on)
    .fetch_optional(db)
    .await
}

/// Like [`active`] for many owners of one kind at once.
pub async fn active_batch(
    db: &PgPool,
    subcategories: bool,
    ids: &[Uuid],
    on: NaiveDate,
) -> Result<HashMap<Uuid, Budget>, sqlx::Error> {
    let column = if subcategories { "subcategory_id" } else { "category_id" };
    let rows: Vec<Budget> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT DISTINCT ON ({column}) {COLUMNS} FROM budgets
         WHERE {column} = ANY($1) AND start_date <= $2 AND end_date >= $2
         ORDER BY {column}, updated_at DESC, created_at DESC, id DESC"
    )))
    .bind(ids)
    .bind(on)
    .fetch_all(db)
    .await?;
    Ok(rows
        .into_iter()
        .filter_map(|b| Some((if subcategories { b.subcategory_id } else { b.category_id }?, b)))
        .collect())
}

pub struct Effective {
    pub budget: Budget,
    pub source: &'static str,
}

/// A subcategory budget wins over a category budget.
pub async fn effective(
    db: &PgPool,
    category: Uuid,
    subcategory: Option<Uuid>,
    on: NaiveDate,
) -> Result<Option<Effective>, sqlx::Error> {
    if let Some(id) = subcategory
        && let Some(budget) = active(db, Owner::Subcategory(id), on).await?
    {
        return Ok(Some(Effective { budget, source: "subcategory" }));
    }
    let budget = active(db, Owner::Category(category), on).await?;
    Ok(budget.map(|budget| Effective { budget, source: "category" }))
}

/// Updates the budget with the same dates, or creates one.
pub async fn upsert(
    db: &PgPool,
    owner: Owner,
    user: Option<Uuid>,
    amount: Decimal,
    start: NaiveDate,
    end: NaiveDate,
) -> Result<(), sqlx::Error> {
    let (category, subcategory) = owner.split();
    let updated = sqlx::query(
        "UPDATE budgets SET amount = $4, updated_at = now() WHERE id =
           (SELECT id FROM budgets WHERE (category_id = $1 OR subcategory_id = $2) AND start_date = $3 AND end_date = $5 LIMIT 1)",
    )
    .bind(category)
    .bind(subcategory)
    .bind(start)
    .bind(amount)
    .bind(end)
    .execute(db)
    .await?;
    if updated.rows_affected() == 0 {
        sqlx::query(
            "INSERT INTO budgets (category_id, subcategory_id, user_id, amount, start_date, end_date) VALUES ($1, $2, $3, $4, $5, $6)",
        )
        .bind(category)
        .bind(subcategory)
        .bind(user)
        .bind(amount)
        .bind(start)
        .bind(end)
        .execute(db)
        .await?;
    }
    Ok(())
}

pub async fn remove(
    db: &PgPool,
    owner: Owner,
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
) -> Result<u64, sqlx::Error> {
    let (category, subcategory) = owner.split();
    let done = sqlx::query(
        "DELETE FROM budgets WHERE (category_id = $1 OR subcategory_id = $2)
         AND ($3::date IS NULL OR start_date = $3) AND ($4::date IS NULL OR end_date = $4)",
    )
    .bind(category)
    .bind(subcategory)
    .bind(start)
    .bind(end)
    .execute(db)
    .await?;
    Ok(done.rows_affected())
}

/// The dates of a budget: explicit dates, else the current month or year, else no limit.
pub fn date_range(
    period: Option<&str>,
    start: Option<NaiveDate>,
    end: Option<NaiveDate>,
    now: DateTime<Utc>,
) -> (NaiveDate, NaiveDate) {
    if let (Some(s), Some(e)) = (start, end) {
        return (s, e);
    }
    let (year, month) = (now.year(), i64::from(now.month()));
    let range = match period {
        Some("monthly") => (js::ymd(year, month, 1), js::ymd(year, month + 1, 0)),
        Some("annual") => (js::ymd(year, 1, 1), js::ymd(year, 12, 31)),
        _ => (None, None),
    };
    match range {
        (Some(s), Some(e)) => (s, e),
        _ => (wide_start(), wide_end()),
    }
}

/// Adds the four budget fields of a category or subcategory response.
pub fn display(out: &mut Map<String, Value>, b: Option<&Budget>) {
    out.insert("budgetAmount".into(), b.map_or(Value::Null, |b| js::dec_str(b.amount).into()));
    out.insert("budgetPeriod".into(), b.and_then(|b| derive_period(b.start_date, b.end_date)).into());
    out.insert("budgetStartDate".into(), b.map(|b| b.start_date.to_string()).into());
    out.insert("budgetEndDate".into(), b.map(|b| b.end_date.to_string()).into());
}

/// `new Decimal(amount.toString())`
fn amount(v: &Value) -> Result<Decimal, ApiError> {
    match v {
        Value::Number(n) => n.as_f64().and_then(js::decimal_from_f64),
        Value::String(s) => js::decimal_from_text(s),
        _ => None,
    }
    .ok_or_else(|| ApiError::internal(format!("[DecimalError] Invalid argument: {v}")))
}

/// Applies the budget fields of a create or update request.
/// An absent `budgetAmount` changes nothing; null removes budgets.
pub async fn apply(db: &PgPool, owner: Owner, user: Option<Uuid>, dto: &Map<String, Value>) -> Result<(), ApiError> {
    let given = |key: &str| filled(dto, key).map(date).transpose();
    match dto.get("budgetAmount") {
        None => {}
        Some(Value::Null) => {
            remove(db, owner, given("budgetStartDate")?, given("budgetEndDate")?).await?;
        }
        Some(v) => {
            let (start, end) =
                date_range(filled(dto, "budgetPeriod"), given("budgetStartDate")?, given("budgetEndDate")?, js::now());
            upsert(db, owner, user, amount(v)?, start, end).await?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }

    #[test]
    fn derives_the_period_from_the_dates() {
        for (start, end, expected) in [
            ("2026-01-01", "2026-01-31", Some("monthly")),
            ("2026-02-01", "2026-02-28", Some("monthly")),
            ("2024-02-01", "2024-02-29", Some("monthly")),
            ("2024-02-01", "2024-02-28", None),
            ("2026-12-01", "2026-12-31", Some("monthly")),
            ("2026-01-01", "2026-12-31", Some("annual")),
            ("1970-01-01", "9999-12-31", None),
            ("2026-01-15", "2026-02-14", None),
            ("2026-01-01", "2027-12-31", None),
        ] {
            assert_eq!(derive_period(d(start), d(end)), expected, "{start}..{end}");
        }
    }

    #[test]
    fn computes_the_date_range() {
        let now = js::parse_date("2024-02-10").unwrap();
        assert_eq!(date_range(Some("monthly"), None, None, now), (d("2024-02-01"), d("2024-02-29")));
        assert_eq!(date_range(Some("annual"), None, None, now), (d("2024-01-01"), d("2024-12-31")));
        assert_eq!(date_range(None, None, None, now), (d("1970-01-01"), d("9999-12-31")));
        let explicit = (d("2025-03-01"), d("2025-04-01"));
        assert_eq!(date_range(Some("monthly"), Some(explicit.0), Some(explicit.1), now), explicit);
        // One explicit date alone is ignored.
        assert_eq!(date_range(None, Some(explicit.0), None, now), (d("1970-01-01"), d("9999-12-31")));
    }
}
