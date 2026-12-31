//! Reports. PostgreSQL builds each row as JSON; amounts stay text, as in the TypeScript backend.

use axum::{
    Router,
    extract::{Path, State},
    routing::get,
};
use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use sqlx::{PgPool, types::Json};
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    budgets,
    error::{ApiError, ApiResult, ok},
    http::{self, Query, date, filled, uuid_field},
    js,
    modules::expenses::split_ids,
    validate::{Field, field, validate},
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/reports/spending-over-time", get(spending_over_time))
        .route("/reports/spending-by-category", get(spending_by_category))
        .route("/reports/spending-by-category-tags", get(spending_by_category_tags))
        .route("/reports/spending-by-subcategory", get(spending_by_subcategory))
        .route("/reports/budget-vs-actual", get(budget_vs_actual))
        .route("/reports/budgets/categories", get(category_budgets))
        .route("/reports/budgets/subcategories", get(subcategory_budgets))
        .route("/reports/budgets/total", get(total_budget))
        .route("/reports/budgets/expenses", get(budgeted_expenses))
        .route("/reports/income-vs-expense", get(income_vs_expense))
        .route("/reports/items/top", get(top_items))
        .route("/reports/items/search", get(search_items))
        .route("/reports/subcategory/{id}/items", get(subcategory_items))
}

/// Runs a query whose rows are one JSON column. `$1` is the user, the text parameters follow.
async fn rows(db: &PgPool, sql: &str, user: Uuid, params: &[Option<&str>]) -> Result<Vec<Value>, sqlx::Error> {
    let mut q = sqlx::query_scalar::<_, Json<Value>>(sqlx::AssertSqlSafe(sql)).bind(user);
    for p in params {
        q = q.bind(p.map(str::to_owned));
    }
    Ok(q.fetch_all(db).await?.into_iter().map(|j| j.0).collect())
}

fn number(v: &Value) -> f64 {
    v.as_str().map_or(f64::NAN, js::parse_float)
}

// ---------------------------------------------------------------- excluded tags

/// The `excludeTagIds` parameter as a PostgreSQL array literal. NULL excludes nothing.
fn excluded(q: &Map<String, Value>) -> Result<Option<String>, ApiError> {
    let ids: Vec<String> = match q.get("excludeTagIds") {
        Some(Value::String(s)) => s.split(',').map(|id| js::trim(id).to_owned()).collect(),
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
        _ => Vec::new(),
    };
    let ids = ids
        .iter()
        .filter(|id| !id.is_empty())
        .map(|id| Uuid::parse_str(id).map(|id| id.to_string()))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|_| ApiError::bad_request("Each excluded tag ID must be a valid UUID"))?;
    Ok((!ids.is_empty()).then(|| format!("{{{}}}", ids.join(","))))
}

/// True for an expense that has none of the tags in parameter `$n`.
fn kept(expense_id: &str, n: u8) -> String {
    format!(
        "NOT EXISTS (SELECT 1 FROM expense_tags xt WHERE xt.expense_id = {expense_id}
           AND xt.tag_id = ANY(${n}::text::uuid[]))"
    )
}

fn excluded_field() -> Field {
    field("excludeTagIds").optional().array("").each_uuid4("").split(tag_list)
}

// ---------------------------------------------------------------- spending

fn range_dto(more: Vec<Field>) -> Vec<Field> {
    let mut all = vec![field("startDate").date_string(""), field("endDate").date_string("")];
    all.extend(more);
    all
}

fn scope() -> Vec<Field> {
    vec![field("categoryId").optional().uuid(), field("subcategoryId").optional().uuid()]
}

/// `scope`, for the reports that can also leave tags out.
fn filtered_scope() -> Vec<Field> {
    let mut all = scope();
    all.push(excluded_field());
    all
}

/// The validated range and filters, in the order `$2` start, `$3` end, `$4` category, `$5` subcategory.
fn range_params(q: &Map<String, Value>) -> [Option<&str>; 4] {
    ["startDate", "endDate", "categoryId", "subcategoryId"].map(|k| filled(q, k))
}

/// What an expense counts for in the reports: its amount with GST and PST.
const EXPENSE_TOTAL: &str = "amount + gst_amount + pst_amount";

const EXPENSE_SCOPE: &str = r#"e.user_id = $1 AND e.deleted_at IS NULL
    AND ($4::text IS NULL OR e.category_id = $4::text::uuid) AND ($5::text IS NULL OR e.subcategory_id = $5::text::uuid)
    AND e.date BETWEEN $2::text::date AND $3::text::date"#;

