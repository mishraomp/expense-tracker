use axum::{
    Router,
    extract::{Path, Request, State},
    routing::{get, post, put},
};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::{Decimal, prelude::ToPrimitive};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use uuid::Uuid;

use super::drive;
use crate::{
    App,
    auth::User,
    error::{ApiError, ApiResult, ok},
    http::{self, UploadRules, UploadedFile, filled, read_upload, text},
    js,
    validate::{Field, field, validate},
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/attachments", post(upload))
        .route("/attachments/orphans", get(orphans))
        .route("/attachments/records/{type}/{id}/attachments", get(list_of_record))
        .route("/attachments/{id}", put(replace).delete(remove))
}

const MIME_TYPES: &[&str] = &[
    "application/pdf",
    "image/png",
    "image/jpeg",
    "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
];
/// How long a removed file stays in Google Drive.
const RETENTION_DAYS: u64 = 90;
/// The largest request that is read. The limit for one file is `ATTACHMENT_MAX_SIZE_BYTES`.
pub const MAX_READ: usize = 100 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Record {
    Expense,
    Income,
}

impl Record {
    pub fn parse(text: &str) -> Self {
        if text == "expense" { Self::Expense } else { Self::Income }
    }
    fn column(self) -> &'static str {
        match self {
            Self::Expense => "linked_expense_id",
            Self::Income => "linked_income_id",
        }
    }
    fn table(self) -> &'static str {
        match self {
            Self::Expense => "SELECT user_id, date, amount, category_id FROM expenses WHERE id = $1",
            Self::Income => "SELECT user_id, date, amount, NULL::uuid AS category_id FROM incomes WHERE id = $1",
        }
    }
}

#[derive(sqlx::FromRow)]
pub struct Attachment {
    pub id: Uuid,
    pub linked_expense_id: Option<Uuid>,
    pub linked_income_id: Option<Uuid>,
    pub mime_type: String,
    pub size_bytes: i32,
    pub original_filename: String,
    pub checksum: String,
    pub web_view_link: String,
    pub created_at: DateTime<Utc>,
    pub status: String,
    pub retention_expires_at: Option<DateTime<Utc>>,
    drive_record_type: String,
    drive_record_date: NaiveDate,
    drive_amount_minor_units: i64,
    drive_category_id: Option<Uuid>,
}

const COLUMNS: &str = "id, linked_expense_id, linked_income_id, mime_type, size_bytes, original_filename, checksum,
    web_view_link, created_at, status, retention_expires_at, drive_record_type, drive_record_date,
    drive_amount_minor_units, drive_category_id";

impl Attachment {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "filename": self.original_filename,
            "mimeType": self.mime_type,
            "sizeBytes": self.size_bytes,
            "webViewLink": self.web_view_link,
            "status": self.status,
            "createdAt": js::iso(self.created_at),
            "retentionExpiresAt": js::iso_opt(self.retention_expires_at),
        })
    }
}

/// The attachments of a record that are not removed.
pub async fn list(db: &PgPool, record: Record, id: Uuid) -> Result<Value, ApiError> {
    let rows: Vec<Attachment> = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "SELECT {COLUMNS} FROM attachments WHERE {} = $1 AND status = 'ACTIVE' ORDER BY created_at",
        record.column()
    )))
    .bind(id)
    .fetch_all(db)
    .await?;
    let item = |a: &Attachment| {
        json!({
            "id": a.id,
            "originalFilename": a.original_filename,
            "mimeType": a.mime_type,
            "sizeBytes": a.size_bytes,
            "webViewLink": a.web_view_link,
            "status": a.status,
            "createdAt": js::iso(a.created_at),
        })
    };
    Ok(rows.iter().map(item).collect())
}

async fn find(db: &PgPool, id: Uuid) -> Result<Attachment, ApiError> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM attachments WHERE id = $1")))
        .bind(id)
        .fetch_optional(db)
        .await?
        .ok_or_else(|| ApiError::not_found("Attachment not found"))
}

