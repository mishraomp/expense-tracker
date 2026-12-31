use axum::{
    Router,
    extract::{Path, State},
    routing::{get, post},
};
use chrono::{DateTime, Months, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use sqlx::{PgConnection, PgPool, Postgres, QueryBuilder, types::Json};
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    budgets,
    error::{ApiError, ApiResult, created, ok},
    http::{self, Body, Query, decimal, filled, text, uuid_field},
    js,
    modules::{
        expense_items::{self, Item},
        expenses_bulk, subcategories, taxes,
    },
    validate::{Field, field, validate},
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/expenses", post(create).get(find_all))
        .route("/expenses/bulk", post(expenses_bulk::create))
        .route("/expenses/totals", get(totals))
        .route("/expenses/{id}", get(find_one).put(update).delete(remove))
}

pub const SOURCES: &[&str] = &["manual", "imported", "api"];
const FREQUENCIES: &[&str] = &["weekly", "biweekly", "monthly", "quarterly", "yearly"];

/// An expense with its category and subcategory.
#[derive(Clone, sqlx::FromRow)]
pub struct Expense {
    pub id: Uuid,
    pub user_id: Uuid,
    pub category_id: Uuid,
    pub subcategory_id: Option<Uuid>,
    pub amount: Decimal,
    pub date: NaiveDate,
    pub description: Option<String>,
    pub source: String,
    pub status: String,
    pub merchant_name: Option<String>,
    pub gst_applicable: bool,
    pub pst_applicable: bool,
    pub gst_amount: Decimal,
    pub pst_amount: Decimal,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    category_name: String,
    category_type: String,
    category_color: Option<String>,
    category_icon: Option<String>,
    subcategory_name: Option<String>,
}

const SELECT: &str = "SELECT e.id, e.user_id, e.category_id, e.subcategory_id, e.amount, e.date, e.description,
    e.source::text AS source, e.status::text AS status, e.merchant_name, e.gst_applicable, e.pst_applicable,
    e.gst_amount, e.pst_amount, e.created_at, e.updated_at,
    c.name AS category_name, c.type::text AS category_type, c.color_code AS category_color, c.icon AS category_icon,
    s.name AS subcategory_name
    FROM expenses e JOIN categories c ON c.id = e.category_id LEFT JOIN subcategories s ON s.id = e.subcategory_id";

#[derive(sqlx::FromRow)]
pub struct TagSummary {
    id: Uuid,
    name: String,
    color_code: Option<String>,
}

pub struct Detail {
    pub expense: Expense,
    pub items: Vec<Item>,
    pub tags: Vec<TagSummary>,
}

impl Expense {
    /// `ExpenseResponseDto.fromEntity` without items and tags.
    pub fn json(&self) -> Value {
        let (gst, pst) = (js::to_f64(self.gst_amount), js::to_f64(self.pst_amount));
        let mut out = json!({
            "id": self.id,
            "userId": self.user_id,
            "categoryId": self.category_id,
            "subcategoryId": self.subcategory_id,
            "amount": js::dec_num(self.amount),
            "date": self.date.to_string(),
            "description": self.description,
            "source": self.source,
            "status": self.status,
            "merchantName": self.merchant_name,
            "gstApplicable": self.gst_applicable,
            "pstApplicable": self.pst_applicable,
            "gstAmount": js::num(gst),
            "pstAmount": js::num(pst),
            "totalTaxAmount": js::num(gst + pst),
            "totalWithTax": js::num(js::to_f64(self.amount) + (gst + pst)),
            "createdAt": js::iso(self.created_at),
            "updatedAt": js::iso(self.updated_at),
            "category": {
                "id": self.category_id,
                "name": self.category_name,
                "type": self.category_type,
                "colorCode": self.category_color,
                "icon": self.category_icon,
            },
        });
        if let Some(name) = &self.subcategory_name {
            out["subcategory"] = json!({ "id": self.subcategory_id, "name": name });
        }
        out
    }
}

fn tags_json(tags: &[TagSummary]) -> Value {
    tags.iter().map(|t| json!({ "id": t.id, "name": t.name, "colorCode": t.color_code })).collect()
}

impl Detail {
    pub fn json(&self) -> Value {
        let mut out = self.expense.json();
        out["items"] = self.items.iter().map(Item::json).collect();
        out["itemCount"] = self.items.len().into();
        out["tags"] = tags_json(&self.tags);
        out
    }
}

async fn expense_by_id(db: &mut PgConnection, id: Uuid) -> Result<Expense, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("{SELECT} WHERE e.id = $1"))).bind(id).fetch_one(db).await
}

