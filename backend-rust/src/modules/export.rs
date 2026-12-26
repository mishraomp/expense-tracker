use std::io::{Cursor, Write};

use axum::{Router, extract::State, http::header, response::IntoResponse, routing::get};
use chrono::NaiveDate;
use rust_decimal::Decimal;
use sqlx::PgPool;
use uuid::Uuid;
use zip::{ZipWriter, write::SimpleFileOptions};

use crate::{
    App,
    auth::User,
    budgets::{self, Budget},
    csv,
    error::{ApiError, ApiResult},
    js,
};

pub fn routes() -> Router<App> {
    Router::new().route("/export/full", get(full))
}

fn budget_cells(b: Option<&Budget>) -> [String; 2] {
    [
        b.map(|b| js::dec_str(b.amount)).unwrap_or_default(),
        b.and_then(|b| budgets::derive_period(b.start_date, b.end_date)).unwrap_or_default().to_owned(),
    ]
}

type CategoryRow = (Uuid, String, String, Option<String>, Option<String>);

async fn categories(db: &PgPool, user: Uuid) -> Result<String, ApiError> {
    let rows: Vec<CategoryRow> = sqlx::query_as(
        "SELECT id, name, type::text, color_code, icon FROM categories c
         WHERE (user_id = $1 OR type = 'predefined') AND deleted_at IS NULL ORDER BY c.type, name",
    )
    .bind(user)
    .fetch_all(db)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
    let active = budgets::active_batch(db, false, &ids, js::now().date_naive()).await?;
    let lines = rows.into_iter().map(|(id, name, kind, color, icon)| {
        let mut line = vec![name, kind, color.unwrap_or_default(), icon.unwrap_or_default()];
        line.extend(budget_cells(active.get(&id)));
        line
    });
    Ok(csv::write(&["name", "type", "color_code", "icon", "budget_amount", "budget_period"], lines))
}

async fn subcategories(db: &PgPool, user: Uuid) -> Result<String, ApiError> {
    let rows: Vec<(Uuid, String, String)> = sqlx::query_as(
        "SELECT s.id, c.name, s.name FROM subcategories s JOIN categories c ON c.id = s.category_id
         WHERE c.user_id = $1 OR c.type = 'predefined' ORDER BY c.name, s.name",
    )
    .bind(user)
    .fetch_all(db)
    .await?;
    let ids: Vec<Uuid> = rows.iter().map(|r| r.0).collect();
    let active = budgets::active_batch(db, true, &ids, js::now().date_naive()).await?;
    let lines = rows.into_iter().map(|(id, category, name)| {
        let mut line = vec![category, name];
        line.extend(budget_cells(active.get(&id)));
        line
    });
    Ok(csv::write(&["category", "name", "budget_amount", "budget_period"], lines))
}

#[derive(sqlx::FromRow)]
struct Row {
    date: NaiveDate,
    amount: Decimal,
    category: Option<String>,
    subcategory: Option<String>,
    description: Option<String>,
    status: String,
    source: String,
    merchant_name: Option<String>,
    tags: Option<String>,
}

async fn expenses(db: &PgPool, user: Uuid) -> Result<String, ApiError> {
    let rows: Vec<Row> = sqlx::query_as(
        "SELECT e.date, e.amount, c.name AS category, s.name AS subcategory, e.description, e.status::text AS status,
           e.source::text AS source, e.merchant_name,
           (SELECT string_agg(t.name, ';' ORDER BY et.ctid) FROM expense_tags et JOIN tags t ON t.id = et.tag_id
            WHERE et.expense_id = e.id) AS tags
         FROM (SELECT * FROM expenses WHERE user_id = $1 AND deleted_at IS NULL ORDER BY date) e
         LEFT JOIN categories c ON c.id = e.category_id LEFT JOIN subcategories s ON s.id = e.subcategory_id
         ORDER BY e.date",
    )
    .bind(user)
    .fetch_all(db)
    .await?;
    let headers =
        ["date", "amount", "category", "subcategory", "description", "status", "source", "merchant_name", "tags"];
    let lines = rows.into_iter().map(|r| {
        vec![
            r.date.to_string(),
            js::dec_str(r.amount),
            r.category.unwrap_or_default(),
            r.subcategory.unwrap_or_default(),
            r.description.unwrap_or_default(),
            r.status,
            r.source,
            r.merchant_name.unwrap_or_default(),
            r.tags.unwrap_or_default(),
        ]
    });
    Ok(csv::write(&headers, lines))
}

/// The three CSV files of a full export, in a ZIP archive.
pub async fn archive(db: &PgPool, user: Uuid) -> Result<Vec<u8>, ApiError> {
    let files = [
        ("categories.csv", categories(db, user).await?),
        ("expenses.csv", expenses(db, user).await?),
        ("subcategories.csv", subcategories(db, user).await?),
    ];
    let pack = || -> zip::result::ZipResult<Vec<u8>> {
        let mut zip = ZipWriter::new(Cursor::new(Vec::new()));
        for (name, text) in &files {
            zip.start_file(*name, SimpleFileOptions::default())?;
            zip.write_all(text.as_bytes())?;
        }
        Ok(zip.finish()?.into_inner())
    };
    pack().map_err(ApiError::internal)
}

async fn full(State(app): State<App>, user: User) -> ApiResult {
    let data = archive(&app.db, user.id).await?;
    let stamp = js::now().format("%Y-%m-%dT%H-%M-%S");
    let disposition = format!("attachment; filename=\"expense-tracker-export-{stamp}.zip\"");
    Ok(([(header::CONTENT_TYPE, "application/zip".to_owned()), (header::CONTENT_DISPOSITION, disposition)], data)
        .into_response())
}
