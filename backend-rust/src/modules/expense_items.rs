use axum::{
    Router,
    extract::{Path, State},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder};
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    error::{ApiError, ApiResult, created, ok},
    http::{self, Body, RawBody, decimal, filled, text, uuid_field},
    js,
    modules::{expenses, taxes},
    validate::{Field, field, validate},
};

const MAX_ITEMS: i64 = 100;

pub fn routes() -> Router<App> {
    Router::new()
        .route("/expenses/{expense}/items", post(create).get(find_all).delete(remove_all))
        .route("/expenses/{expense}/items/bulk", post(bulk_create))
        .route("/expenses/{expense}/items/{item}", get(find_one).put(update).delete(remove))
}

#[derive(sqlx::FromRow)]
pub struct Item {
    pub id: Uuid,
    pub expense_id: Uuid,
    pub name: String,
    pub amount: Decimal,
    pub category_id: Option<Uuid>,
    pub subcategory_id: Option<Uuid>,
    pub notes: Option<String>,
    pub gst_applicable: bool,
    pub pst_applicable: bool,
    pub gst_amount: Decimal,
    pub pst_amount: Decimal,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub category_name: Option<String>,
    pub category_type: Option<String>,
    pub category_color: Option<String>,
    pub category_icon: Option<String>,
    pub subcategory_name: Option<String>,
}

const SELECT: &str = "SELECT i.id, i.expense_id, i.name, i.amount, i.category_id, i.subcategory_id, i.notes,
    i.gst_applicable, i.pst_applicable, i.gst_amount, i.pst_amount, i.created_at, i.updated_at,
    c.name AS category_name, c.type::text AS category_type, c.color_code AS category_color, c.icon AS category_icon,
    s.name AS subcategory_name
    FROM expense_items i LEFT JOIN categories c ON c.id = i.category_id LEFT JOIN subcategories s ON s.id = i.subcategory_id";

impl Item {
    pub fn json(&self) -> Value {
        let (gst, pst) = (js::to_f64(self.gst_amount), js::to_f64(self.pst_amount));
        let mut out = json!({
            "id": self.id,
            "expenseId": self.expense_id,
            "name": self.name,
            "amount": js::dec_num(self.amount),
            "categoryId": self.category_id,
            "subcategoryId": self.subcategory_id,
            "notes": self.notes,
            "gstApplicable": self.gst_applicable,
            "pstApplicable": self.pst_applicable,
            "gstAmount": js::num(gst),
            "pstAmount": js::num(pst),
            "totalTaxAmount": js::num(gst + pst),
            "totalWithTax": js::num(js::to_f64(self.amount) + (gst + pst)),
            "createdAt": js::iso(self.created_at),
            "updatedAt": js::iso(self.updated_at),
        });
        if let Some(name) = &self.category_name {
            out["category"] = json!({
                "id": self.category_id,
                "name": name,
                "type": self.category_type,
                "colorCode": self.category_color,
                "icon": self.category_icon,
            });
        }
        if let Some(name) = &self.subcategory_name {
            out["subcategory"] = json!({ "id": self.subcategory_id, "name": name });
        }
        out
    }
}

pub fn create_dto() -> Vec<Field> {
    dto(false)
}

fn dto(partial: bool) -> Vec<Field> {
    let required = |f: Field| if partial { f.optional() } else { f };
    vec![
        required(field("name"))
            .not_empty("Item name is required")
            .string("Item name must be a string")
            .max_length(200, "Item name cannot exceed 200 characters"),
        required(field("amount"))
            .not_empty("Amount is required")
            .number("Amount must be a number")
            .positive("Amount must be positive")
            .as_number(),
        field("categoryId").optional().uuid4("Category must be a valid UUID"),
        field("subcategoryId").optional().uuid4("Subcategory must be a valid UUID"),
        field("notes")
            .optional()
            .string("Notes must be a string")
            .max_length(500, "Notes cannot exceed 500 characters"),
        field("gstApplicable").optional().boolean("GST applicability must be a boolean").as_boolean(),
        field("pstApplicable").optional().boolean("PST applicability must be a boolean").as_boolean(),
    ]
}