/// Tags in the order in which they were stored, like the unordered Prisma query.
async fn tags_of(db: &mut PgConnection, expense: Uuid) -> Result<Vec<TagSummary>, sqlx::Error> {
    sqlx::query_as(
        "SELECT t.id, t.name, t.color_code FROM expense_tags et JOIN tags t ON t.id = et.tag_id
         WHERE et.expense_id = $1 ORDER BY et.ctid",
    )
    .bind(expense)
    .fetch_all(db)
    .await
}

async fn detail(db: &mut PgConnection, id: Uuid) -> Result<Detail, sqlx::Error> {
    Ok(Detail {
        expense: expense_by_id(db, id).await?,
        items: expense_items::of_expense(db, id).await?,
        tags: tags_of(db, id).await?,
    })
}

// ---------------------------------------------------------------- validation

fn base_dto(partial: bool) -> Vec<Field> {
    let required = |f: Field| if partial { f.optional() } else { f };
    vec![
        required(field("amount"))
            .not_empty("Amount is required")
            .number("Amount must be a number")
            .positive("Amount must be positive")
            .as_number(),
        required(field("categoryId")).not_empty("Category is required").uuid4("Category must be a valid UUID"),
        required(field("date")).not_empty("Date is required").date_string("Date must be a valid date"),
        field("source").optional().one_of(SOURCES, "Invalid expense source"),
        field("recurring").optional().boolean("Recurring must be a boolean"),
        required(field("recurrenceFrequency").when_recurring())
            .not_empty("Recurrence frequency is required when recurring is enabled")
            .one_of(FREQUENCIES, "Invalid recurrence frequency"),
        required(field("numberOfRecurrences").when_recurring())
            .not_empty("Number of recurrences is required when recurring is enabled")
            .int("Number of recurrences must be an integer")
            .min(1.0, "Number of recurrences must be at least 1")
            .max(365.0, "Number of recurrences cannot exceed 365")
            .as_number(),
        field("items")
            .optional()
            .array("Items must be an array")
            .array_max(100, "Cannot add more than 100 items per expense")
            .nested(expense_items::create_dto),
        field("gstApplicable").optional().boolean("GST applicability must be a boolean").as_boolean(),
        field("pstApplicable").optional().boolean("PST applicability must be a boolean").as_boolean(),
    ]
}

fn description_field() -> Field {
    field("description")
        .string("Description must be a string")
        .not_blank("Description is required")
        .max_length(500, "Description cannot exceed 500 characters")
}

fn tags_field() -> Field {
    field("tagIds")
        .array("Tag IDs must be an array")
        .array_not_empty("At least one tag is required")
        .each_uuid4("Each tag ID must be a valid UUID")
        .array_max(10, "Cannot add more than 10 tags per expense")
}

fn create_dto() -> Vec<Field> {
    let mut all = base_dto(false);
    all.insert(
        2,
        field("subcategoryId").not_empty("Subcategory is required").uuid4("Subcategory must be a valid UUID"),
    );
    all.insert(4, description_field());
    all.insert(10, tags_field());
    all
}

fn update_dto() -> Vec<Field> {
    let mut all = vec![
        field("subcategoryId").when_sent().uuid4("Subcategory must be a valid UUID"),
        description_field().when_sent(),
        tags_field().when_sent(),
    ];
    all.extend(base_dto(true));
    all
}

fn split_list(v: Value) -> Value {
    match v {
        Value::String(s) => s.split(',').map(js::trim).collect(),
        v => v,
    }
}

/// Splits a comma-separated list and drops the empty parts.
pub fn split_ids(v: Value) -> Value {
    match v {
        Value::String(s) => s.split(',').map(js::trim).filter(|s| !s.is_empty()).collect(),
        v => v,
    }
}

