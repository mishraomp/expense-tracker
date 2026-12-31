//! `POST /expenses/bulk`: names instead of IDs, with duplicate detection.

use std::collections::{HashMap, HashSet};

use axum::extract::State;
use rust_decimal::Decimal;
use serde_json::{Map, Value, json};
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    error::{ApiError, ApiResult, created},
    http::{Body, decimal, text},
    js,
    modules::{
        categories::{self, Category},
        expenses::SOURCES,
        subcategories::{self, Subcategory},
    },
    validate::{Field, field, validate},
};

const ROW_FIELDS: &[&str] = &["amount", "categoryName", "subcategoryName", "date", "description", "tagNames", "source"];

fn row_dto() -> Vec<Field> {
    vec![
        field("amount")
            .not_empty("Amount is required")
            .number("Amount must be a number")
            .positive("Amount must be positive")
            .as_number(),
        field("categoryName")
            .not_empty("Category name is required")
            .string("Category name must be a string")
            .max_length(100, "Category name cannot exceed 100 characters"),
        field("subcategoryName")
            .not_empty("Subcategory name is required")
            .string("Subcategory name must be a string")
            .max_length(100, "Subcategory name cannot exceed 100 characters"),
        field("date").not_empty("Date is required").date_string("Date must be a valid date"),
        field("description")
            .string("Description must be a string")
            .not_blank("Description is required")
            .max_length(500, "Description cannot exceed 500 characters"),
        field("tagNames")
            .array("Tag names must be an array")
            .array_not_empty("At least one tag is required")
            .each_string("Each tag name must be a string")
            .array_max(10, "Cannot add more than 10 tags per expense"),
        field("source").optional().one_of(SOURCES, "Invalid expense source"),
    ]
}

fn dto() -> Vec<Field> {
    vec![
        field("expenses")
            .array("Expenses must be an array")
            .array_not_empty("At least one expense is required")
            .nested(row_dto),
    ]
}

struct NewRow {
    index: usize,
    id: Uuid,
    category: Uuid,
    subcategory: Uuid,
    amount: Decimal,
    date: chrono::NaiveDate,
    description: String,
    tags: Vec<Uuid>,
}

#[derive(sqlx::FromRow)]
struct Raw {
    id: Uuid,
    category_id: Uuid,
    subcategory_id: Option<Uuid>,
    amount: Decimal,
    date: chrono::NaiveDate,
    description: Option<String>,
    source: String,
    status: String,
    created_at: chrono::DateTime<chrono::Utc>,
    updated_at: chrono::DateTime<chrono::Utc>,
}

impl Raw {
    /// The database entity as the Prisma client serialises it: decimals are strings, dates are full timestamps.
    fn json(&self, user: Uuid, category: Option<&Category>, subcategory: Option<&Subcategory>) -> Value {
        json!({
            "id": self.id,
            "userId": user,
            "categoryId": self.category_id,
            "amount": js::dec_str(self.amount),
            "date": js::iso(js::midnight(self.date)),
            "description": self.description,
            "source": self.source,
            "status": self.status,
            "importSessionId": null,
            "connectionId": null,
            "externalId": null,
            "merchantName": null,
            "createdAt": js::iso(self.created_at),
            "updatedAt": js::iso(self.updated_at),
            "deletedAt": null,
            "subcategoryId": self.subcategory_id,
            "gstApplicable": false,
            "pstApplicable": false,
            "gstAmount": "0",
            "pstAmount": "0",
            "category": category.map(|c| Value::Object(c.entity())),
            "subcategory": subcategory.map(|s| Value::Object(s.entity())),
        })
    }
}