async fn spending_over_time(State(app): State<App>, user: User, Query(mut q): Query) -> ApiResult {
    let mut more = vec![field("interval").one_of(&["day", "week", "month"], "")];
    more.extend(scope());
    more.push(excluded_field());
    validate(&mut q, &range_dto(more))?;
    let interval = q["interval"].clone();
    let bucket = match interval.as_str() {
        Some("day") => "e.date",
        Some("week") => "DATE_TRUNC('week', e.date::timestamp)::date",
        _ => "DATE_TRUNC('month', e.date::timestamp)::date",
    };
    let kept = kept("e.id", 6);
    let sql = format!(
        "SELECT json_build_object('bucket', bucket::text, 'amount', amount) FROM (
           SELECT {bucket} AS bucket, COALESCE(SUM(e.amount + e.gst_amount + e.pst_amount), 0)::text AS amount
           FROM expenses e WHERE {EXPENSE_SCOPE} AND {kept} GROUP BY 1) x ORDER BY bucket"
    );
    let excluded = excluded(&q)?;
    let mut params = range_params(&q).to_vec();
    params.push(excluded.as_deref());
    let data = rows(&app.db, &sql, user.id, &params).await?;
    ok(json!({ "data": data, "meta": { "interval": interval } }))
}

async fn spending_by_category(State(app): State<App>, user: User, Query(mut q): Query) -> ApiResult {
    validate(&mut q, &range_dto(filtered_scope()))?;
    let kept_sql = kept("e.id", 6);
    let sql = format!(
        "SELECT json_build_object('categoryId', c.id, 'categoryName', c.name, 'colorCode', c.color_code,
           'amount', COALESCE(SUM(e.amount + e.gst_amount + e.pst_amount), 0)::text)
         FROM expenses e JOIN categories c ON c.id = e.category_id WHERE {EXPENSE_SCOPE} AND {kept_sql}
         GROUP BY c.id, c.name, c.color_code ORDER BY COALESCE(SUM(e.amount + e.gst_amount + e.pst_amount), 0) DESC"
    );
    let excluded = excluded(&q)?;
    let mut params = range_params(&q).to_vec();
    params.push(excluded.as_deref());
    ok(rows(&app.db, &sql, user.id, &params).await?.into())
}

async fn spending_by_subcategory(State(app): State<App>, user: User, Query(mut q): Query) -> ApiResult {
    validate(&mut q, &range_dto(filtered_scope()))?;
    // Each live item counts under its own subcategory. The rest of its expense counts under the
    // expense's subcategory, so the total matches the spending. The filters apply after this split.
    let kept = kept("e.id", 6);
    let sql = format!(
        "WITH ex AS (
           SELECT e.id, e.subcategory_id, e.amount + e.gst_amount + e.pst_amount AS total FROM expenses e
           WHERE e.user_id = $1 AND e.deleted_at IS NULL AND e.date BETWEEN $2::text::date AND $3::text::date AND {kept}),
         it AS (
           SELECT ei.expense_id, ei.subcategory_id, ei.amount + ei.gst_amount + ei.pst_amount AS total
           FROM expense_items ei JOIN ex ON ex.id = ei.expense_id
           WHERE ei.deleted_at IS NULL AND ei.subcategory_id IS NOT NULL),
         combined AS (
           SELECT it.subcategory_id, it.total AS amount FROM it
           UNION ALL
           SELECT ex.subcategory_id, ex.total - COALESCE(SUM(it.total), 0) FROM ex LEFT JOIN it ON it.expense_id = ex.id
           WHERE ex.subcategory_id IS NOT NULL GROUP BY ex.id, ex.subcategory_id, ex.total
           HAVING ex.total - COALESCE(SUM(it.total), 0) <> 0)
         SELECT json_build_object('subcategoryId', s.id, 'subcategoryName', s.name, 'categoryId', c.id,
           'categoryName', c.name, 'colorCode', c.color_code, 'amount', COALESCE(SUM(cs.amount), 0)::text)
         FROM combined cs JOIN subcategories s ON s.id = cs.subcategory_id JOIN categories c ON c.id = s.category_id
         WHERE ($4::text IS NULL OR s.category_id = $4::text::uuid) AND ($5::text IS NULL OR s.id = $5::text::uuid)
         GROUP BY s.id, s.name, c.id, c.name, c.color_code ORDER BY COALESCE(SUM(cs.amount), 0) DESC"
    );
    let excluded = excluded(&q)?;
    let mut params = range_params(&q).to_vec();
    params.push(excluded.as_deref());
    ok(rows(&app.db, &sql, user.id, &params).await?.into())
}