fn list_dto() -> Vec<Field> {
    vec![
        field("page").optional().as_number().int("Page must be an integer").min(1.0, "Page must be at least 1"),
        field("pageSize")
            .optional()
            .as_number()
            .int("Page size must be an integer")
            .min(1.0, "Page size must be at least 1")
            .max(100.0, "Page size cannot exceed 100"),
        field("categoryId").optional().uuid4("Category ID must be a valid UUID"),
        field("subcategoryId").optional().uuid4("Subcategory ID must be a valid UUID"),
        field("startDate").optional().date_string("Start date must be a valid date"),
        field("endDate").optional().date_string("End date must be a valid date"),
        field("sortOrder")
            .optional()
            .array("Sort order must be an array")
            .each_one_of(&["asc", "desc"], "Each sort order must be asc or desc")
            .split(split_list),
        field("sortBy")
            .optional()
            .array("Sort by must be an array")
            .each_string("Each sort field must be a string")
            .split(split_list),
        field("filterYear")
            .optional()
            .as_number()
            .int("filterYear must be an integer year")
            .min(1900.0, "")
            .max(2100.0, ""),
        field("filterMonth").optional().as_number().int("filterMonth must be an integer").min(1.0, "").max(12.0, ""),
        field("itemName")
            .optional()
            .string("Item name must be a string")
            .max_length(255, "Item name cannot exceed 255 characters"),
        field("tagIds")
            .optional()
            .array("Tag IDs must be an array")
            .each_uuid4("Each tag ID must be a valid UUID")
            .split(split_ids),
        field("excludeTagIds")
            .optional()
            .array("Excluded tag IDs must be an array")
            .each_uuid4("Each excluded tag ID must be a valid UUID")
            .split(split_ids),
    ]
}

// ---------------------------------------------------------------- create

fn flag(m: &Map<String, Value>, key: &str) -> Option<bool> {
    m.get(key).and_then(Value::as_bool)
}

fn number(m: &Map<String, Value>, key: &str) -> Option<f64> {
    m.get(key).and_then(Value::as_f64)
}

fn tag_ids(m: &Map<String, Value>, key: &str) -> Result<Vec<Uuid>, ApiError> {
    let list = m.get(key).and_then(Value::as_array);
    list.into_iter().flatten().filter_map(Value::as_str).map(http::uuid).collect()
}

async fn insert_tags(db: &mut PgConnection, expense: Uuid, tags: &[Uuid]) -> Result<(), sqlx::Error> {
    sqlx::query("INSERT INTO expense_tags (expense_id, tag_id) SELECT $1, unnest($2::uuid[])")
        .bind(expense)
        .bind(tags)
        .execute(db)
        .await?;
    Ok(())
}

struct NewExpense<'a> {
    user: Uuid,
    dto: &'a Map<String, Value>,
    amount: Decimal,
    tags: Vec<Uuid>,
}

impl NewExpense<'_> {
    async fn insert(
        &self,
        db: &mut PgConnection,
        date: NaiveDate,
        flags: (bool, bool),
        tax: taxes::Tax,
    ) -> Result<Uuid, ApiError> {
        let id: Uuid = sqlx::query_scalar(
            "INSERT INTO expenses (user_id, category_id, subcategory_id, amount, date, description, source, status,
               gst_applicable, pst_applicable, gst_amount, pst_amount)
             VALUES ($1, $2, $3, $4, $5, $6, $7::expense_source, 'confirmed', $8, $9, $10, $11) RETURNING id",
        )
        .bind(self.user)
        .bind(uuid_field(self.dto, "categoryId")?)
        .bind(uuid_field(self.dto, "subcategoryId")?)
        .bind(self.amount)
        .bind(date)
        .bind(text(self.dto, "description"))
        .bind(filled(self.dto, "source").unwrap_or("manual"))
        .bind(flags.0)
        .bind(flags.1)
        .bind(tax.gst)
        .bind(tax.pst)
        .fetch_one(&mut *db)
        .await?;
        insert_tags(db, id, &self.tags).await?;
        Ok(id)
    }
}

pub(crate) const NO_TAX: taxes::Tax = taxes::Tax { gst: Decimal::ZERO, pst: Decimal::ZERO };

async fn create(State(app): State<App>, user: User, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &create_dto())?;
    let subcategory = http::uuid(text(&b, "subcategoryId").unwrap_or_default())?;
    let sub = subcategories::find(&app.db, subcategory)
        .await?
        .ok_or_else(|| ApiError::not_found("Subcategory does not exist"))?;
    if Some(sub.category_id.to_string().as_str()) != text(&b, "categoryId") {
        return Err(ApiError::bad_request("Subcategory does not belong to the provided category"));
    }
    let new = NewExpense {
        user: user.id,
        amount: decimal(number(&b, "amount").unwrap_or(f64::NAN))?,
        tags: tag_ids(&b, "tagIds")?,
        dto: &b,
    };
    let items = b.get("items").and_then(Value::as_array).filter(|i| !i.is_empty());
    let body = match (flag(&b, "recurring"), items) {
        (Some(true), Some(_)) => {
            return Err(ApiError::bad_request("Line items are not supported on recurring expenses"));
        }
        (Some(true), None) => create_recurring(&app.db, &new).await?,
        (_, Some(items)) => create_with_items(&app.db, &new, items).await?,
        _ => create_single(&app.db, &new).await?,
    };
    created(body)
}