async fn insert(app: &App, user: Uuid, rows: &[NewRow]) -> Result<Vec<Raw>, sqlx::Error> {
    // One transaction: the database checks at commit that each expense has a tag.
    // One statement per table, so the list view is refreshed once.
    let mut tx = app.db.begin().await?;
    let created = sqlx::query_as(
        "INSERT INTO expenses (id, user_id, category_id, subcategory_id, amount, date, description, source, status)
         SELECT t.id, $1, t.category, t.subcategory, t.amount, t.date, t.description, 'manual', 'confirmed'
         FROM unnest($2::uuid[], $3::uuid[], $4::uuid[], $5::numeric[], $6::date[], $7::text[])
           AS t(id, category, subcategory, amount, date, description)
         RETURNING id, category_id, subcategory_id, amount, date, description, source::text AS source,
           status::text AS status, created_at, updated_at",
    )
    .bind(user)
    .bind(rows.iter().map(|r| r.id).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.category).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.subcategory).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.amount).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.date).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.description.clone()).collect::<Vec<_>>())
    .fetch_all(&mut *tx)
    .await?;
    let links: Vec<(Uuid, Uuid)> = rows.iter().flat_map(|r| r.tags.iter().map(|t| (r.id, *t))).collect();
    sqlx::query("INSERT INTO expense_tags (expense_id, tag_id) SELECT * FROM unnest($1::uuid[], $2::uuid[])")
        .bind(links.iter().map(|l| l.0).collect::<Vec<_>>())
        .bind(links.iter().map(|l| l.1).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(created)
}