/// An empty list parameter counts as absent.
fn tag_list(v: Value) -> Value {
    if v == "" { Value::Null } else { split_ids(v) }
}

async fn spending_by_category_tags(State(app): State<App>, user: User, Query(mut q): Query) -> ApiResult {
    validate(
        &mut q,
        &range_dto(vec![
            field("categoryId").optional().uuid(),
            field("tagIds").optional().array("").each_uuid4("").split(tag_list),
            excluded_field(),
        ]),
    )?;
    let tags = q
        .get("tagIds")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(http::uuid)
        .collect::<Result<Vec<_>, _>>()?;
    let category = uuid_field(&q, "categoryId")?;
    if category.is_none() && tags.is_empty() {
        return Err(ApiError::bad_request("Either categoryId or tagIds must be provided"));
    }
    let found: Vec<Json<Value>> = sqlx::query_scalar(
        r#"SELECT json_build_object('id', e.id, 'userId', e.user_id, 'categoryId', e.category_id,
             'subcategoryId', e.subcategory_id, 'amount', (e.amount + e.gst_amount + e.pst_amount)::text, 'date', e.date::text,
             'description', e.description, 'source', e.source, 'status', e.status, 'merchantName', e.merchant_name,
             'createdAt', to_char(e.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
             'updatedAt', to_char(e.updated_at AT TIME ZONE 'UTC', 'YYYY-MM-DD"T"HH24:MI:SS.MS"Z"'),
             'category', json_build_object('id', c.id, 'name', c.name, 'type', c.type, 'colorCode', c.color_code, 'icon', c.icon),
             'subcategory', CASE WHEN sc.id IS NOT NULL THEN json_build_object('id', sc.id, 'name', sc.name) END,
             'tags', COALESCE((
               SELECT jsonb_agg(DISTINCT jsonb_build_object('id', t.id, 'name', t.name, 'colorCode', t.color_code))
               FROM (SELECT et.tag_id FROM expense_tags et WHERE et.expense_id = e.id
                     UNION
                     SELECT eit.tag_id FROM expense_items ei JOIN expense_item_tags eit ON eit.expense_item_id = ei.id
                     WHERE ei.expense_id = e.id AND ei.deleted_at IS NULL) ids
               JOIN tags t ON t.id = ids.tag_id AND t.user_id = $1), '[]'))
           FROM expenses e JOIN categories c ON c.id = e.category_id LEFT JOIN subcategories sc ON sc.id = e.subcategory_id
           WHERE e.user_id = $1 AND e.deleted_at IS NULL AND e.date BETWEEN $2::text::date AND $3::text::date
             AND (e.category_id = $4
               OR EXISTS (SELECT 1 FROM expense_items ei WHERE ei.expense_id = e.id AND ei.deleted_at IS NULL
                    AND COALESCE(ei.category_id, e.category_id) = $4)
               OR EXISTS (SELECT 1 FROM expense_tags et JOIN tags t ON t.id = et.tag_id AND t.user_id = $1
                    WHERE et.expense_id = e.id AND et.tag_id = ANY($5))
               OR EXISTS (SELECT 1 FROM expense_items ei JOIN expense_item_tags eit ON eit.expense_item_id = ei.id
                    JOIN tags t ON t.id = eit.tag_id AND t.user_id = $1
                    WHERE ei.expense_id = e.id AND ei.deleted_at IS NULL AND eit.tag_id = ANY($5)))
             AND NOT EXISTS (SELECT 1 FROM expense_tags xt WHERE xt.expense_id = e.id AND xt.tag_id = ANY($6::text::uuid[]))
           ORDER BY e.date DESC, e.created_at DESC"#,
    )
    .bind(user.id)
    .bind(filled(&q, "startDate"))
    .bind(filled(&q, "endDate"))
    .bind(category)
    .bind(tags)
    .bind(excluded(&q)?)
    .fetch_all(&app.db)
    .await?;
    let mut total = 0.0;
    let data: Vec<Value> = found
        .into_iter()
        .map(|Json(mut row)| {
            let amount = number(&row["amount"]);
            total += amount;
            row["amount"] = js::num(amount);
            if row["subcategory"].is_null()
                && let Some(o) = row.as_object_mut()
            {
                o.shift_remove("subcategory");
            }
            row
        })
        .collect();
    let count = data.len();
    ok(json!({ "data": data, "summary": { "totalAmount": js::num(total), "count": count } }))
}