fn expense_date(b: &Map<String, Value>) -> Result<NaiveDate, ApiError> {
    http::date(text(b, "date").unwrap_or_default())
}

async fn create_single(db: &PgPool, new: &NewExpense<'_>) -> Result<Value, ApiError> {
    let rates = taxes::rates_for_user(db, new.user).await?;
    let flags = (flag(new.dto, "gstApplicable").unwrap_or(false), flag(new.dto, "pstApplicable").unwrap_or(false));
    let tax = taxes::line(new.amount, flags.0, flags.1, rates)?;
    let mut tx = db.begin().await?;
    let id = new.insert(&mut tx, expense_date(new.dto)?, flags, tax).await?;
    let expense = expense_by_id(&mut tx, id).await?;
    let tags = tags_of(&mut tx, id).await?;
    tx.commit().await?;
    let mut out = expense.json();
    out["tags"] = tags_json(&tags);
    Ok(out)
}

async fn create_with_items(db: &PgPool, new: &NewExpense<'_>, items: &[Value]) -> Result<Value, ApiError> {
    let items: Vec<&Map<String, Value>> = items.iter().filter_map(Value::as_object).collect();
    for item in &items {
        if let (Some(category), Some(id)) = (filled(item, "categoryId"), filled(item, "subcategoryId")) {
            let sub = subcategories::find(db, http::uuid(id)?)
                .await?
                .ok_or_else(|| ApiError::not_found(format!("Subcategory {id} does not exist")))?;
            if sub.category_id.to_string() != category {
                return Err(ApiError::bad_request(format!("Subcategory {id} does not belong to category {category}")));
            }
        }
    }
    let rates = taxes::rates_for_user(db, new.user).await?;
    let mut tx = db.begin().await?;
    let id = new.insert(&mut tx, expense_date(new.dto)?, (false, false), NO_TAX).await?;
    for item in items {
        let applies = |key| flag(item, key).unwrap_or(false) || flag(new.dto, key).unwrap_or(false);
        sqlx::query(
            "INSERT INTO expense_items (expense_id, name, amount, category_id, subcategory_id, notes, gst_applicable, pst_applicable)
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8)",
        )
        .bind(id)
        .bind(js::trim(text(item, "name").unwrap_or_default()))
        .bind(decimal(number(item, "amount").unwrap_or(f64::NAN))?)
        .bind(uuid_field(item, "categoryId")?)
        .bind(uuid_field(item, "subcategoryId")?)
        .bind(text(item, "notes").map(js::trim))
        .bind(applies("gstApplicable"))
        .bind(applies("pstApplicable"))
        .execute(&mut *tx)
        .await?;
    }
    apply_item_taxes(&mut tx, id, rates, None, None).await?;
    let out = detail(&mut tx, id).await?.json();
    tx.commit().await?;
    Ok(out)
}

/// Taxes each item and stores the totals on the expense. A flag that is given
/// here replaces the flag of every item.
pub(crate) async fn apply_item_taxes(
    db: &mut PgConnection,
    expense: Uuid,
    rates: taxes::Rates,
    gst: Option<bool>,
    pst: Option<bool>,
) -> Result<bool, ApiError> {
    let items = expense_items::of_expense(db, expense).await?;
    if items.is_empty() {
        return Ok(false);
    }
    let mut lines = Vec::new();
    for item in &items {
        let flags = (gst.unwrap_or(item.gst_applicable), pst.unwrap_or(item.pst_applicable));
        let tax = taxes::line(item.amount, flags.0, flags.1, rates)?;
        sqlx::query(
            "UPDATE expense_items SET gst_applicable = $2, pst_applicable = $3, gst_amount = $4, pst_amount = $5,
             updated_at = now() WHERE id = $1",
        )
        .bind(item.id)
        .bind(flags.0)
        .bind(flags.1)
        .bind(tax.gst)
        .bind(tax.pst)
        .execute(&mut *db)
        .await?;
        lines.push(tax);
    }
    let total = taxes::total(&lines);
    store_tax(db, expense, (total.gst > Decimal::ZERO, total.pst > Decimal::ZERO), total).await?;
    Ok(true)
}

pub(crate) async fn store_tax(
    db: &mut PgConnection,
    expense: Uuid,
    flags: (bool, bool),
    tax: taxes::Tax,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE expenses SET gst_applicable = $2, pst_applicable = $3, gst_amount = $4, pst_amount = $5,
         updated_at = now() WHERE id = $1",
    )
    .bind(expense)
    .bind(flags.0)
    .bind(flags.1)
    .bind(tax.gst)
    .bind(tax.pst)
    .execute(db)
    .await?;
    Ok(())
}