/// The live items of an expense, oldest first.
pub async fn of_expense(db: &mut PgConnection, expense: Uuid) -> Result<Vec<Item>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE i.expense_id = $1 AND i.deleted_at IS NULL ORDER BY i.created_at"
    )))
    .bind(expense)
    .fetch_all(db)
    .await
}

async fn by_id(db: &mut PgConnection, id: Uuid) -> Result<Item, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} WHERE i.id = $1"))).bind(id).fetch_one(db).await
}

/// Checks access to the expense and returns its ID and amount.
async fn owned_expense(db: &PgPool, user: Uuid, id: &str) -> Result<(Uuid, Decimal), ApiError> {
    let row: Option<(Uuid, Uuid, Option<DateTime<Utc>>, Decimal)> =
        sqlx::query_as("SELECT id, user_id, deleted_at, amount FROM expenses WHERE id = $1")
            .bind(http::uuid(id)?)
            .fetch_optional(db)
            .await?;
    match row {
        Some((expense, owner, None, amount)) if owner == user => Ok((expense, amount)),
        Some((_, _, None, _)) => Err(ApiError::forbidden("You do not have access to this expense")),
        _ => Err(ApiError::not_found(format!("Expense with ID {id} not found"))),
    }
}

async fn live_item(db: &PgPool, expense: Uuid, id: &str) -> Result<Item, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "{SELECT} WHERE i.id = $1 AND i.expense_id = $2 AND i.deleted_at IS NULL"
    )))
    .bind(http::uuid(id)?)
    .bind(expense)
    .fetch_optional(db)
    .await?
    .ok_or_else(|| ApiError::not_found(format!("Expense item with ID {id} not found")))
}

async fn check_sum(
    db: &PgPool,
    expense: Uuid,
    limit: Decimal,
    extra: Decimal,
    except: Option<Uuid>,
) -> Result<(), ApiError> {
    let current: Decimal = sqlx::query_scalar(
        "SELECT COALESCE(SUM(amount), 0) FROM expense_items
         WHERE expense_id = $1 AND deleted_at IS NULL AND ($2::uuid IS NULL OR id <> $2)",
    )
    .bind(expense)
    .bind(except)
    .fetch_one(db)
    .await?;
    let sum = current + extra;
    if sum > limit {
        return Err(ApiError::bad_request(format!(
            "Item total (${}) cannot exceed expense amount (${})",
            js::to_fixed2(sum),
            js::to_fixed2(limit)
        )));
    }
    Ok(())
}

/// Checks `(category, subcategory)` pairs. IDs are compared as text, so an
/// uppercase ID is "not found", as in the TypeScript backend.
async fn check_pairs(db: &PgPool, pairs: &[(String, String)]) -> Result<(), ApiError> {
    if pairs.is_empty() {
        return Ok(());
    }
    let ids = pairs.iter().map(|p| http::uuid(&p.1)).collect::<Result<Vec<_>, _>>()?;
    let rows: Vec<(String, String)> =
        sqlx::query_as("SELECT id::text, category_id::text FROM subcategories WHERE id = ANY($1)")
            .bind(ids)
            .fetch_all(db)
            .await?;
    for (category, subcategory) in pairs {
        match rows.iter().find(|r| r.0 == *subcategory) {
            None => return Err(ApiError::bad_request(format!("Subcategory with ID {subcategory} not found"))),
            Some(r) if r.1 != *category => {
                return Err(ApiError::bad_request("Subcategory does not belong to the specified category"));
            }
            Some(_) => {}
        }
    }
    Ok(())
}

