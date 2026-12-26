use std::collections::HashSet;

use axum::{
    Router,
    extract::{Path, Request, State},
    http::StatusCode,
    routing::{get, post},
};
use chrono::{DateTime, Utc};
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use super::attachments::{MAX_READ, Record, attach, sha256_hex};
use crate::{
    App,
    auth::User,
    error::{ApiError, ApiResult, ok, reply},
    http::{self, UploadRules, UploadedFile, read_upload, text},
    js,
    validate::{Field, field, validate},
};

pub fn routes() -> Router<App> {
    Router::new().route("/attachments/bulk", post(start)).route("/attachments/bulk/{jobId}", get(status).patch(cancel))
}

#[derive(sqlx::FromRow)]
pub struct Job {
    pub id: Uuid,
    initiated_by_user_id: Uuid,
    pub total_files: i32,
    pub uploaded_count: i32,
    pub skipped_count: i32,
    pub duplicate_count: i32,
    pub error_count: i32,
    pub status: String,
    started_at: Option<DateTime<Utc>>,
    finished_at: Option<DateTime<Utc>>,
}

impl Job {
    fn json(&self) -> Value {
        json!({
            "id": self.id,
            "initiated_by_user_id": self.initiated_by_user_id,
            "total_files": self.total_files,
            "uploaded_count": self.uploaded_count,
            "skipped_count": self.skipped_count,
            "duplicate_count": self.duplicate_count,
            "error_count": self.error_count,
            "status": self.status,
            "started_at": js::iso_opt(self.started_at),
            "finished_at": js::iso_opt(self.finished_at),
        })
    }
}

pub struct BulkFile {
    pub file: UploadedFile,
    /// The record to attach the file to. A file without one is skipped.
    pub record: Option<String>,
}

pub async fn create_job(db: &PgPool, user: Uuid, files: usize) -> Result<Job, sqlx::Error> {
    sqlx::query_as(
        "INSERT INTO bulk_import_jobs (initiated_by_user_id, total_files, status, started_at)
         VALUES ($1, $2, 'running', now()) RETURNING *",
    )
    .bind(user)
    .bind(files as i32)
    .fetch_one(db)
    .await
}

/// Attaches the files one after the other and counts the results.
pub async fn process(app: &App, job: Uuid, kind: Record, files: Vec<BulkFile>) -> Result<(), ApiError> {
    let mut seen = HashSet::new();
    let (mut uploaded, mut duplicates, mut errors, mut skipped) = (0, 0, 0, 0);
    let mut left = files.len();
    if left == 0 {
        sqlx::query("UPDATE bulk_import_jobs SET status = 'completed' WHERE id = $1")
            .bind(job)
            .execute(&app.db)
            .await?;
    }
    for BulkFile { file, record } in files {
        left -= 1;
        if !seen.insert(sha256_hex(&file.data)) {
            duplicates += 1;
        } else if let Some(id) = record.filter(|r| !r.is_empty()) {
            let result = match http::uuid(&id) {
                Ok(id) => attach(app, kind, id, &file).await,
                Err(e) => Err(e),
            };
            match result {
                Ok(_) => uploaded += 1,
                Err(e) => {
                    errors += 1;
                    tracing::error!("Bulk job {job}: Error uploading file {}: {}", file.name, e.message());
                }
            }
        } else {
            skipped += 1;
        }
        sqlx::query(
            "UPDATE bulk_import_jobs SET uploaded_count = $2, duplicate_count = $3, error_count = $4,
               skipped_count = $5, status = CASE WHEN $6 THEN 'completed' ELSE status END WHERE id = $1",
        )
        .bind(job)
        .bind(uploaded)
        .bind(duplicates)
        .bind(errors)
        .bind(skipped)
        .bind(left == 0)
        .execute(&app.db)
        .await?;
    }
    tracing::info!(
        "Bulk job {job} completed: {uploaded} uploaded, {duplicates} duplicates, {errors} errors, {skipped} skipped"
    );
    Ok(())
}

pub async fn find_job(db: &PgPool, id: Uuid) -> Result<Option<Job>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM bulk_import_jobs WHERE id = $1").bind(id).fetch_optional(db).await
}

/// Cancels a job that has not ended. Another job is returned unchanged.
pub async fn cancel_job(db: &PgPool, id: Uuid) -> Result<Option<Job>, sqlx::Error> {
    sqlx::query("UPDATE bulk_import_jobs SET status = 'canceled' WHERE id = $1 AND status IN ('pending', 'running')")
        .bind(id)
        .execute(db)
        .await?;
    find_job(db, id).await
}

// ---------------------------------------------------------------- handlers

fn dto() -> Vec<Field> {
    vec![
        field("recordType").one_of(&["expense", "income"], ""),
        field("recordIds").optional().array("").each_string(""),
    ]
}

/// The user of every bulk job in the TypeScript backend. It is not a user ID, so PostgreSQL
/// refuses the job and the endpoint answers 500. Kept as is; see specs/rust-migration-plan.md.
const JOB_USER: &str = "system-user";

async fn start(State(app): State<App>, _: User, req: Request) -> ApiResult {
    let rules =
        UploadRules { field: "files", max_files: 50, max_bytes: MAX_READ, max_total: MAX_READ, accept: |_| Ok(()) };
    let mut upload = read_upload(req, rules).await?;
    validate(&mut upload.fields, &dto())?;
    if !upload.multipart {
        return Err(ApiError::internal("the request has no files"));
    }
    if upload.files.is_empty() {
        return Err(ApiError::bad_request("No files provided"));
    }
    let ids = upload.fields.get("recordIds").and_then(Value::as_array);
    if let Some(ids) = ids.filter(|ids| ids.len() != upload.files.len()) {
        return Err(ApiError::bad_request(format!(
            "recordIds length ({}) must match files count ({})",
            ids.len(),
            upload.files.len()
        )));
    }
    let record = |i: usize| ids.and_then(|ids| ids.get(i)?.as_str()).map(str::to_owned);
    let kind = Record::parse(text(&upload.fields, "recordType").unwrap_or_default());
    let files: Vec<BulkFile> =
        upload.files.into_iter().enumerate().map(|(i, file)| BulkFile { file, record: record(i) }).collect();
    let job = create_job(&app.db, http::uuid(JOB_USER)?, files.len()).await?;
    let answer = json!({ "jobId": job.id, "status": job.status, "totalFiles": files.len() });
    tokio::spawn(async move {
        if let Err(e) = process(&app, job.id, kind, files).await {
            tracing::error!("Bulk job {} failed: {}", job.id, e.message());
        }
    });
    Ok(reply(StatusCode::ACCEPTED, &json!({ "success": true, "data": answer })))
}

fn answer(id: &str, job: Option<Job>) -> ApiResult {
    let job = job.ok_or_else(|| ApiError::not_found(format!("Bulk job {id} not found")))?;
    ok(json!({ "success": true, "data": job.json() }))
}

async fn status(State(app): State<App>, _: User, Path(id): Path<String>) -> ApiResult {
    answer(&id, find_job(&app.db, http::uuid(&id)?).await?)
}

async fn cancel(State(app): State<App>, _: User, Path(id): Path<String>) -> ApiResult {
    answer(&id, cancel_job(&app.db, http::uuid(&id)?).await?)
}