/// The date of occurrence `i`, always counted from the base date. A month step past the
/// end of a month lands on its last day: 31 January, 28 February, 31 March.
fn occurrence(base: DateTime<Utc>, frequency: &str, i: u32) -> Option<DateTime<Utc>> {
    match frequency {
        "weekly" => js::add_days(base, u64::from(i) * 7),
        "biweekly" => js::add_days(base, u64::from(i) * 14),
        "monthly" => base.checked_add_months(Months::new(i)),
        "quarterly" => base.checked_add_months(Months::new(i * 3)),
        "yearly" => base.checked_add_months(Months::new(i * 12)),
        _ => Some(base),
    }
}

/// Creates the series without items and returns the first expense without its tags,
/// as in the TypeScript backend. Every repeat carries the same tax.
async fn create_recurring(db: &PgPool, new: &NewExpense<'_>) -> Result<Value, ApiError> {
    let bad_date = || ApiError::internal("Invalid Date");
    let base = js::parse_date(text(new.dto, "date").unwrap_or_default()).ok_or_else(bad_date)?;
    let frequency = text(new.dto, "recurrenceFrequency").unwrap_or_default();
    let times = number(new.dto, "numberOfRecurrences").unwrap_or_default() as u32;
    let flags = (flag(new.dto, "gstApplicable").unwrap_or(false), flag(new.dto, "pstApplicable").unwrap_or(false));
    let rates = taxes::rates_for_user(db, new.user).await?;
    let tax = taxes::line(new.amount, flags.0, flags.1, rates)?;
    let mut tx = db.begin().await?;
    let mut first = None;
    for i in 0..times {
        let date = occurrence(base, frequency, i).ok_or_else(bad_date)?.date_naive();
        let id = new.insert(&mut tx, date, flags, tax).await?;
        if first.is_none() {
            first = Some(expense_by_id(&mut tx, id).await?);
        }
    }
    tx.commit().await?;
    Ok(first.ok_or_else(|| ApiError::internal("no expense created"))?.json())
}

// ---------------------------------------------------------------- read

#[derive(sqlx::FromRow)]
struct ListRow {
    expense_id: Uuid,
    user_id: Uuid,
    category_id: Uuid,
    subcategory_id: Option<Uuid>,
    amount: Decimal,
    date: NaiveDate,
    description: Option<String>,
    source: String,
    status: String,
    merchant_name: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
    gst_applicable: Option<bool>,
    pst_applicable: Option<bool>,
    gst_amount: Option<Decimal>,
    pst_amount: Option<Decimal>,
    category_name: String,
    category_type: String,
    category_color: Option<String>,
    category_icon: Option<String>,
    subcategory_name: Option<String>,
    tags: Option<Json<Value>>,
    item_count: Option<i64>,
}

impl ListRow {
    fn json(&self) -> Value {
        let amount = js::dec_num(self.amount);
        let gst = self.gst_amount.map_or(0.0, js::to_f64);
        let pst = self.pst_amount.map_or(0.0, js::to_f64);
        let mut out = json!({
            "id": self.expense_id,
            "userId": self.user_id,
            "categoryId": self.category_id,
            "subcategoryId": self.subcategory_id,
            "amount": amount,
            "date": self.date.to_string(),
            "description": self.description,
            "source": self.source,
            "status": self.status,
            "merchantName": self.merchant_name,
            "createdAt": js::iso(self.created_at),
            "updatedAt": js::iso(self.updated_at),
            "gstApplicable": self.gst_applicable.unwrap_or(false),
            "pstApplicable": self.pst_applicable.unwrap_or(false),
            "gstAmount": js::num(gst),
            "pstAmount": js::num(pst),
            "totalTaxAmount": js::num(gst + pst),
            // The list leaves tax out of this total; the detail view adds it.
            "totalWithTax": amount,
            "category": {
                "id": self.category_id,
                "name": self.category_name,
                "type": self.category_type,
                "colorCode": self.category_color,
                "icon": self.category_icon,
            },
        });
        if let (Some(id), Some(name)) = (self.subcategory_id, &self.subcategory_name) {
            out["subcategory"] = json!({ "id": id, "name": name });
        }
        out["itemCount"] = self.item_count.into();
        out["tags"] = self.tags.as_ref().map_or_else(|| json!([]), |t| t.0.clone());
        out
    }
}