// ---------------------------------------------------------------- items

async fn top_items(State(app): State<App>, user: User, q: Query) -> ApiResult {
    // LIMIT NULL, for a limit that is not a number, returns all rows.
    let limit = q.text("limit").map_or(Some(10), |l| js::parse_int(&l)).map(|l| l.to_string());
    let (start, end, category) = (q.text("startDate"), q.text("endDate"), q.text("categoryId"));
    let sql = "SELECT json_build_object('name', name, 'totalAmount', total::text, 'itemCount', items,
          'expenseCount', expenses, 'categoryId', category_id, 'categoryName', category_name, 'colorCode', color_code)
        FROM (
          SELECT LOWER(TRIM(ei.name)) AS name, COALESCE(SUM(ei.amount + ei.gst_amount + ei.pst_amount), 0) AS total, COUNT(ei.id) AS items,
            COUNT(DISTINCT ei.expense_id) AS expenses,
            MODE() WITHIN GROUP (ORDER BY COALESCE(ei.category_id, e.category_id)) AS category_id,
            c.name AS category_name, c.color_code
          FROM expense_items ei JOIN expenses e ON e.id = ei.expense_id
          LEFT JOIN categories c ON c.id = COALESCE(ei.category_id, e.category_id)
          WHERE e.user_id = $1 AND e.deleted_at IS NULL AND ei.deleted_at IS NULL
            AND ($2::text IS NULL OR e.date >= $2::text::date) AND ($3::text IS NULL OR e.date <= $3::text::date)
            AND ($4::text IS NULL OR COALESCE(ei.category_id, e.category_id) = $4::text::uuid)
          GROUP BY LOWER(TRIM(ei.name)), c.id, c.name, c.color_code
          ORDER BY COALESCE(SUM(ei.amount + ei.gst_amount + ei.pst_amount), 0) DESC LIMIT $5::text::bigint) x";
    let params = [start.as_deref(), end.as_deref(), category.as_deref(), limit.as_deref()];
    ok(rows(&app.db, sql, user.id, &params).await?.into())
}

async fn subcategory_items(State(app): State<App>, user: User, Path(id): Path<String>, q: Query) -> ApiResult {
    let (start, end) = (q.text("startDate"), q.text("endDate"));
    // BETWEEN with a missing date is NULL, so nothing matches. An empty date is an error.
    let given = |v: Option<String>, name: &str| if q.0.contains_key(name) { Some(v.unwrap_or_default()) } else { None };
    let (start, end) = (given(start, "startDate"), given(end, "endDate"));
    let sql = "SELECT json_build_object('id', ei.id, 'name', ei.name, 'amount', (ei.amount + ei.gst_amount + ei.pst_amount)::text,
          'expenseId', ei.expense_id, 'expenseDate', e.date::text, 'expenseDescription', e.description, 'source', 'item')
        FROM expense_items ei JOIN expenses e ON e.id = ei.expense_id
        WHERE e.user_id = $1 AND e.deleted_at IS NULL AND ei.deleted_at IS NULL AND ei.subcategory_id = $2::text::uuid
          AND e.date BETWEEN $3::text::date AND $4::text::date";
    let sql = format!("{sql} AND {} ORDER BY e.date DESC, ei.created_at DESC", kept("e.id", 5));
    let excluded = excluded(&q.0)?;
    let params = [Some(id.as_str()), start.as_deref(), end.as_deref(), excluded.as_deref()];
    let items = rows(&app.db, &sql, user.id, &params).await?;
    let total: f64 = items.iter().map(|i| number(&i["amount"])).fold(0.0, |a, b| a + b);
    ok(json!({ "items": items, "total": js::num_to_fixed2(total) }))
}

