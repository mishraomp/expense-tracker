use axum::{
    Router,
    extract::{Path, State},
    routing::{get, post},
};
use chrono::{DateTime, Datelike, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use sqlx::{PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    error::{ApiError, ApiResult, created, ok},
    http::{self, Body, Query, date_field, decimal, filled, text},
    js,
    modules::attachments,
    validate::{Field, field, validate},
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/incomes", post(create).get(find_all))
        .route("/incomes/{id}", get(find_one).put(update).delete(remove))
}

const SOURCES: &[&str] = &["salary", "bonus", "investment", "rental", "freelance", "gift", "other"];
const FREQUENCIES: &[&str] = &["one_time", "weekly", "biweekly", "monthly", "quarterly", "annual"];

#[derive(sqlx::FromRow)]
struct Income {
    id: Uuid,
    user_id: Uuid,
    amount: Decimal,
    date: NaiveDate,
    source: String,
    frequency: String,
    description: Option<String>,
    employer: Option<String>,
    is_recurring: Option<bool>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

const COLUMNS: &str = "id, user_id, amount, date, source::text AS source, frequency::text AS frequency, description,
    employer, is_recurring, created_at, updated_at";

impl Income {
    fn json(&self, attachment_count: Option<i64>) -> Value {
        let mut out = json!({
            "id": self.id,
            "userId": self.user_id,
            "amount": js::dec_num(self.amount),
            "date": self.date.to_string(),
            "source": self.source,
            "frequency": self.frequency,
            "description": self.description,
            "employer": self.employer,
            "isRecurring": self.is_recurring,
            "createdAt": js::iso(self.created_at),
            "updatedAt": js::iso(self.updated_at),
        });
        if let Some(n) = attachment_count {
            out["attachmentCount"] = n.into();
        }
        out
    }
}

fn dto(partial: bool) -> Vec<Field> {
    let need = |f: Field| if partial { f.optional() } else { f };
    let filled = |f: Field| if partial { f.optional() } else { f.not_empty("") };
    vec![
        need(field("amount")).number("").min(0.01, ""),
        filled(field("date").date_string("")),
        filled(field("source").one_of(SOURCES, "")),
        filled(field("frequency").one_of(FREQUENCIES, "")),
        field("description").optional().string(""),
        field("employer").optional().string(""),
        field("isRecurring").optional().boolean(""),
        field("numberOfRecurrences").optional().number("").min(1.0, "").max(365.0, ""),
    ]
}

fn list_dto() -> Vec<Field> {
    vec![
        field("year").optional().as_number().int("").min(1900.0, "").max(3000.0, ""),
        field("month").optional().as_number().int("").min(1.0, "").max(12.0, ""),
        field("startDate").optional().date_string(""),
        field("endDate").optional().date_string(""),
        field("source").optional().one_of(SOURCES, ""),
        field("frequency").optional().one_of(FREQUENCIES, ""),
        field("employer").optional().string(""),
    ]
}

/// The payment after `d`. `horizon` is the year in which the recurrence window ends.
fn next_date(d: DateTime<Utc>, frequency: &str, horizon: i32) -> Option<DateTime<Utc>> {
    match frequency {
        "weekly" => js::add_days(d, 7),
        "biweekly" => js::add_days(d, 14),
        "monthly" => js::add_months(d, 1),
        "quarterly" => js::add_months(d, 3),
        "annual" => js::add_months(d, 12),
        // One-time incomes do not recur: this jumps past the end of the window.
        _ => Some(js::ymd(horizon + 100, d.month().into(), d.day().into())?.and_time(d.time()).and_utc()),
    }
}

/// The dates of the future payments of a recurring income.
pub fn occurrences(start: DateTime<Utc>, frequency: &str, times: Option<f64>) -> Option<Vec<NaiveDate>> {
    let end = js::add_months(start, 12)?;
    let mut dates = Vec::new();
    let mut cursor = start;
    if let Some(times) = times.filter(|n| *n > 0.0) {
        for _ in 0..times.ceil() as u64 {
            cursor = next_date(cursor, frequency, end.year())?;
            dates.push(cursor.date_naive());
        }
    } else {
        cursor = next_date(cursor, frequency, end.year())?;
        while cursor <= end {
            dates.push(cursor.date_naive());
            cursor = next_date(cursor, frequency, end.year())?;
        }
    }
    Some(dates)
}

fn number(m: &Map<String, Value>, key: &str) -> Option<f64> {
    m.get(key).and_then(Value::as_f64)
}

async fn create(State(app): State<App>, user: User, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &dto(false))?;
    let amount = decimal(number(&b, "amount").unwrap_or(f64::NAN))?;
    let start =
        js::parse_date(text(&b, "date").unwrap_or_default()).ok_or_else(|| ApiError::internal("Invalid Date"))?;
    let recurring = b.get("isRecurring").and_then(Value::as_bool).unwrap_or(false);
    let frequency = text(&b, "frequency").unwrap_or_default();
    let dates = if recurring {
        occurrences(start, frequency, number(&b, "numberOfRecurrences"))
            .ok_or_else(|| ApiError::internal("Invalid time value"))?
    } else {
        Vec::new()
    };
    let mut tx = app.db.begin().await?;
    let income: Income = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO incomes (user_id, amount, date, source, frequency, description, employer, is_recurring)
         VALUES ($1, $2, $3, $4::income_source, $5::income_frequency, $6, $7, $8) RETURNING {COLUMNS}"
    )))
    .bind(user.id)
    .bind(amount)
    .bind(start.date_naive())
    .bind(text(&b, "source"))
    .bind(frequency)
    .bind(text(&b, "description"))
    .bind(text(&b, "employer"))
    .bind(recurring)
    .fetch_one(&mut *tx)
    .await?;
    if !dates.is_empty() {
        sqlx::query(
            "INSERT INTO incomes (user_id, amount, date, source, frequency, description, employer, is_recurring)
             SELECT $1, $2, unnest($3::date[]), $4::income_source, $5::income_frequency, $6, $7, TRUE
             ON CONFLICT DO NOTHING",
        )
        .bind(user.id)
        .bind(amount)
        .bind(dates)
        .bind(&income.source)
        .bind(&income.frequency)
        .bind(&income.description)
        .bind(&income.employer)
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    created(income.json(None))
}