fn push_filters(sql: &mut QueryBuilder<Postgres>, user: Uuid, q: &Map<String, Value>) -> Result<(), ApiError> {
    sql.push(" FROM mv_expense_list WHERE user_id = ").push_bind(user);
    if let Some(id) = uuid_field(q, "categoryId")? {
        sql.push(" AND category_id = ").push_bind(id);
    }
    if let Some(id) = uuid_field(q, "subcategoryId")? {
        sql.push(" AND subcategory_id = ").push_bind(id);
    }
    if let Some(name) = filled(q, "itemName") {
        sql.push(" AND item_names_text ILIKE ").push_bind(format!("%{name}%"));
    }
    let tags = tag_ids(q, "tagIds")?;
    if !tags.is_empty() {
        sql.push(" AND tag_ids && ").push_bind(tags);
    }
    let excluded = tag_ids(q, "excludeTagIds")?;
    if !excluded.is_empty() {
        sql.push(" AND NOT COALESCE(tag_ids && ").push_bind(excluded).push(", false)");
    }
    let (start, end) = (filled(q, "startDate"), filled(q, "endDate"));
    if let Some(d) = start {
        sql.push(" AND date >= ").push_bind(d.to_owned()).push("::date");
    }
    if let Some(d) = end {
        sql.push(" AND date <= ").push_bind(d.to_owned()).push("::date");
    }
    if let (Some(year), None, None) = (number(q, "filterYear"), start, end) {
        let year = year as i32;
        let month = number(q, "filterMonth").map(|m| m as i64);
        let from = js::ymd(year, month.unwrap_or(1), 1);
        let to = js::ymd(year, month.unwrap_or(12) + 1, 0);
        sql.push(" AND date BETWEEN ").push_bind(from).push(" AND ").push_bind(to);
    }
    Ok(())
}

fn order_by(q: &Map<String, Value>) -> String {
    let list = |key: &str, default: &'static str| -> Vec<String> {
        match q.get(key) {
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).map(str::to_owned).collect(),
            _ => vec![default.into()],
        }
    };
    let orders = list("sortOrder", "desc");
    let parts: Vec<String> = list("sortBy", "date")
        .iter()
        .enumerate()
        .map(|(i, name)| {
            let column = match name.as_str() {
                "amount" => "amount",
                "createdAt" => "created_at",
                "updatedAt" => "updated_at",
                _ => "date",
            };
            let order = orders.get(i).or(orders.first()).map_or("desc", String::as_str);
            format!("{column} {}", if order == "asc" { "ASC" } else { "DESC" })
        })
        .collect();
    // The id keeps pages stable when rows tie.
    if parts.is_empty() { "date DESC, expense_id".into() } else { parts.join(", ") + ", expense_id" }
}

async fn find_all(State(app): State<App>, user: User, Query(mut q): Query) -> ApiResult {
    validate(&mut q, &list_dto())?;
    let page = number(&q, "page").unwrap_or(1.0);
    let size = number(&q, "pageSize").unwrap_or(20.0);

    let mut data = QueryBuilder::new(
        "SELECT expense_id, user_id, category_id, subcategory_id, amount, date, description, source::text AS source,
         status::text AS status, merchant_name, created_at, updated_at, gst_applicable, pst_applicable, gst_amount,
         pst_amount, category_name, category_type::text AS category_type, category_color, category_icon,
         subcategory_name, to_jsonb(tags) AS tags,
         item_count::bigint AS item_count",
    );
    push_filters(&mut data, user.id, &q)?;
    data.push(format!(" ORDER BY {} LIMIT ", order_by(&q))).push_bind(size as i64);
    let offset = (page - 1.0) * size;
    if offset > i64::MAX as f64 {
        return Err(ApiError::internal("OFFSET is out of range for type bigint"));
    }
    data.push(" OFFSET ").push_bind(offset as i64);
    let mut sums = QueryBuilder::new("SELECT COUNT(*), COALESCE(SUM(amount), 0)");
    push_filters(&mut sums, user.id, &q)?;
    let (rows, (total, amount)) = tokio::try_join!(
        data.build_query_as::<ListRow>().fetch_all(&app.db),
        sums.build_query_as::<(i64, Decimal)>().fetch_one(&app.db),
    )?;
    ok(json!({
        "data": rows.iter().map(ListRow::json).collect::<Vec<_>>(),
        "pagination": {
            "page": js::num(page),
            "limit": js::num(size),
            "total": total,
            "totalPages": js::num((total as f64 / size).ceil()),
        },
        "summary": { "totalAmount": js::dec_num(amount), "count": total },
    }))
}