/// The record that owns an attachment, and the values that are stored with the file.
#[derive(sqlx::FromRow)]
struct Linked {
    user_id: Uuid,
    date: NaiveDate,
    amount: Decimal,
    category_id: Option<Uuid>,
}

async fn linked(db: &PgPool, record: Record, id: Uuid) -> Result<Option<Linked>, sqlx::Error> {
    sqlx::query_as(record.table()).bind(id).fetch_optional(db).await
}

/// Removed attachments count too.
pub async fn check_limit(db: &PgPool, record: Record, id: Uuid, max: i64) -> Result<(), ApiError> {
    let count: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "SELECT count(*) FROM attachments WHERE {} = $1",
        record.column()
    )))
    .bind(id)
    .fetch_one(db)
    .await?;
    if count >= max { Err(ApiError::bad_request("Maximum attachments reached")) } else { Ok(()) }
}

pub fn sha256_hex(data: &[u8]) -> String {
    hex::encode(Sha256::digest(data))
}

struct Meta<'a> {
    expense: Option<Uuid>,
    income: Option<Uuid>,
    user: Uuid,
    checksum: String,
    record_type: &'a str,
    date: NaiveDate,
    minor_units: i64,
    category: Option<Uuid>,
}

async fn store(app: &App, file: &UploadedFile, meta: Meta<'_>) -> Result<Attachment, ApiError> {
    let saved = drive::upload(app, meta.user, &file.name, &file.mime, &file.data).await?;
    let row = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO attachments (drive_file_id, linked_expense_id, linked_income_id, mime_type, size_bytes,
           original_filename, checksum, web_view_link, uploaded_by_user_id, drive_record_type, drive_record_date,
           drive_amount_minor_units, drive_category_id, status)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, 'ACTIVE') RETURNING {COLUMNS}"
    )))
    .bind(saved.id)
    .bind(meta.expense)
    .bind(meta.income)
    .bind(saved.mime)
    .bind(i32::try_from(saved.size).map_err(ApiError::internal)?)
    .bind(saved.name)
    .bind(meta.checksum)
    .bind(saved.link)
    .bind(meta.user)
    .bind(meta.record_type)
    .bind(meta.date)
    .bind(meta.minor_units)
    .bind(meta.category)
    .fetch_one(&app.db)
    .await?;
    Ok(row)
}

pub async fn attach(app: &App, record: Record, id: Uuid, file: &UploadedFile) -> Result<Attachment, ApiError> {
    let owner = linked(&app.db, record, id).await?.ok_or_else(|| ApiError::bad_request("Record not found"))?;
    check_limit(&app.db, record, id, app.cfg.attachment_max_per_record).await?;
    let (expense, income, record_type) = match record {
        Record::Expense => (Some(id), None, "EXPENSE"),
        Record::Income => (None, Some(id), "INCOME"),
    };
    let meta = Meta {
        expense,
        income,
        user: owner.user_id,
        checksum: sha256_hex(&file.data),
        record_type,
        date: owner.date,
        minor_units: (owner.amount * Decimal::ONE_HUNDRED).round().to_i64().unwrap_or_default(),
        category: owner.category_id,
    };
    let row = store(app, file, meta).await?;
    tracing::info!("Upload complete: {} ({} bytes) for {record:?}:{id}", row.id, file.data.len());
    Ok(row)
}