fn pair(m: &Map<String, Value>) -> Option<(String, String)> {
    Some((filled(m, "categoryId")?.to_owned(), filled(m, "subcategoryId")?.to_owned()))
}

async fn count(db: &PgPool, expense: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar("SELECT count(*) FROM expense_items WHERE expense_id = $1 AND deleted_at IS NULL")
        .bind(expense)
        .fetch_one(db)
        .await
}

/// `new Decimal(value)` for a field of an unvalidated item.
fn raw_decimal(v: Option<&Value>) -> Result<Decimal, ApiError> {
    match v {
        Some(Value::Number(n)) => decimal(n.as_f64().unwrap_or(f64::NAN)),
        Some(Value::String(s)) => {
            js::decimal_from_text(s).ok_or_else(|| ApiError::internal("[DecimalError] Invalid argument"))
        }
        _ => Err(ApiError::internal("[DecimalError] Invalid argument")),
    }
}

/// The GST and PST flags that an item takes when its request omits them: the expense's own
/// flags if it had no live items yet, otherwise off. Read before the first insert of a request.
async fn inherited_flags(db: &mut PgConnection, expense: Uuid) -> Result<(bool, bool), sqlx::Error> {
    if !of_expense(&mut *db, expense).await?.is_empty() {
        return Ok((false, false));
    }
    sqlx::query_as("SELECT gst_applicable, pst_applicable FROM expenses WHERE id = $1")
        .bind(expense)
        .fetch_one(db)
        .await
}

/// Inserts one item and returns its ID. Flags are read as the request sends them (bulk bodies are unvalidated).
async fn insert(
    db: &mut PgConnection,
    expense: Uuid,
    m: &Map<String, Value>,
    inherit: (bool, bool),
) -> Result<Uuid, ApiError> {
    let name =
        text(m, "name").ok_or_else(|| ApiError::internal("Cannot read properties of undefined (reading 'trim')"))?;
    let gst = m.get("gstApplicable").and_then(Value::as_bool).unwrap_or(inherit.0);
    let pst = m.get("pstApplicable").and_then(Value::as_bool).unwrap_or(inherit.1);
    let id: Uuid = sqlx::query_scalar(
        "INSERT INTO expense_items (expense_id, name, amount, category_id, subcategory_id, notes, gst_applicable, pst_applicable)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) RETURNING id",
    )
    .bind(expense)
    .bind(js::trim(name))
    .bind(raw_decimal(m.get("amount"))?)
    .bind(text(m, "categoryId").map(http::uuid).transpose()?)
    .bind(text(m, "subcategoryId").map(http::uuid).transpose()?)
    .bind(text(m, "notes").map(js::trim))
    .bind(gst)
    .bind(pst)
    .fetch_one(&mut *db)
    .await?;
    Ok(id)
}

/// Recalculates the expense's tax after an item write. With no live items left, the tax is zeroed.
async fn retax(db: &mut PgConnection, expense: Uuid, rates: taxes::Rates) -> Result<(), ApiError> {
    if !expenses::apply_item_taxes(db, expense, rates, None, None).await? {
        expenses::store_tax(db, expense, (false, false), expenses::NO_TAX).await?;
    }
    Ok(())
}

async fn create(State(app): State<App>, user: User, Path(expense): Path<String>, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &create_dto())?;
    let (expense, limit) = owned_expense(&app.db, user.id, &expense).await?;
    check_sum(&app.db, expense, limit, raw_decimal(b.get("amount"))?, None).await?;
    if let Some(p) = pair(&b) {
        check_pairs(&app.db, &[p]).await?;
    }
    if count(&app.db, expense).await? >= MAX_ITEMS {
        return Err(ApiError::bad_request(format!("Cannot add more than {MAX_ITEMS} items per expense")));
    }
    let rates = taxes::rates_for_user(&app.db, user.id).await?;
    let mut tx = app.db.begin().await?;
    let inherit = inherited_flags(&mut tx, expense).await?;
    let id = insert(&mut tx, expense, &b, inherit).await?;
    retax(&mut tx, expense, rates).await?;
    let item = by_id(&mut tx, id).await?;
    tx.commit().await?;
    created(item.json())
}