async fn owned(db: &PgPool, user: Uuid, id: &str) -> Result<Detail, ApiError> {
    let found: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM expenses WHERE id = $1 AND user_id = $2 AND deleted_at IS NULL")
            .bind(http::uuid(id)?)
            .bind(user)
            .fetch_optional(db)
            .await?;
    let found = found.ok_or_else(|| ApiError::not_found(format!("Expense with ID {id} not found")))?;
    Ok(detail(&mut *db.acquire().await?, found).await?)
}

async fn find_one(State(app): State<App>, user: User, Path(id): Path<String>) -> ApiResult {
    let found = owned(&app.db, user.id, &id).await?;
    ok(found.json())
}

/// A truthy integer from an unvalidated query parameter.
fn int_param(q: &Query, key: &str) -> Option<i64> {
    q.text(key).and_then(|s| js::parse_int(&s))
}

async fn totals(State(app): State<App>, user: User, q: Query) -> ApiResult {
    let id = |key: &str| q.text(key).map(|s| http::uuid(&s)).transpose();
    let day = |key: &str| q.text(key).map(|s| http::date(&s)).transpose();
    let (category, subcategory) = (id("categoryId")?, id("subcategoryId")?);
    let (start, end) = (day("startDate")?, day("endDate")?);
    let year = int_param(&q, "filterYear").filter(|y| *y != 0).map(js::date_year);
    let raw_month = int_param(&q, "filterMonth");
    let month = raw_month.filter(|m| *m != 0);
    let invalid = || ApiError::internal("Invalid Date");

    let mut sql = QueryBuilder::<Postgres>::new(
        "SELECT COUNT(*), COALESCE(SUM(amount + gst_amount + pst_amount), 0) FROM expenses WHERE deleted_at IS NULL AND user_id = ",
    );
    sql.push_bind(user.id);
    if let Some(id) = category {
        sql.push(" AND category_id = ").push_bind(id);
    }
    if let Some(id) = subcategory {
        sql.push(" AND subcategory_id = ").push_bind(id);
    }
    // An explicit range and a year filter together match either of them.
    let mut ranges = Vec::new();
    if start.is_some() || end.is_some() {
        ranges.push((start, end));
    }
    if let Some(y) = year {
        let from = js::ymd(y, month.unwrap_or(1), 1).ok_or_else(invalid)?;
        let to = js::ymd(y, month.unwrap_or(12) + 1, 0).ok_or_else(invalid)?;
        ranges.push((Some(from), Some(to)));
    }
    for (i, (from, to)) in ranges.iter().enumerate() {
        sql.push(if i == 0 { " AND (" } else { " OR " });
        sql.push("(TRUE");
        if let Some(d) = from {
            sql.push(" AND date >= ").push_bind(*d);
        }
        if let Some(d) = to {
            sql.push(" AND date <= ").push_bind(*d);
        }
        sql.push(")");
    }
    if !ranges.is_empty() {
        sql.push(")");
    }
    let (count, total): (i64, Decimal) = sql.build_query_as().fetch_one(&app.db).await?;

    let mut out = json!({ "total": js::dec_num(total), "count": count });
    if let Some(category) = category {
        let on = match (start, year) {
            (Some(d), _) => d,
            (None, Some(y)) => js::ymd(y, raw_month.unwrap_or(1), 1).ok_or_else(invalid)?,
            (None, None) => Utc::now().date_naive(),
        };
        if let Some(found) = budgets::effective(&app.db, category, subcategory, on).await? {
            out["budgetAmount"] = js::dec_num(found.budget.amount);
            if let Some(p) = budgets::derive_period(found.budget.start_date, found.budget.end_date) {
                out["budgetPeriod"] = p.into();
            }
            out["budgetSource"] = found.source.into();
        }
    }
    ok(out)
}

// ---------------------------------------------------------------- update

