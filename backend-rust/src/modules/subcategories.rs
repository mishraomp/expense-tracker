//! Subcategories. Anyone can read them. They have no owner of their own, so changes
//! follow the parent category: anyone may change those of a shared category (type
//! predefined or user_id NULL), and only the owner those of a custom one.

use axum::{
    Router,
    extract::{Path, State},
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde_json::{Map, Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    budgets::{self, Owner},
    error::{ApiError, ApiResult, created, ok},
    http::{self, Body, Query, date_field, text, uuid_field},
    js,
    modules::categories,
    validate::{Field, field, validate},
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/subcategories", post(create).get(find_all))
        .route("/subcategories/{id}", get(find_one).patch(update).delete(remove))
        .route("/subcategories/{id}/expenses-count", get(expenses_count))
}

#[derive(Clone, sqlx::FromRow)]
pub struct Subcategory {
    pub id: Uuid,
    pub name: String,
    pub category_id: Uuid,
    pub color_code: Option<String>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
}

pub const COLUMNS: &str = "id, name, category_id, color_code, created_at, updated_at";

impl Subcategory {
    pub fn entity(&self) -> Map<String, Value> {
        http::into_object(Some(json!({
            "id": self.id,
            "name": self.name,
            "categoryId": self.category_id,
            "colorCode": self.color_code,
            "createdAt": js::iso(self.created_at),
            "updatedAt": js::iso(self.updated_at),
        })))
    }
}

fn budget_fields() -> [Field; 4] {
    [
        field("budgetAmount").optional().string(""),
        field("budgetPeriod").optional().budget_period(),
        field("budgetStartDate").optional().date_string(""),
        field("budgetEndDate").optional().date_string(""),
    ]
}

fn create_dto() -> Vec<Field> {
    let mut all =
        vec![field("name").not_empty("").string("").max_length(100, ""), field("categoryId").not_empty("").uuid()];
    all.extend(budget_fields());
    all
}

fn update_dto() -> Vec<Field> {
    let mut all =
        vec![field("name").when_sent().string("").max_length(100, ""), field("categoryId").when_sent().uuid()];
    all.extend(budget_fields());
    all
}

fn query_dto() -> Vec<Field> {
    vec![field("categoryId").when_sent().uuid(), field("targetDate").optional().date_string("")]
}

pub async fn find(db: &PgPool, id: Uuid) -> Result<Option<Subcategory>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM subcategories WHERE id = $1")))
        .bind(id)
        .fetch_optional(db)
        .await
}

fn save_error(e: sqlx::Error) -> ApiError {
    if let Some(db) = e.as_database_error() {
        if db.is_unique_violation() {
            return ApiError::conflict("Subcategory name must be unique within the category");
        }
        if db.message().contains("Cannot create more than 50 subcategories") {
            return ApiError::conflict("Cannot create more than 50 subcategories per category");
        }
    }
    e.into()
}

fn may_use(c: &categories::Category, user: Uuid) -> bool {
    c.r#type == "predefined" || c.user_id.is_none_or(|owner| owner == user)
}

/// Live expenses and live line items using the subcategory.
async fn uses(db: &PgPool, id: Uuid) -> Result<i64, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT (SELECT count(*) FROM expenses WHERE subcategory_id = $1 AND deleted_at IS NULL)
              + (SELECT count(*) FROM expense_items WHERE subcategory_id = $1 AND deleted_at IS NULL)",
    )
    .bind(id)
    .fetch_one(db)
    .await
}

async fn with_budget(db: &PgPool, s: &Subcategory, mut out: Map<String, Value>) -> ApiResult<Value> {
    let budget = budgets::active(db, Owner::Subcategory(s.id), Utc::now().date_naive()).await?;
    budgets::display(&mut out, budget.as_ref());
    Ok(Value::Object(out))
}

async fn create(State(app): State<App>, user: User, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &create_dto())?;
    let parent = http::uuid(text(&b, "categoryId").unwrap_or_default())?;
    let Some(category) = categories::find(&app.db, parent).await? else {
        return Err(ApiError::bad_request("Parent category does not exist"));
    };
    if !may_use(&category, user.id) {
        return Err(ApiError::forbidden("Not allowed to add to this category"));
    }
    let sub: Subcategory = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO subcategories (name, category_id) VALUES ($1, $2) RETURNING {COLUMNS}"
    )))
    .bind(js::trim(text(&b, "name").unwrap_or_default()))
    .bind(parent)
    .fetch_one(&app.db)
    .await
    .map_err(save_error)?;
    if b.get("budgetAmount") == Some(&Value::Null) {
        return Err(ApiError::internal("Cannot read properties of null (reading 'toString')"));
    }
    budgets::apply(&app.db, Owner::Subcategory(sub.id), category.user_id, &b).await?;
    created(with_budget(&app.db, &sub, sub.entity()).await?)
}