async fn search_items(State(app): State<App>, user: User, q: Query) -> ApiResult {
    // A page or size that is not a number becomes NULL in SQL, which means "no limit".
    let int = |name: &str, default: i64| q.text(name).map_or(Some(default), |s| js::parse_int(&s));
    let (page, size) = (int("page", 1), int("pageSize", 20));
    let text = q.text("q").unwrap_or_default().to_lowercase();
    let pattern = format!("%{}%", js::trim(&text));
    let (start, end, category) = (q.text("startDate"), q.text("endDate"), q.text("categoryId"));
    let filter = "e.user_id = $1 AND e.deleted_at IS NULL AND ei.deleted_at IS NULL AND LOWER(ei.name) LIKE $2::text
        AND ($3::text IS NULL OR e.date >= $3::text::date) AND ($4::text IS NULL OR e.date <= $4::text::date)
        AND ($5::text IS NULL OR COALESCE(ei.category_id, e.category_id) = $5::text::uuid)";
    let mut params = vec![Some(pattern.as_str()), start.as_deref(), end.as_deref(), category.as_deref()];
    let count = format!(
        "SELECT to_json(COUNT(*)) FROM expense_items ei JOIN expenses e ON e.id = ei.expense_id WHERE {filter}"
    );
    let total = rows(&app.db, &count, user.id, &params).await?.pop();
    let sql = format!(
        "SELECT json_build_object('id', ei.id, 'name', ei.name, 'amount', (ei.amount + ei.gst_amount + ei.pst_amount)::text, 'expenseId', ei.expense_id,
           'expenseDate', e.date::text, 'expenseDescription', e.description,
           'categoryId', COALESCE(ei.category_id, e.category_id), 'categoryName', c.name,
           'subcategoryId', COALESCE(ei.subcategory_id, e.subcategory_id), 'subcategoryName', s.name, 'notes', ei.notes)
         FROM expense_items ei JOIN expenses e ON e.id = ei.expense_id
         LEFT JOIN categories c ON c.id = COALESCE(ei.category_id, e.category_id)
         LEFT JOIN subcategories s ON s.id = COALESCE(ei.subcategory_id, e.subcategory_id)
         WHERE {filter} ORDER BY e.date DESC, ei.created_at DESC LIMIT $6::text::bigint OFFSET $7::text::bigint"
    );
    let limit = size.map(|s| s.to_string());
    let offset = page.zip(size).map(|(p, s)| p.saturating_sub(1).saturating_mul(s).to_string());
    params.extend([limit.as_deref(), offset.as_deref()]);
    let data = rows(&app.db, &sql, user.id, &params).await?;
    ok(json!({ "data": data, "total": total }))
}

// ---------------------------------------------------------------- budgets

type Budget = (Decimal, chrono::NaiveDate, chrono::NaiveDate);

/// A budget that runs for exactly one calendar year counts for a twelfth per month.
fn monthly_equivalent((amount, start, end): &Budget) -> f64 {
    let amount = js::to_f64(*amount);
    if budgets::derive_period(*start, *end) == Some("annual") { amount / 12.0 } else { amount }
}

/// The monthly amount for the month that starts on `first`. Subcategory budgets win when any covers the month.
fn month_budget(first: chrono::NaiveDate, subcategory: &[Budget], category: &[Budget]) -> f64 {
    let next = first.checked_add_months(chrono::Months::new(1)).unwrap_or(first);
    // Covers the month: starts by its last day and ends on or after its first day.
    let covers = |b: &&Budget| b.1 < next && b.2 >= first;
    let subs: Vec<&Budget> = subcategory.iter().filter(covers).collect();
    let chosen: Vec<&Budget> = if subs.is_empty() { category.iter().filter(covers).collect() } else { subs };
    chosen.into_iter().map(monthly_equivalent).fold(0.0, |a, b| a + b)
}