async fn find_all(State(app): State<App>, user: User, Query(mut q): Query) -> ApiResult {
    validate(&mut q, &list_dto())?;
    let (year, month) = (number(&q, "year").map(|y| y as i32), number(&q, "month").map(|m| m as i64));
    if month.is_some() && year.is_none() {
        return Err(ApiError::bad_request("month requires year"));
    }
    let mut from = None;
    let mut before = None;
    if let Some(y) = year {
        from = js::ymd(y, month.unwrap_or(1), 1);
        before = js::ymd(y, month.unwrap_or(12) + 1, 1);
    }
    // An explicit start date replaces the start of the year or month.
    if let Some(d) = date_field(&q, "startDate")? {
        from = Some(d);
    }
    let mut sql =
        QueryBuilder::<Postgres>::new(format!("SELECT {COLUMNS} FROM incomes WHERE deleted_at IS NULL AND user_id = "));
    sql.push_bind(user.id);
    for (op, day) in [(">=", from), ("<", before), ("<=", date_field(&q, "endDate")?)] {
        if let Some(d) = day {
            sql.push(format!(" AND date {op} ")).push_bind(d);
        }
    }
    if let Some(s) = filled(&q, "source") {
        sql.push(" AND source = ").push_bind(s).push("::income_source");
    }
    if let Some(f) = filled(&q, "frequency") {
        sql.push(" AND frequency = ").push_bind(f).push("::income_frequency");
    }
    if let Some(e) = filled(&q, "employer") {
        sql.push(" AND employer ILIKE ").push_bind(format!("%{e}%"));
    }
    sql.push(" ORDER BY date DESC");
    let rows: Vec<Income> = sql.build_query_as().fetch_all(&app.db).await?;
    let counts: Vec<(Uuid, i64)> = sqlx::query_as(
        "SELECT linked_income_id, count(*) FROM attachments WHERE linked_income_id = ANY($1) AND status = 'ACTIVE' GROUP BY 1",
    )
    .bind(rows.iter().map(|i| i.id).collect::<Vec<_>>())
    .fetch_all(&app.db)
    .await?;
    let counts: std::collections::HashMap<Uuid, i64> = counts.into_iter().collect();
    ok(rows.iter().map(|i| i.json(Some(counts.get(&i.id).copied().unwrap_or(0)))).collect())
}