pub async fn replace_with(
    app: &App,
    id: Uuid,
    file: &UploadedFile,
    checksum: Option<&str>,
) -> Result<Attachment, ApiError> {
    let old = find(&app.db, id).await?;
    if old.status != "ACTIVE" {
        return Err(ApiError::bad_request("Cannot replace non-active attachment"));
    }
    let owner = match (old.linked_expense_id, old.linked_income_id) {
        (Some(e), _) => linked(&app.db, Record::Expense, e).await?,
        (_, Some(i)) => linked(&app.db, Record::Income, i).await?,
        _ => None,
    };
    let owner = owner.ok_or_else(|| ApiError::bad_request("Associated record not found"))?;
    let meta = Meta {
        expense: old.linked_expense_id,
        income: old.linked_income_id,
        user: owner.user_id,
        checksum: checksum.map_or_else(|| sha256_hex(&file.data), str::to_owned),
        record_type: &old.drive_record_type,
        date: old.drive_record_date,
        minor_units: old.drive_amount_minor_units,
        category: old.drive_category_id,
    };
    let new = store(app, file, meta).await?;
    retire(&app.db, id, Some(new.id)).await?;
    tracing::info!("Replace complete: {} replaces {id}", new.id);
    Ok(new)
}

/// Marks an attachment as removed. The file itself goes after the retention period.
async fn retire(db: &PgPool, id: Uuid, successor: Option<Uuid>) -> Result<Attachment, ApiError> {
    let expires = js::add_days(js::now(), RETENTION_DAYS).ok_or_else(|| ApiError::internal("date out of range"))?;
    let row = sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "UPDATE attachments SET status = 'REMOVED', retention_expires_at = $2,
           replaced_by_attachment_id = coalesce($3, replaced_by_attachment_id) WHERE id = $1 RETURNING {COLUMNS}"
    )))
    .bind(id)
    .bind(expires)
    .bind(successor)
    .fetch_one(db)
    .await?;
    Ok(row)
}

pub async fn remove_by_id(db: &PgPool, id: Uuid) -> Result<Attachment, ApiError> {
    if find(db, id).await?.status == "REMOVED" {
        return Err(ApiError::bad_request("Attachment already removed"));
    }
    retire(db, id, None).await
}

// ---------------------------------------------------------------- handlers

fn dto() -> Vec<Field> {
    vec![
        field("recordType").one_of(&["expense", "income"], ""),
        field("recordId").string("").length(1, 100),
        field("checksum").optional().string("").sha256(),
    ]
}

async fn one_file(app: &App, req: Request) -> Result<(UploadedFile, Map<String, Value>), ApiError> {
    let rules =
        UploadRules { field: "file", max_files: 1, max_bytes: MAX_READ, max_total: MAX_READ, accept: |_| Ok(()) };
    let mut upload = read_upload(req, rules).await?;
    let file = upload.files.pop().ok_or_else(|| ApiError::bad_request("File is required"))?;
    if file.data.len() > app.cfg.attachment_max_bytes {
        return Err(ApiError::bad_request("File exceeds size limit"));
    }
    if !MIME_TYPES.contains(&file.mime.as_str()) {
        return Err(ApiError::bad_request("Unsupported file type"));
    }
    Ok((file, upload.fields))
}

async fn upload(State(app): State<App>, _: User, req: Request) -> ApiResult {
    let (file, mut fields) = one_file(&app, req).await?;
    validate(&mut fields, &dto())?;
    let record = Record::parse(text(&fields, "recordType").unwrap_or_default());
    let id = http::uuid(text(&fields, "recordId").unwrap_or_default())?;
    ok(attach(&app, record, id, &file).await?.json())
}

async fn list_of_record(State(app): State<App>, _: User, Path((kind, id)): Path<(String, String)>) -> ApiResult {
    ok(list(&app.db, Record::parse(&kind), http::uuid(&id)?).await?)
}

async fn replace(State(app): State<App>, _: User, Path(id): Path<String>, req: Request) -> ApiResult {
    let (file, fields) = one_file(&app, req).await?;
    ok(replace_with(&app, http::uuid(&id)?, &file, filled(&fields, "checksum")).await?.json())
}

async fn remove(State(app): State<App>, _: User, Path(id): Path<String>) -> ApiResult {
    ok(remove_by_id(&app.db, http::uuid(&id)?).await?.json())
}

/// Google Drive access is per user, so the TypeScript backend lists no files here either.
async fn orphans(_: State<App>, _: User) -> ApiResult {
    ok(json!({ "success": true, "data": { "orphans": [], "count": 0 } }))
}