async fn budget_vs_actual(State(app): State<App>, user: User, Query(mut q): Query) -> ApiResult {
    validate(&mut q, &range_dto(scope()))?;
    let (start, end) =
        (date(filled(&q, "startDate").unwrap_or_default())?, date(filled(&q, "endDate").unwrap_or_default())?);
    let (category, subcategory) = (uuid_field(&q, "categoryId")?, uuid_field(&q, "subcategoryId")?);
    // Both lists are fetched once; each month then picks its own budgets below.
    let subcategory_budgets: Vec<Budget> = sqlx::query_as(
        "SELECT b.amount, b.start_date, b.end_date FROM budgets b
         JOIN subcategories s ON s.id = b.subcategory_id JOIN categories c ON c.id = s.category_id
         WHERE b.start_date <= $2 AND b.end_date >= $1
           AND CASE WHEN $3::uuid IS NOT NULL THEN b.subcategory_id = $3
                    WHEN $4::uuid IS NOT NULL THEN c.id = $4
                    ELSE c.user_id = $5 OR c.user_id IS NULL END",
    )
    .bind(start)
    .bind(end)
    .bind(subcategory)
    .bind(category)
    .bind(user.id)
    .fetch_all(&app.db)
    .await?;
    let category_budgets: Vec<Budget> = sqlx::query_as(
        "SELECT b.amount, b.start_date, b.end_date FROM budgets b JOIN categories c ON c.id = b.category_id
         WHERE b.start_date <= $2 AND b.end_date >= $1
           AND CASE WHEN $3::uuid IS NOT NULL THEN c.id = $3 ELSE c.user_id = $4 OR c.user_id IS NULL END",
    )
    .bind(start)
    .bind(end)
    .bind(category)
    .bind(user.id)
    .fetch_all(&app.db)
    .await?;
    let sql = "WITH RECURSIVE months AS (
          SELECT DATE_TRUNC('month', $2::text::date)::date AS m_start
          UNION ALL
          SELECT (m_start + INTERVAL '1 month')::date FROM months WHERE m_start < DATE_TRUNC('month', $3::text::date)::date)
        SELECT json_build_object('bucket', m.m_start::text, 'actualAmount', (
          SELECT COALESCE(SUM(e.amount + e.gst_amount + e.pst_amount), 0)::text FROM expenses e
          WHERE e.user_id = $1 AND e.deleted_at IS NULL
            AND ($4::text IS NULL OR e.category_id = $4::text::uuid)
            AND ($5::text IS NULL OR e.subcategory_id = $5::text::uuid)
            AND DATE_TRUNC('month', e.date::timestamp)::date = m.m_start))
        FROM months m ORDER BY m.m_start";
    let mut points = rows(&app.db, sql, user.id, &range_params(&q)).await?;
    for point in &mut points {
        let first = point["bucket"].as_str().and_then(|b| chrono::NaiveDate::parse_from_str(b, "%Y-%m-%d").ok());
        let budget = first.map_or(0.0, |first| month_budget(first, &subcategory_budgets, &category_budgets));
        point["budgetAmount"] = Value::String(js::num_str(budget));
    }
    ok(points.into())
}

/// The columns that both budget report views share, in response order.
const REPORT_COLUMNS: &str = r#"'user_id', v.user_id, 'budget_amount', v.budget_amount::text, 'budget_period', v.budget_period,
    'period_start', to_char(v.period_start, 'YYYY-MM-DD"T00:00:00.000Z"'),
    'period_end', to_char(v.period_end, 'YYYY-MM-DD"T00:00:00.000Z"'),
    'total_spent', v.total_spent::text, 'percent_used', v.percent_used::text,
    'remaining_budget', v.remaining_budget::text, 'is_over_budget', v.is_over_budget,
    'over_budget_amount', v.over_budget_amount::text"#;
/// `view` as `v`, with the spending of the excluded tags (parameter `$n`) taken out of its figures.
/// The rows counted match the view's own `period_spending`.
fn without_tags(view: &str, owner: &str, n: u8) -> String {
    format!(
        "{view} v0
         CROSS JOIN LATERAL (
           SELECT v0.total_spent - COALESCE(SUM(e.amount + e.gst_amount + e.pst_amount), 0) AS spent FROM expenses e
           WHERE e.{owner} = v0.{owner} AND e.user_id = $1 AND e.deleted_at IS NULL AND e.status = 'confirmed'
             AND e.date >= v0.period_start AND (v0.period_end IS NULL OR e.date <= v0.period_end)
             AND NOT {}) x
         CROSS JOIN LATERAL jsonb_populate_record(v0, jsonb_build_object(
           'total_spent', x.spent,
           'percent_used', CASE WHEN v0.budget_amount > 0 THEN ROUND(x.spent / v0.budget_amount * 100, 2) END,
           'remaining_budget', v0.budget_amount - x.spent,
           'is_over_budget', COALESCE(x.spent > v0.budget_amount, FALSE),
           'over_budget_amount', CASE WHEN x.spent > v0.budget_amount THEN x.spent - v0.budget_amount ELSE 0 END)) v",
        kept("e.id", n)
    )
}
const REPORT_FILTER: &str = "(v.user_id = $1 OR v.user_id IS NULL)
    AND ($2::text IS NULL OR v.period_end IS NULL OR v.period_end >= $2::text::date)
    AND ($3::text IS NULL OR v.period_start IS NULL OR v.period_start <= $3::text::date)
    AND ($4::text IS NULL OR v.category_id = $4::text::uuid)";

async fn category_budgets(State(app): State<App>, user: User, q: Query) -> ApiResult {
    let (start, end, category) = (q.text("startDate"), q.text("endDate"), q.text("categoryId"));
    let source = without_tags("vw_category_budget_report", "category_id", 5);
    let sql = format!(
        "SELECT json_build_object('category_id', v.category_id, 'category_name', v.category_name,
           'category_type', v.category_type, 'color_code', v.color_code, 'icon', v.icon, {REPORT_COLUMNS})
         FROM {source} WHERE {REPORT_FILTER} ORDER BY v.category_name, v.period_start NULLS LAST"
    );
    let excluded = excluded(&q.0)?;
    let params = [start.as_deref(), end.as_deref(), category.as_deref(), excluded.as_deref()];
    ok(rows(&app.db, &sql, user.id, &params).await?.into())
}