async fn find_all(State(app): State<App>, _: User, Query(mut q): Query) -> ApiResult {
    validate(&mut q, &query_dto())?;
    let on = date_field(&q, "targetDate")?.unwrap_or_else(|| Utc::now().date_naive());
    let rows: Vec<Subcategory> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM subcategories WHERE $1::uuid IS NULL OR category_id = $1 ORDER BY name"
    )))
    .bind(uuid_field(&q, "categoryId")?)
    .fetch_all(&app.db)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|s| s.id).collect();
    let active = budgets::active_batch(&app.db, true, &ids, on).await?;
    ok(rows
        .iter()
        .map(|s| {
            let mut out = s.entity();
            budgets::display(&mut out, active.get(&s.id));
            Value::Object(out)
        })
        .collect())
}

async fn existing(db: &PgPool, id: &str) -> Result<(Subcategory, categories::Category), ApiError> {
    let missing = || ApiError::not_found("Subcategory not found");
    let sub = find(db, http::uuid(id)?).await?.ok_or_else(missing)?;
    let category = categories::find(db, sub.category_id).await?.ok_or_else(missing)?;
    Ok((sub, category))
}

async fn find_one(State(app): State<App>, _: User, Path(id): Path<String>) -> ApiResult {
    let (sub, category) = existing(&app.db, &id).await?;
    let mut out = sub.entity();
    out.insert("category".into(), Value::Object(category.entity()));
    ok(with_budget(&app.db, &sub, out).await?)
}

async fn update(State(app): State<App>, user: User, Path(id): Path<String>, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &update_dto())?;
    let (old, category) = existing(&app.db, &id).await?;
    // Same category as now is not a move.
    let moved = uuid_field(&b, "categoryId")?.filter(|t| *t != old.category_id);
    if !may_use(&category, user.id) {
        return Err(ApiError::forbidden("Not allowed to modify this subcategory"));
    }
    if let Some(target) = moved {
        let Some(dest) = categories::find(&app.db, target).await? else {
            return Err(ApiError::bad_request("Target category does not exist"));
        };
        if !may_use(&dest, user.id) {
            return Err(ApiError::forbidden("Not allowed to move a subcategory into this category"));
        }
        // Moving it would leave those expenses and items under the old category.
        let in_use = uses(&app.db, old.id).await?;
        if in_use > 0 {
            return Err(ApiError::bad_request(format!(
                "This subcategory is used by {in_use} expenses or items, so it cannot be moved to another category."
            )));
        }
    }
    let sub: Subcategory = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE subcategories SET name = COALESCE($2, name), category_id = COALESCE($3, category_id), updated_at = now()
         WHERE id = $1 RETURNING {COLUMNS}"
    )))
    .bind(old.id)
    .bind(text(&b, "name").map(js::trim))
    .bind(moved)
    .fetch_one(&app.db)
    .await
    .map_err(|e| match e.as_database_error() {
        Some(db) if db.is_unique_violation() => save_error(e),
        _ => e.into(),
    })?;
    budgets::apply(&app.db, Owner::Subcategory(old.id), category.user_id, &b).await?;
    ok(with_budget(&app.db, &sub, sub.entity()).await?)
}

async fn remove(State(app): State<App>, user: User, Path(id): Path<String>) -> ApiResult {
    let (sub, category) = existing(&app.db, &id).await?;
    if !may_use(&category, user.id) {
        return Err(ApiError::forbidden("Not allowed to delete this subcategory"));
    }
    let id = sub.id;
    // Every live expense needs a subcategory, so one that is in use stays.
    let in_use: i64 =
        sqlx::query_scalar("SELECT count(*) FROM expenses WHERE subcategory_id = $1 AND deleted_at IS NULL")
            .bind(id)
            .fetch_one(&app.db)
            .await?;
    if in_use > 0 {
        return Err(ApiError::conflict(format!(
            "This subcategory is used by {in_use} expenses. Move them to another one first."
        )));
    }
    let done = sqlx::query("DELETE FROM subcategories WHERE id = $1").bind(id).execute(&app.db).await?;
    if done.rows_affected() == 0 {
        // Prisma throws P2025 here, which the API reports as a 500.
        return Err(ApiError::internal("No record was found for a delete."));
    }
    ok(json!({ "affectedExpenses": 0 }))
}

async fn expenses_count(State(app): State<App>, _: User, Path(id): Path<String>) -> ApiResult {
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM expenses WHERE subcategory_id = $1")
        .bind(http::uuid(&id)?)
        .fetch_one(&app.db)
        .await?;
    ok(json!({ "count": count }))
}