pub async fn create(State(app): State<App>, user: User, Body(mut b): Body) -> ApiResult {
    validate(&mut b, &dto())?;
    let Some(Value::Array(list)) = b.remove("expenses") else {
        return Err(ApiError::internal("expenses is not a list"));
    };
    // class-transformer returns the fields in the order in which the DTO declares them.
    let rows: Vec<Map<String, Value>> = list
        .into_iter()
        .map(|v| {
            let row = crate::http::into_object(Some(v));
            ROW_FIELDS.iter().filter_map(|k| Some(((*k).to_owned(), row.get(*k)?.clone()))).collect()
        })
        .collect();
    let field_of = |i: usize, key: &str| text(&rows[i], key).unwrap_or_default().to_owned();

    let names: Vec<String> = (0..rows.len()).map(|i| field_of(i, "categoryName")).collect();
    let found: Vec<Category> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM categories WHERE name = ANY($1) AND (user_id = $2 OR type = 'predefined') AND deleted_at IS NULL",
        categories::COLUMNS
    )))
    .bind(&names)
    .bind(user.id)
    .fetch_all(&app.db)
    .await?;
    let subs: Vec<Subcategory> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {} FROM subcategories WHERE category_id = ANY($1)",
        subcategories::COLUMNS
    )))
    .bind(found.iter().map(|c| c.id).collect::<Vec<_>>())
    .fetch_all(&app.db)
    .await?;
    let by_name: HashMap<&str, &Category> = found.iter().map(|c| (c.name.as_str(), c)).collect();
    let tags: Vec<(String, Uuid)> =
        sqlx::query_as("SELECT name, id FROM tags WHERE user_id = $1").bind(user.id).fetch_all(&app.db).await?;
    let tags: HashMap<String, Uuid> = tags.into_iter().map(|(n, id)| (n.to_lowercase(), id)).collect();

    // `new Date(text)` for every row first: an impossible date fails the whole request.
    let mut dates = Vec::new();
    let mut amounts = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        let at = js::parse_date(&field_of(i, "date")).ok_or_else(|| ApiError::internal("Invalid time value"))?;
        dates.push(at);
        // Rounded as the column stores it, so that the duplicate check agrees with the unique index.
        amounts.push(js::round2(decimal(row.get("amount").and_then(Value::as_f64).unwrap_or(f64::NAN))?));
    }
    let known: Vec<(Decimal, chrono::NaiveDate, Option<String>)> = sqlx::query_as(
        "SELECT amount, date, description FROM expenses
         WHERE user_id = $1 AND deleted_at IS NULL AND date = ANY($2) AND amount = ANY($3)",
    )
    .bind(user.id)
    .bind(dates.iter().map(|d| d.date_naive()).collect::<Vec<_>>())
    .bind(&amounts)
    .fetch_all(&app.db)
    .await?;
    // Descriptions match without case, as the unique index on lower(description) does.
    let key = |amount: Decimal, day: chrono::NaiveDate, description: &str| {
        format!("{}_{day}_{}", amount.normalize(), description.to_lowercase())
    };
    let mut known: HashSet<String> = known.iter().map(|(a, d, t)| key(*a, *d, t.as_deref().unwrap_or(""))).collect();

    let mut new = Vec::new();
    let mut duplicates = Vec::new();
    let mut failed = Vec::new();
    let mut unknown_tag = false;
    for (i, row) in rows.iter().enumerate() {
        let mut fail = |error: String| failed.push(json!({ "index": i, "expense": row, "error": error }));
        let (category_name, sub_name) = (field_of(i, "categoryName"), field_of(i, "subcategoryName"));
        let Some(category) = by_name.get(category_name.as_str()) else {
            fail(format!("Category '{category_name}' not found"));
            continue;
        };
        let Some(sub) = subs.iter().find(|s| s.category_id == category.id && s.name == sub_name) else {
            fail(format!("Subcategory '{sub_name}' not found under category '{category_name}'"));
            continue;
        };
        let wanted: Vec<&str> =
            row.get("tagNames").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).collect();
        let unknown = wanted.iter().find(|name| !tags.contains_key(&name.to_lowercase()));
        // In JavaScript an unknown empty name is falsy: the row passes this check
        // and then the insert of all rows fails.
        unknown_tag |= unknown.is_some_and(|name| name.is_empty());
        if let Some(name) = unknown.filter(|name| !name.is_empty()) {
            fail(format!("Tag '{name}' not found"));
            continue;
        }
        let mut tag_ids: Vec<Uuid> = Vec::new();
        for id in wanted.iter().filter_map(|name| tags.get(&name.to_lowercase())) {
            if !tag_ids.contains(id) {
                tag_ids.push(*id);
            }
        }
        let description = field_of(i, "description");
        // A repeat of a row earlier in this batch is a duplicate too, or the unique index fails the whole insert.
        if !known.insert(key(amounts[i], dates[i].date_naive(), &description)) {
            duplicates.push(json!({
                "index": i,
                "expense": row,
                "reason": "Duplicate expense: same amount, date, and description already exists",
            }));
            continue;
        }
        new.push(NewRow {
            index: i,
            id: Uuid::new_v4(),
            category: category.id,
            subcategory: sub.id,
            amount: amounts[i],
            date: dates[i].date_naive(),
            description,
            tags: tag_ids,
        });
    }

    let mut done = Vec::new();
    if !new.is_empty() {
        let saved = if unknown_tag {
            Err("Argument `tagId` is missing.".to_owned())
        } else {
            insert(&app, user.id, &new)
                .await
                .map_err(|e| e.as_database_error().map_or_else(|| e.to_string(), |d| d.message().to_owned()))
        };
        match saved {
            Ok(saved) => {
                for row in &new {
                    if let Some(raw) = saved.iter().find(|r| r.id == row.id) {
                        let category = found.iter().find(|c| c.id == raw.category_id);
                        let sub = subs.iter().find(|s| Some(s.id) == raw.subcategory_id);
                        done.push(raw.json(user.id, category, sub));
                    }
                }
            }
            Err(e) => {
                tracing::error!("Bulk insert failed: {e}");
                for row in &new {
                    failed.push(json!({ "index": row.index, "expense": rows[row.index], "error": e }));
                }
            }
        }
    }
    let summary = json!({
        "total": rows.len(),
        "created": done.len(),
        "duplicates": duplicates.len(),
        "failed": failed.len(),
    });
    created(json!({ "created": done, "duplicates": duplicates, "failed": failed, "summary": summary }))
}
