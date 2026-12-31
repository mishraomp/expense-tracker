use axum::{
    Router,
    extract::{Path, State},
    routing::{get, put},
};
use chrono::{DateTime, NaiveDate, Utc};
use serde_json::{Map, Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    budgets::{self, Owner},
    error::{ApiError, ApiResult, created, ok},
    http::{self, Body, Query, filled, text},
    js,
    validate::{Field, field, validate},
};

pub fn routes() -> Router<App> {
    Router::new().route("/categories", get(find_all).post(create)).route("/categories/{id}", put(update).delete(remove))
}

#[derive(Clone, sqlx::FromRow)]
pub struct Category {
    pub id: Uuid,
    pub name: String,
    pub r#type: String,
    pub color_code: Option<String>,
    pub icon: Option<String>,
    pub user_id: Option<Uuid>,
    pub created_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub deleted_at: Option<DateTime<Utc>>,
}

pub const COLUMNS: &str = "id, name, type::text AS type, color_code, icon, user_id, created_at, updated_at, deleted_at";

impl Category {
    /// All columns, as the Prisma client returns them.
    pub fn entity(&self) -> Map<String, Value> {
        http::into_object(Some(json!({
            "id": self.id,
            "name": self.name,
            "type": self.r#type,
            "colorCode": self.color_code,
            "icon": self.icon,
            "userId": self.user_id,
            "createdAt": js::iso(self.created_at),
            "updatedAt": js::iso(self.updated_at),
            "deletedAt": js::iso_opt(self.deleted_at),
        })))
    }

    /// The part shown inside expenses.
    pub fn summary(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "type": self.r#type,
            "colorCode": self.color_code,
            "icon": self.icon,
        })
    }
}

fn budget_fields() -> Vec<Field> {
    vec![
        field("budgetPeriod").optional().budget_period(),
        field("budgetStartDate").optional().date_string(""),
        field("budgetEndDate").optional().date_string(""),
    ]
}

fn dto(name: Field) -> Vec<Field> {
    let mut all = vec![
        name,
        field("colorCode").optional().string(""),
        field("icon").optional().string(""),
        field("budgetAmount").optional(),
    ];
    all.extend(budget_fields());
    all
}

pub async fn find(db: &PgPool, id: Uuid) -> Result<Option<Category>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM categories WHERE id = $1")))
        .bind(id)
        .fetch_optional(db)
        .await
}

async fn live(db: &PgPool, id: &str) -> Result<Category, ApiError> {
    find(db, http::uuid(id)?)
        .await?
        .filter(|c| c.deleted_at.is_none())
        .ok_or_else(|| ApiError::not_found("Category not found"))
}

async fn name_taken(db: &PgPool, user: Uuid, name: &str, except: Option<Uuid>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM categories WHERE deleted_at IS NULL AND type = 'custom' AND user_id = $1
           AND lower(name) = lower($2::text) AND ($3::uuid IS NULL OR id <> $3))",
    )
    .bind(user)
    .bind(name)
    .bind(except)
    .fetch_one(db)
    .await
}

fn today() -> NaiveDate {
    Utc::now().date_naive()
}

async fn with_budget(db: &PgPool, c: &Category) -> ApiResult<Value> {
    let mut out = c.entity();
    budgets::display(&mut out, budgets::active(db, Owner::Category(c.id), today()).await?.as_ref());
    Ok(Value::Object(out))
}

async fn find_all(State(app): State<App>, user: User, q: Query) -> ApiResult {
    let on = q.text("targetDate").map(|d| http::date(&d)).transpose()?.unwrap_or_else(today);
    let rows: Vec<Category> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM categories c WHERE deleted_at IS NULL
           AND (type = 'predefined' OR (type = 'custom' AND user_id = $1)) ORDER BY c.type, name"
    )))
    .bind(user.id)
    .fetch_all(&app.db)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|c| c.id).collect();
    let active = budgets::active_batch(&app.db, false, &ids, on).await?;
    ok(rows
        .iter()
        .map(|c| {
            let mut out = c.entity();
            budgets::display(&mut out, active.get(&c.id));
            Value::Object(out)
        })
        .collect())
}

async fn create(State(app): State<App>, user: User, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &dto(field("name").string("").not_empty("")))?;
    let name = text(&b, "name").unwrap_or_default();
    if name_taken(&app.db, user.id, name, None).await? {
        return Err(ApiError::bad_request("Category name already exists"));
    }
    let category: Category = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO categories (type, user_id, name, color_code, icon) VALUES ('custom', $1, $2, $3, $4) RETURNING {COLUMNS}"
    )))
    .bind(user.id)
    .bind(name)
    .bind(text(&b, "colorCode"))
    .bind(text(&b, "icon"))
    .fetch_one(&app.db)
    .await?;
    if b.get("budgetAmount") == Some(&Value::Null) {
        return Err(ApiError::internal("Cannot read properties of null (reading 'toString')"));
    }
    budgets::apply(&app.db, Owner::Category(category.id), Some(user.id), &b).await?;
    created(with_budget(&app.db, &category).await?)
}

async fn update(State(app): State<App>, user: User, Path(id): Path<String>, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &dto(field("name").optional().string("")))?;
    let old = live(&app.db, &id).await?;
    let predefined = old.r#type == "predefined";
    let new_name = filled(&b, "name").filter(|n| *n != old.name);
    if predefined {
        // Only the color and the budget of a predefined category can change.
        if new_name.is_some() {
            return Err(ApiError::forbidden("Cannot change name of predefined category"));
        }
        if filled(&b, "icon").is_some_and(|i| Some(i) != old.icon.as_deref()) {
            return Err(ApiError::forbidden("Cannot change icon of predefined category"));
        }
    } else {
        if old.user_id != Some(user.id) {
            return Err(ApiError::forbidden("Not allowed to modify this category"));
        }
        if let Some(name) = new_name
            && name_taken(&app.db, user.id, name, Some(old.id)).await?
        {
            return Err(ApiError::bad_request("Category name already exists"));
        }
    }
    let changeable = |key| if predefined { None } else { text(&b, key) };
    let updated: Category = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE categories SET name = COALESCE($2, name), color_code = COALESCE($3, color_code), icon = COALESCE($4, icon),
         updated_at = now() WHERE id = $1 RETURNING {COLUMNS}"
    )))
    .bind(old.id)
    .bind(changeable("name"))
    .bind(text(&b, "colorCode"))
    .bind(changeable("icon"))
    .fetch_one(&app.db)
    .await?;
    let budget_user = if predefined { old.user_id } else { Some(user.id) };
    budgets::apply(&app.db, Owner::Category(old.id), budget_user, &b).await?;
    ok(with_budget(&app.db, &updated).await?)
}

async fn remove(State(app): State<App>, user: User, Path(id): Path<String>) -> ApiResult {
    let category = live(&app.db, &id).await?;
    if category.r#type == "predefined" {
        return Err(ApiError::forbidden("Cannot delete predefined category"));
    }
    if category.user_id != Some(user.id) {
        return Err(ApiError::forbidden("Not allowed to delete this category"));
    }
    sqlx::query("UPDATE categories SET deleted_at = now(), updated_at = now() WHERE id = $1")
        .bind(category.id)
        .execute(&app.db)
        .await?;
    http::empty_ok()
}