/// An edit must leave the expense with a subcategory, a description and a tag.
/// Older expenses may lack them, so their first edit has to fill the gaps.
async fn assert_stays_classified(db: &PgPool, old: &Detail, dto: &Map<String, Value>) -> Result<(), ApiError> {
    let old_category = old.expense.category_id.to_string();
    let old_subcategory = old.expense.subcategory_id.map(|s| s.to_string());
    let category = text(dto, "categoryId").unwrap_or(&old_category);
    let subcategory = text(dto, "subcategoryId").or(old_subcategory.as_deref()).filter(|s| !s.is_empty());
    let description = text(dto, "description").or(old.expense.description.as_deref());
    let tag_count = dto.get("tagIds").and_then(Value::as_array).map_or(old.tags.len(), Vec::len);
    let missing: Vec<&str> = [
        (subcategory.is_none(), "subcategory"),
        (description.is_none_or(|d| js::trim(d).is_empty()), "description"),
        (tag_count == 0, "tags"),
    ]
    .iter()
    .filter(|m| m.0)
    .map(|m| m.1)
    .collect();
    let Some(subcategory) = subcategory.filter(|_| missing.is_empty()) else {
        return Err(ApiError::bad_request(format!("Fill in the missing fields: {}", missing.join(", "))));
    };
    if category != old_category || Some(subcategory) != old_subcategory.as_deref() {
        let sub = subcategories::find(db, http::uuid(subcategory)?).await?;
        if sub.is_none_or(|s| s.category_id.to_string() != category) {
            return Err(ApiError::bad_request("Subcategory does not belong to the expense category"));
        }
    }
    Ok(())
}

async fn update(State(app): State<App>, user: User, Path(id): Path<String>, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &update_dto())?;
    let old = owned(&app.db, user.id, &id).await?;
    let id = old.expense.id;
    if b.get("amount") == Some(&Value::Null) {
        return Err(ApiError::bad_request("Amount must be positive"));
    }
    assert_stays_classified(&app.db, &old, &b).await?;

    let amount = number(&b, "amount").map(decimal).transpose()?;
    // The edit form sends every box, so only a box that differs from the stored one counts.
    let amount_changed = amount.is_some_and(|a| a != old.expense.amount);
    let gst = flag(&b, "gstApplicable").filter(|v| *v != old.expense.gst_applicable);
    let pst = flag(&b, "pstApplicable").filter(|v| *v != old.expense.pst_applicable);
    let mut sql = QueryBuilder::<Postgres>::new("UPDATE expenses SET updated_at = now()");
    if let Some(a) = amount {
        sql.push(", amount = ").push_bind(a);
    }
    // A null category or tax flag violates NOT NULL, which the API reports as a 500.
    if b.contains_key("categoryId") {
        sql.push(", category_id = ").push_bind(uuid_field(&b, "categoryId")?);
    }
    if let Some(sub) = uuid_field(&b, "subcategoryId")? {
        sql.push(", subcategory_id = ").push_bind(sub);
    }
    match b.get("date") {
        // `new Date(null)` is the epoch.
        Some(Value::Null) => {
            sql.push(", date = ").push_bind(budgets::wide_start());
        }
        Some(_) => {
            sql.push(", date = ").push_bind(expense_date(&b)?);
        }
        None => {}
    }
    if let Some(d) = text(&b, "description") {
        sql.push(", description = ").push_bind(d);
    }
    if let Some(v) = gst {
        sql.push(", gst_applicable = ").push_bind(v);
    }
    if let Some(v) = pst {
        sql.push(", pst_applicable = ").push_bind(v);
    }
    sql.push(" WHERE id = ").push_bind(id);

    // Prisma skips the UPDATE, and so keeps updatedAt, when no column changes.
    let changed = ["amount", "categoryId", "date", "gstApplicable", "pstApplicable"].iter().any(|k| b.contains_key(*k))
        || text(&b, "subcategoryId").is_some()
        || text(&b, "description").is_some();
    let rates = taxes::rates_for_user(&app.db, user.id).await?;
    let mut tx = app.db.begin().await?;
    if changed {
        sql.build().execute(&mut *tx).await?;
    }
    if b.contains_key("tagIds") {
        sqlx::query("DELETE FROM expense_tags WHERE expense_id = $1").bind(id).execute(&mut *tx).await?;
        insert_tags(&mut tx, id, &tag_ids(&b, "tagIds")?).await?;
    }
    if amount_changed || gst.is_some() || pst.is_some() {
        let flags = (gst.unwrap_or(old.expense.gst_applicable), pst.unwrap_or(old.expense.pst_applicable));
        if !apply_item_taxes(&mut tx, id, rates, gst, pst).await? {
            let tax = taxes::line(amount.unwrap_or(old.expense.amount), flags.0, flags.1, rates)?;
            store_tax(&mut tx, id, flags, tax).await?;
        }
    }
    tx.commit().await?;
    ok(detail(&mut *app.db.acquire().await?, id).await?.json())
}

async fn remove(State(app): State<App>, user: User, Path(id): Path<String>) -> ApiResult {
    let found = owned(&app.db, user.id, &id).await?;
    sqlx::query("UPDATE expenses SET deleted_at = now(), updated_at = now() WHERE id = $1")
        .bind(found.expense.id)
        .execute(&app.db)
        .await?;
    http::no_content()
}