/// `items.reduce((sum, item) => sum + item.amount, 0)`: a string amount turns
/// the sum into text, because this body is not validated.
fn js_sum(items: &[Map<String, Value>]) -> Result<Decimal, ApiError> {
    let mut number = 0.0;
    let mut joined: Option<String> = None;
    for item in items {
        match (item.get("amount"), &mut joined) {
            (Some(Value::Number(n)), None) => number += n.as_f64().unwrap_or(f64::NAN),
            (Some(Value::Number(n)), Some(s)) => s.push_str(&js::num_str(n.as_f64().unwrap_or(f64::NAN))),
            (Some(Value::String(a)), None) => joined = Some(js::num_str(number) + a),
            (Some(Value::String(a)), Some(s)) => s.push_str(a),
            _ => return Err(ApiError::internal("amount is not a number")),
        }
    }
    match joined {
        Some(s) => raw_decimal(Some(&s.into())),
        None => decimal(number),
    }
}

async fn bulk_create(
    State(app): State<App>,
    user: User,
    Path(expense): Path<String>,
    RawBody(b): RawBody,
) -> ApiResult {
    let (expense, limit) = owned_expense(&app.db, user.id, &expense).await?;
    let Some(Value::Array(list)) = b else {
        return Err(ApiError::internal("items.reduce is not a function"));
    };
    let items: Vec<Map<String, Value>> = list
        .into_iter()
        .map(|v| match v {
            Value::Null => Err(ApiError::internal("Cannot read properties of null (reading 'amount')")),
            v => Ok(http::into_object(Some(v))),
        })
        .collect::<Result<_, _>>()?;
    check_sum(&app.db, expense, limit, js_sum(&items)?, None).await?;
    let existing = count(&app.db, expense).await?;
    if existing + items.len() as i64 > MAX_ITEMS {
        return Err(ApiError::bad_request(format!(
            "Cannot add {} items. Maximum {MAX_ITEMS} items per expense ({existing} existing).",
            items.len()
        )));
    }
    check_pairs(&app.db, &items.iter().filter_map(pair).collect::<Vec<_>>()).await?;
    let rates = taxes::rates_for_user(&app.db, user.id).await?;
    let mut tx = app.db.begin().await?;
    let inherit = inherited_flags(&mut tx, expense).await?;
    let mut ids = Vec::new();
    for item in &items {
        ids.push(insert(&mut tx, expense, item, inherit).await?);
    }
    // An empty list must not clear the tax of an expense without items.
    if !ids.is_empty() {
        retax(&mut tx, expense, rates).await?;
    }
    let mut out = Vec::new();
    for id in ids {
        out.push(by_id(&mut tx, id).await?.json());
    }
    tx.commit().await?;
    created(Value::Array(out))
}

async fn find_all(State(app): State<App>, user: User, Path(expense): Path<String>) -> ApiResult {
    let (expense, _) = owned_expense(&app.db, user.id, &expense).await?;
    let items = of_expense(&mut *app.db.acquire().await?, expense).await?;
    let total: Decimal = items.iter().map(|i| i.amount).sum();
    ok(json!({
        "data": items.iter().map(Item::json).collect::<Vec<_>>(),
        "summary": { "totalAmount": js::dec_num(total), "count": items.len() },
    }))
}

async fn find_one(State(app): State<App>, user: User, Path((expense, item)): Path<(String, String)>) -> ApiResult {
    let (expense, _) = owned_expense(&app.db, user.id, &expense).await?;
    ok(live_item(&app.db, expense, &item).await?.json())
}