async fn subcategory_budgets(State(app): State<App>, user: User, q: Query) -> ApiResult {
    let (start, end) = (q.text("startDate"), q.text("endDate"));
    let (category, subcategory) = (q.text("categoryId"), q.text("subcategoryId"));
    let source = without_tags("vw_subcategory_budget_report", "subcategory_id", 6);
    let sql = format!(
        "SELECT json_build_object('subcategory_id', v.subcategory_id, 'subcategory_name', v.subcategory_name,
           'category_id', v.category_id, 'category_name', v.category_name, 'category_type', v.category_type,
           'category_color', v.category_color, 'category_icon', v.category_icon, {REPORT_COLUMNS})
         FROM {source}
         WHERE {REPORT_FILTER} AND ($5::text IS NULL OR v.subcategory_id = $5::text::uuid)
         ORDER BY v.category_name, v.subcategory_name, v.period_start NULLS LAST"
    );
    let excluded = excluded(&q.0)?;
    let params = [start.as_deref(), end.as_deref(), category.as_deref(), subcategory.as_deref(), excluded.as_deref()];
    ok(rows(&app.db, &sql, user.id, &params).await?.into())
}

/// Runs a query for one amount over a range. A missing date is NULL and matches nothing; an empty one is an error.
async fn range_total(app: &App, user: User, q: &Query, sql: &str, more: &[Option<&str>]) -> Result<Value, ApiError> {
    let given = |name: &str| q.0.contains_key(name).then(|| q.text(name).unwrap_or_default());
    let (start, end) = (given("startDate"), given("endDate"));
    // Checks both dates: PostgreSQL may skip a bad one when the other is NULL.
    sqlx::query("SELECT $1::text::date, $2::text::date").bind(&start).bind(&end).execute(&app.db).await?;
    let mut params = vec![start.as_deref(), end.as_deref()];
    params.extend_from_slice(more);
    let total = rows(&app.db, sql, user.id, &params).await?;
    Ok(js::num(total.first().map_or(0.0, number)))
}

async fn total_budget(State(app): State<App>, user: User, q: Query) -> ApiResult {
    let sql = "SELECT to_json(COALESCE(SUM(b.amount), 0)::text) FROM budgets b
        LEFT JOIN categories c ON b.category_id = c.id
        LEFT JOIN subcategories s ON b.subcategory_id = s.id LEFT JOIN categories sc ON s.category_id = sc.id
        WHERE b.start_date <= $3::text::date AND b.end_date >= $2::text::date
          AND ((b.category_id IS NOT NULL AND (c.user_id = $1 OR c.user_id IS NULL))
            OR (b.subcategory_id IS NOT NULL AND (sc.user_id = $1 OR sc.user_id IS NULL)))";
    ok(json!({ "totalBudget": range_total(&app, user, &q, sql, &[]).await? }))
}

async fn budgeted_expenses(State(app): State<App>, user: User, q: Query) -> ApiResult {
    let sql = "SELECT to_json(COALESCE(SUM(e.amount + e.gst_amount + e.pst_amount), 0)::text) FROM expenses e
        WHERE e.user_id = $1 AND e.deleted_at IS NULL AND e.date >= $2::text::date AND e.date <= $3::text::date
          AND EXISTS (SELECT 1 FROM budgets b WHERE (b.category_id = e.category_id OR b.subcategory_id = e.subcategory_id)
            AND b.start_date <= $3::text::date AND b.end_date >= $2::text::date)";
    let sql = format!("{sql} AND {}", kept("e.id", 4));
    let excluded = excluded(&q.0)?;
    ok(json!({ "budgetedExpenses": range_total(&app, user, &q, &sql, &[excluded.as_deref()]).await? }))
}

// ---------------------------------------------------------------- income

fn savings_rate(income: f64, savings: f64) -> f64 {
    if income > 0.0 { savings / income * 100.0 } else { 0.0 }
}

