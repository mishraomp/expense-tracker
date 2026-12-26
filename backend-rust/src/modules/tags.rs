use axum::{
    Router,
    extract::{Path, State},
    routing::get,
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    error::{ApiError, ApiResult, created, ok},
    http::{self, Body, filled, text},
    js,
    validate::{Field, field, validate},
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/tags", get(find_all).post(create))
        .route("/tags/{id}", get(find_one).patch(update).delete(remove))
}

#[derive(sqlx::FromRow)]
struct Tag {
    id: Uuid,
    name: String,
    color_code: Option<String>,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

const COLUMNS: &str = "id, name, color_code, created_at, updated_at";

impl Tag {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "name": self.name,
            "colorCode": self.color_code,
            "createdAt": js::iso(self.created_at),
            "updatedAt": js::iso(self.updated_at),
        })
    }
}

fn create_dto() -> Vec<Field> {
    vec![field("name").string("").max_length(50, ""), field("colorCode").optional().string("").hex_color()]
}

fn update_dto() -> Vec<Field> {
    vec![field("name").optional().string("").max_length(50, ""), field("colorCode").optional().string("").hex_color()]
}

async fn owned(db: &PgPool, user: Uuid, id: &str) -> Result<Tag, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM tags WHERE id = $1 AND user_id = $2")))
        .bind(http::uuid(id)?)
        .bind(user)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found(format!("Tag with ID {id} not found")))
}

/// ILIKE without escaping, so `%` and `_` in a name act as wildcards. The Prisma
/// `equals` filter with `mode: 'insensitive'` does the same.
async fn name_taken(db: &PgPool, user: Uuid, name: &str, except: Option<Uuid>) -> Result<bool, sqlx::Error> {
    sqlx::query_scalar(
        "SELECT EXISTS (SELECT 1 FROM tags WHERE user_id = $1 AND name ILIKE $2 AND ($3::uuid IS NULL OR id <> $3))",
    )
    .bind(user)
    .bind(name)
    .bind(except)
    .fetch_one(db)
    .await
}

async fn find_all(State(app): State<App>, user: User) -> ApiResult {
    let tags: Vec<Tag> =
        sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM tags WHERE user_id = $1 ORDER BY name")))
            .bind(user.id)
            .fetch_all(&app.db)
            .await?;
    ok(tags.iter().map(Tag::json).collect())
}

async fn find_one(State(app): State<App>, user: User, Path(id): Path<String>) -> ApiResult {
    ok(owned(&app.db, user.id, &id).await?.json())
}

async fn create(State(app): State<App>, user: User, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &create_dto())?;
    let name = text(&b, "name").unwrap_or_default();
    if name_taken(&app.db, user.id, name, None).await? {
        return Err(ApiError::conflict(format!("Tag \"{name}\" already exists")));
    }
    let tag: Tag = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO tags (user_id, name, color_code) VALUES ($1, $2, $3) RETURNING {COLUMNS}"
    )))
    .bind(user.id)
    .bind(js::trim(name))
    .bind(filled(&b, "colorCode"))
    .fetch_one(&app.db)
    .await?;
    created(tag.json())
}

async fn update(State(app): State<App>, user: User, Path(id): Path<String>, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &update_dto())?;
    let old = owned(&app.db, user.id, &id).await?;
    if let Some(name) = filled(&b, "name")
        && name.to_lowercase() != old.name.to_lowercase()
        && name_taken(&app.db, user.id, name, Some(old.id)).await?
    {
        return Err(ApiError::conflict(format!("Tag \"{name}\" already exists")));
    }
    if b.get("name") == Some(&Value::Null) {
        return Err(ApiError::internal("Cannot read properties of null (reading 'trim')"));
    }
    let tag: Tag = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE tags SET name = COALESCE($2, name), color_code = CASE WHEN $3 THEN $4 ELSE color_code END,
         updated_at = now() WHERE id = $1 RETURNING {COLUMNS}"
    )))
    .bind(old.id)
    .bind(text(&b, "name").map(js::trim))
    .bind(b.contains_key("colorCode"))
    .bind(text(&b, "colorCode"))
    .fetch_one(&app.db)
    .await?;
    ok(tag.json())
}

async fn remove(State(app): State<App>, user: User, Path(id): Path<String>) -> ApiResult {
    let tag = owned(&app.db, user.id, &id).await?;
    let only_tag_on: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM expenses e WHERE e.deleted_at IS NULL
           AND EXISTS (SELECT 1 FROM expense_tags t WHERE t.expense_id = e.id AND t.tag_id = $1)
           AND NOT EXISTS (SELECT 1 FROM expense_tags t WHERE t.expense_id = e.id AND t.tag_id <> $1)",
    )
    .bind(tag.id)
    .fetch_one(&app.db)
    .await?;
    if only_tag_on > 0 {
        return Err(ApiError::conflict(format!(
            "This is the only tag on {only_tag_on} expenses. Give them another tag first."
        )));
    }
    sqlx::query("DELETE FROM tags WHERE id = $1").bind(tag.id).execute(&app.db).await?;
    http::no_content()
}