async fn update(
    State(app): State<App>,
    user: User,
    Path((expense, item)): Path<(String, String)>,
    Body(mut b): Body,
) -> ApiResult {
    validate(&mut b, &dto(true))?;
    let (expense, limit) = owned_expense(&app.db, user.id, &expense).await?;
    let old = live_item(&app.db, expense, &item).await?;
    if b.contains_key("amount") {
        check_sum(&app.db, expense, limit, raw_decimal(b.get("amount"))?, Some(old.id)).await?;
    }
    // The pair must match both when a null keeps the old value and when it clears it.
    let either = |key: &str, old: Option<Uuid>| text(&b, key).map(str::to_owned).or(old.map(|u| u.to_string()));
    if let (Some(c), Some(s)) = (either("categoryId", old.category_id), either("subcategoryId", old.subcategory_id)) {
        check_pairs(&app.db, &[(c, s)]).await?;
    }
    if b.get("name") == Some(&Value::Null) {
        return Err(ApiError::internal("Cannot read properties of null (reading 'trim')"));
    }
    let mut sql = QueryBuilder::<Postgres>::new("UPDATE expense_items SET updated_at = now()");
    if let Some(name) = text(&b, "name") {
        sql.push(", name = ").push_bind(js::trim(name));
    }
    if b.contains_key("amount") {
        sql.push(", amount = ").push_bind(raw_decimal(b.get("amount"))?);
    }
    if b.contains_key("notes") {
        sql.push(", notes = ").push_bind(text(&b, "notes").map(js::trim).filter(|n| !n.is_empty()));
    }
    for (key, column) in [("categoryId", ", category_id = "), ("subcategoryId", ", subcategory_id = ")] {
        if b.contains_key(key) {
            sql.push(column).push_bind(uuid_field(&b, key)?);
        }
    }
    for (key, column) in [("gstApplicable", ", gst_applicable = "), ("pstApplicable", ", pst_applicable = ")] {
        if let Some(v) = b.get(key) {
            sql.push(column).push_bind(v.as_bool());
        }
    }
    sql.push(" WHERE id = ").push_bind(old.id);
    if b.is_empty() {
        // Prisma skips the UPDATE, and so keeps updatedAt, when no column changes.
        return ok(old.json());
    }
    let rates = taxes::rates_for_user(&app.db, user.id).await?;
    let mut tx = app.db.begin().await?;
    sql.build().execute(&mut *tx).await?;
    retax(&mut tx, expense, rates).await?;
    let item = by_id(&mut tx, old.id).await?;
    tx.commit().await?;
    ok(item.json())
}

async fn remove(State(app): State<App>, user: User, Path((expense, item)): Path<(String, String)>) -> ApiResult {
    let (expense, _) = owned_expense(&app.db, user.id, &expense).await?;
    let item = live_item(&app.db, expense, &item).await?;
    let rates = taxes::rates_for_user(&app.db, user.id).await?;
    let mut tx = app.db.begin().await?;
    sqlx::query("UPDATE expense_items SET deleted_at = now(), updated_at = now() WHERE id = $1")
        .bind(item.id)
        .execute(&mut *tx)
        .await?;
    retax(&mut tx, expense, rates).await?;
    tx.commit().await?;
    http::no_content()
}

async fn remove_all(State(app): State<App>, user: User, Path(expense): Path<String>) -> ApiResult {
    let (expense, _) = owned_expense(&app.db, user.id, &expense).await?;
    let rates = taxes::rates_for_user(&app.db, user.id).await?;
    let mut tx = app.db.begin().await?;
    let removed = sqlx::query(
        "UPDATE expense_items SET deleted_at = now(), updated_at = now() WHERE expense_id = $1 AND deleted_at IS NULL",
    )
    .bind(expense)
    .execute(&mut *tx)
    .await?;
    // With nothing removed, the tax on the expense is its own and stays.
    if removed.rows_affected() > 0 {
        retax(&mut tx, expense, rates).await?;
    }
    tx.commit().await?;
    http::no_content()
}