async fn income_vs_expense(State(app): State<App>, user: User, Query(mut q): Query) -> ApiResult {
    let optional_date = |name| field(name).optional().date_string("");
    validate(&mut q, &[optional_date("startDate"), optional_date("endDate"), excluded_field()])?;
    let params = [filled(&q, "startDate"), filled(&q, "endDate")];
    if params[0].is_none() && params[1].is_some() {
        // The TypeScript query is not valid SQL in this case and fails.
        return Err(ApiError::internal("endDate without startDate is not supported"));
    }
    let range = "($2::text IS NULL OR date >= $2::text::date) AND ($3::text IS NULL OR date <= $3::text::date)";
    // Tags belong to expenses only, so the income queries take no exclusion.
    let excluded = excluded(&q)?;
    let expense_params = [params[0], params[1], excluded.as_deref()];
    let kept_expense = kept("expenses.id", 4);
    // Incomes have no tax. An expense counts with its GST and PST.
    let sum = |table: &str, amount: &str| {
        format!(
            "SELECT to_json(COALESCE(SUM({amount}), 0)::text) FROM {table} WHERE user_id = $1 AND deleted_at IS NULL AND {range}"
        )
    };
    let income = rows(&app.db, &sum("incomes", "amount"), user.id, &params).await?.first().map_or(0.0, number);
    let sql = format!("{} AND {kept_expense}", sum("expenses", EXPENSE_TOTAL));
    let expenses = rows(&app.db, &sql, user.id, &expense_params).await?.first().map_or(0.0, number);
    // The months follow the range, but each month counts in full.
    let by_month = |table: &str, amount: &str, more: &str| {
        format!(
            "(SELECT DATE_TRUNC('month', date)::date AS month, SUM({amount}) AS amount FROM {table}
                  WHERE user_id = $1 AND deleted_at IS NULL{more} GROUP BY 1)"
        )
    };
    let sql = format!(
        "SELECT json_build_array(TO_CHAR(m.month, 'YYYY-MM'), COALESCE(i.amount, 0)::text, COALESCE(e.amount, 0)::text)
         FROM (SELECT DISTINCT DATE_TRUNC('month', date)::date AS month FROM (
                 SELECT date FROM incomes WHERE user_id = $1 AND deleted_at IS NULL
                 UNION SELECT date FROM expenses WHERE user_id = $1 AND deleted_at IS NULL AND {kept_expense}) dates
               WHERE {range}) m
         LEFT JOIN {} i ON m.month = i.month LEFT JOIN {} e ON m.month = e.month ORDER BY m.month DESC",
        by_month("incomes", "amount", ""),
        by_month("expenses", EXPENSE_TOTAL, &format!(" AND {kept_expense}"))
    );
    let months: Vec<Value> = rows(&app.db, &sql, user.id, &expense_params)
        .await?
        .iter()
        .map(|row| {
            let (income, expenses) = (number(&row[1]), number(&row[2]));
            let savings = income - expenses;
            json!({
                "month": row[0],
                "income": js::num(income),
                "expenses": js::num(expenses),
                "netSavings": js::num(savings),
                "savingsRate": js::num(savings_rate(income, savings)),
            })
        })
        .collect();
    let kept_alias = kept("e.id", 4);
    let sql = format!(
        "SELECT json_build_object('month', TO_CHAR(DATE_TRUNC('month', e.date), 'YYYY-MM'), 'subcategoryId', s.id,
          'subcategoryName', s.name, 'categoryId', c.id, 'categoryName', c.name, 'colorCode', c.color_code,
          'amount', COALESCE(SUM(e.amount + e.gst_amount + e.pst_amount), 0)::text)
        FROM expenses e JOIN subcategories s ON s.id = e.subcategory_id JOIN categories c ON c.id = s.category_id
        WHERE e.user_id = $1 AND e.deleted_at IS NULL
          AND ($2::text IS NULL OR e.date >= $2::text::date) AND ($3::text IS NULL OR e.date <= $3::text::date)
          AND {kept_alias}
        GROUP BY DATE_TRUNC('month', e.date), s.id, s.name, c.id, c.name, c.color_code
        ORDER BY DATE_TRUNC('month', e.date) DESC, COALESCE(SUM(e.amount + e.gst_amount + e.pst_amount), 0) DESC"
    );
    let mut by_subcategory = rows(&app.db, &sql, user.id, &expense_params).await?;
    for row in &mut by_subcategory {
        row["amount"] = js::num(number(&row["amount"]));
    }
    let savings = income - expenses;
    ok(json!({
        "totalIncome": js::num(income),
        "totalExpenses": js::num(expenses),
        "netSavings": js::num(savings),
        "savingsRate": js::num(savings_rate(income, savings)),
        "incomeByMonth": months,
        "expensesBySubcategoryByMonth": by_subcategory,
    }))
}