async fn owned(db: &PgPool, user: Uuid, id: &str) -> Result<Income, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM incomes WHERE id = $1 AND user_id = $2 AND deleted_at IS NULL"
    )))
    .bind(http::uuid(id)?)
    .bind(user)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| ApiError::not_found(format!("Income with ID {id} not found")))
}

async fn find_one(State(app): State<App>, user: User, Path(id): Path<String>) -> ApiResult {
    let income = owned(&app.db, user.id, &id).await?;
    let list = attachments::list(&app.db, attachments::Record::Income, income.id).await?;
    let mut out = income.json(Some(list.as_array().map_or(0, Vec::len) as i64));
    out["attachments"] = list;
    ok(out)
}

async fn update(State(app): State<App>, user: User, Path(id): Path<String>, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &dto(true))?;
    let old = owned(&app.db, user.id, &id).await?;
    // Prisma skips the UPDATE, and so keeps updatedAt, when no column changes.
    let changed = ["amount", "description", "employer", "isRecurring"].iter().any(|k| b.contains_key(*k))
        || ["date", "source", "frequency"].iter().any(|k| filled(&b, k).is_some());
    if !changed {
        return ok(old.json(None));
    }
    let mut sql = QueryBuilder::<Postgres>::new("UPDATE incomes SET updated_at = now()");
    if b.contains_key("amount") {
        // A null amount violates NOT NULL, which the API reports as a 500.
        sql.push(", amount = ").push_bind(number(&b, "amount").map(decimal).transpose()?);
    }
    if let Some(d) = date_field(&b, "date")? {
        sql.push(", date = ").push_bind(d);
    }
    if let Some(s) = filled(&b, "source") {
        sql.push(", source = ").push_bind(s).push("::income_source");
    }
    if let Some(f) = filled(&b, "frequency") {
        sql.push(", frequency = ").push_bind(f).push("::income_frequency");
    }
    for (key, column) in [("description", ", description = "), ("employer", ", employer = ")] {
        if b.contains_key(key) {
            sql.push(column).push_bind(text(&b, key));
        }
    }
    if let Some(v) = b.get("isRecurring") {
        sql.push(", is_recurring = ").push_bind(v.as_bool());
    }
    sql.push(" WHERE id = ").push_bind(old.id).push(format!(" RETURNING {COLUMNS}"));
    let income: Income = sql.build_query_as().fetch_one(&app.db).await?;
    ok(income.json(None))
}

async fn remove(State(app): State<App>, user: User, Path(id): Path<String>) -> ApiResult {
    let income = owned(&app.db, user.id, &id).await?;
    sqlx::query("UPDATE incomes SET deleted_at = now(), updated_at = now() WHERE id = $1")
        .bind(income.id)
        .execute(&app.db)
        .await?;
    ok(json!({ "message": "Income deleted successfully" }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dates(start: &str, frequency: &str, times: Option<f64>) -> Vec<String> {
        let start = js::parse_date(start).unwrap();
        occurrences(start, frequency, times).unwrap().iter().map(NaiveDate::to_string).collect()
    }

    #[test]
    fn monthly_income_recurs_for_a_year() {
        let d = dates("2026-01-15", "monthly", None);
        assert_eq!(d.len(), 12);
        assert_eq!((d[0].as_str(), d[11].as_str()), ("2026-02-15", "2027-01-15"));
    }

    #[test]
    fn a_given_count_wins_over_the_year_limit() {
        assert_eq!(dates("2026-01-15", "annual", Some(3.0)), ["2027-01-15", "2028-01-15", "2029-01-15"]);
        assert_eq!(dates("2026-01-01", "biweekly", Some(2.0)), ["2026-01-15", "2026-01-29"]);
    }

    #[test]
    fn a_one_time_income_does_not_recur() {
        assert!(dates("2026-01-15", "one_time", None).is_empty());
    }

    #[test]
    fn month_steps_drift_after_an_overflow() {
        assert_eq!(dates("2026-01-31", "monthly", Some(2.0)), ["2026-03-03", "2026-04-03"]);
    }
}
