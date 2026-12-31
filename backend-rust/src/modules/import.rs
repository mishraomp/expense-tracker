use std::{
    collections::{HashMap, HashSet},
    io::{Cursor, Read},
};

use axum::{
    Router,
    extract::{Path, Request, State},
    http::StatusCode,
    routing::{get, post},
};
use calamine::{Data, DataRef, HeaderRow, Reader, Xlsx, XlsxError};
use chrono::{DateTime, NaiveDate, Utc};
use rust_decimal::Decimal;
use serde_json::{Value, json};
use sqlx::PgPool;
use uuid::Uuid;

use crate::{
    App,
    auth::User,
    budgets::{self, Owner},
    csv::{self, Table},
    error::{ApiError, ApiResult, ok, reply},
    http::{self, UploadRules, UploadedFile, decimal, extname, read_upload},
    js,
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/import/upload", post(upload))
        .route("/import/full", post(import_full))
        .route("/import/{sessionId}", get(session))
}

const BATCH: usize = 1000;
/// The most text that the CSV files of an archive, or the cells of a workbook, may have.
const MAX_TEXT: usize = 5 << 20;
/// The most data that a workbook may unpack to. Its XML is larger than the text in it.
const MAX_WORKBOOK: usize = 20 << 20;
/// `expenses.amount` is DECIMAL(10, 2).
const MAX_AMOUNT: Decimal = Decimal::from_parts(1_410_065_407, 2, 0, false, 2);

// ---------------------------------------------------------------- upload

fn table_file(name: &str) -> Result<(), ApiError> {
    match extname(name).to_lowercase().as_str() {
        ".csv" | ".xlsx" => Ok(()),
        _ => Err(ApiError::bad_request("Invalid file type. Only CSV and Excel files are allowed.")),
    }
}

fn zip_file(name: &str) -> Result<(), ApiError> {
    match extname(name).to_lowercase().as_str() {
        ".zip" => Ok(()),
        _ => Err(ApiError::bad_request("Invalid file type. Only ZIP files are allowed.")),
    }
}

/// Reads the uploaded file. It is kept in memory only.
async fn receive(req: Request, megabytes: usize, accept: fn(&str) -> Result<(), ApiError>) -> ApiResult<UploadedFile> {
    let max_bytes = megabytes << 20;
    // One more megabyte leaves room for the part headers.
    let rules = UploadRules { field: "file", max_files: 1, max_bytes, max_total: max_bytes + (1 << 20), accept };
    let mut upload = read_upload(req, rules).await?;
    upload.files.pop().ok_or_else(|| ApiError::bad_request("No file uploaded"))
}

#[derive(sqlx::FromRow)]
pub struct Session {
    pub id: Uuid,
    pub user_id: Uuid,
    file_name: String,
    file_type: String,
    total_rows: i32,
    successful_rows: i32,
    failed_rows: i32,
    error_details: Option<Value>,
    status: String,
    created_at: DateTime<Utc>,
    updated_at: DateTime<Utc>,
}

const COLUMNS: &str = "id, user_id, file_name, file_type::text AS file_type, total_rows, successful_rows, failed_rows,
    error_details, status::text AS status, created_at, updated_at";

impl Session {
    pub fn json(&self) -> Value {
        json!({
            "id": self.id,
            "userId": self.user_id,
            "fileName": self.file_name,
            "fileType": self.file_type,
            "totalRows": self.total_rows,
            "successfulRows": self.successful_rows,
            "failedRows": self.failed_rows,
            "errorDetails": self.error_details,
            "status": self.status,
            "createdAt": js::iso(self.created_at),
            "updatedAt": js::iso(self.updated_at),
        })
    }
}

pub async fn create_session(db: &PgPool, user: Uuid, name: &str, kind: &str) -> Result<Session, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!(
        "INSERT INTO import_sessions (user_id, file_name, file_type, status)
         VALUES ($1, $2, $3::file_type, 'processing') RETURNING {COLUMNS}"
    )))
    .bind(user)
    .bind(name)
    .bind(kind)
    .fetch_one(db)
    .await
}

pub async fn find_session(db: &PgPool, id: Uuid) -> Result<Option<Session>, sqlx::Error> {
    sqlx::query_as(sqlx::AssertSqlSafe(format!("SELECT {COLUMNS} FROM import_sessions WHERE id = $1")))
        .bind(id)
        .fetch_optional(db)
        .await
}

/// Ends an import that could not finish. Expenses of batches that were already stored count as successful.
async fn mark_failed(db: &PgPool, session: Uuid, total: usize) -> Result<(), sqlx::Error> {
    sqlx::query(
        "UPDATE import_sessions SET total_rows = $2, successful_rows = done.n, failed_rows = $2 - done.n,
           status = 'failed', updated_at = now()
         FROM (SELECT count(*)::int AS n FROM expenses WHERE import_session_id = $1) done WHERE id = $1",
    )
    .bind(session)
    .bind(total as i32)
    .execute(db)
    .await?;
    Ok(())
}

async fn upload(State(app): State<App>, user: User, req: Request) -> ApiResult {
    let file = receive(req, 10, table_file).await?;
    let kind = if extname(&file.name).eq_ignore_ascii_case(".csv") { "csv" } else { "xlsx" };
    let session = create_session(&app.db, user.id, &file.name, kind).await?;
    let table = tokio::task::spawn_blocking(move || match kind {
        "csv" => csv::parse(&file.data),
        _ => parse_workbook(&file.data),
    })
    .await
    .map_err(ApiError::internal)?;
    let table = match table {
        Ok(table) => table,
        Err(e) => {
            mark_failed(&app.db, session.id, 0).await?;
            return Err(ApiError::bad_request(format!("Failed to parse file: {e}")));
        }
    };
    let answer = session.json();
    tokio::spawn(async move {
        if let Err(e) = process(&app.db, session.id, user.id, &table).await {
            tracing::error!("Error processing import session {}: {}", session.id, e.message());
            if let Err(e) = mark_failed(&app.db, session.id, table.rows.len()).await {
                tracing::error!("Import session {} stays in processing: {e}", session.id);
            }
        }
    });
    Ok(reply(StatusCode::ACCEPTED, &answer))
}

async fn session(State(app): State<App>, user: User, Path(id): Path<String>) -> ApiResult {
    let session = find_session(&app.db, http::uuid(&id)?).await?;
    let session = session.ok_or_else(|| ApiError::bad_request("Import session not found"))?;
    if session.user_id != user.id {
        return Err(ApiError::bad_request("Unauthorized access to import session"));
    }
    ok(session.json())
}

// ---------------------------------------------------------------- workbooks

fn cell_text(cell: &Data) -> String {
    match cell {
        Data::Empty | Data::Error(_) => String::new(),
        Data::String(s) => js::trim(s).to_owned(),
        Data::Bool(b) => b.to_string(),
        Data::Int(n) => n.to_string(),
        Data::Float(n) => js::num_str(*n),
        Data::DateTime(d) => {
            let (y, m, d, ..) = d.to_ymd_hms_milli();
            format!("{y:04}-{m:02}-{d:02}")
        }
        Data::DateTimeIso(s) => js::parse_date(s).map(|d| d.date_naive().to_string()).unwrap_or_default(),
        other => js::trim(&other.to_string()).to_owned(),
    }
}

/// Unpacks all files of a workbook without keeping them, to know their real size.
/// The sizes in the ZIP headers can be wrong. Damaged files are left to `calamine` to report.
fn check_unpacked(archive: &mut zip::ZipArchive<Cursor<&[u8]>>) -> Result<(), String> {
    let mut buffer = vec![0; 64 << 10];
    let mut total = 0;
    for i in 0..archive.len() {
        let Ok(mut file) = archive.by_index(i) else { continue };
        while let Ok(n @ 1..) = file.read(&mut buffer) {
            total += n;
            if total > MAX_WORKBOOK {
                return Err(format!("The workbook is too large. The limit is {} MB unpacked.", MAX_WORKBOOK >> 20));
            }
        }
    }
    Ok(())
}

/// `calamine` makes a cell for each position up to the last one in use, and a copy of a text for each
/// cell that shows it. A small sheet can become very large in this way, so its size is checked first.
fn check_sheet(book: &mut Xlsx<Cursor<&[u8]>>) -> Result<(), String> {
    let Some(name) = book.sheet_names().into_iter().next() else { return Ok(()) };
    let Ok(mut cells) = book.worksheet_cells_reader(&name) else { return Ok(()) };
    let (mut rows, mut columns, mut text) = (0, 0, 0);
    while let Ok(Some(cell)) = cells.next_cell() {
        match cell.get_value() {
            DataRef::Empty => continue,
            DataRef::String(s) => text += s.len(),
            DataRef::SharedString(s) => text += s.len(),
            _ => {}
        }
        let (row, column) = cell.get_position();
        rows = rows.max(row as usize + 1);
        columns = columns.max(column as usize + 1);
        if text > MAX_TEXT {
            return Err(format!("The workbook is too large. The limit is {} MB of text.", MAX_TEXT >> 20));
        }
        // The header is not a row.
        csv::check_size(rows - 1, rows * columns)?;
    }
    Ok(())
}

/// The first sheet of a workbook. Row 1 is the header line.
pub fn parse_workbook(data: &[u8]) -> Result<Table, String> {
    match data {
        [] => return Err("No data".into()),
        [0xd0, 0xcf, 0x11, 0xe0, ..] => {
            return Err("You passed a legacy `.xls` file. Only `.xlsx` files are supported".into());
        }
        [b'P', b'K', 3, 4, ..] => {}
        _ => return Err("Doesn't look like an `.xlsx` file".into()),
    }
    let missing = |name: &str| format!("\"{name}\" file not found inside the `.xlsx` file");
    let mut archive =
        zip::ZipArchive::new(Cursor::new(data)).map_err(|_| "Couldn't unzip `.xlsx` file contents".to_owned())?;
    for name in ["xl/_rels/workbook.xml.rels", "xl/workbook.xml"] {
        if archive.index_for_name(name).is_none() {
            return Err(missing(name));
        }
    }
    check_unpacked(&mut archive)?;
    let explain = |e: XlsxError| match e {
        XlsxError::FileNotFound(name) => missing(&name),
        e => e.to_string(),
    };
    let mut book = Xlsx::new(Cursor::new(data)).map_err(explain)?;
    check_sheet(&mut book)?;
    let sheet = book.with_header_row(HeaderRow::Row(0)).worksheet_range_at(0);
    let sheet = sheet.ok_or("Sheet number out of bounds: 1. Available sheets count: 0")?.map_err(explain)?;
    let mut rows: Vec<Vec<String>> = sheet.rows().map(|r| r.iter().map(cell_text).collect()).collect();
    while rows.last().is_some_and(|r| r.iter().all(String::is_empty)) {
        rows.pop();
    }
    if rows.is_empty() {
        return Ok(Table::default());
    }
    let mut headers: Vec<String> = rows.remove(0).iter().map(|h| h.to_lowercase()).collect();
    // The first of two columns with one name wins here; `Table` prefers the last.
    for i in 1..headers.len() {
        if headers[..i].contains(&headers[i]) {
            headers[i].clear();
        }
    }
    Ok(Table { headers, rows })
}

// ---------------------------------------------------------------- rows

struct NewExpense {
    category: Uuid,
    subcategory: Uuid,
    amount: Decimal,
    date: DateTime<Utc>,
    description: String,
    status: String,
    merchant: Option<String>,
    tags: Vec<Uuid>,
}

pub fn split_tags(text: &str) -> Vec<&str> {
    text.split(';').map(js::trim).filter(|t| !t.is_empty()).collect()
}

/// The amount of a cell, or NaN unless the whole text is a number: `parseFloat` would read `1,234.56` as 1.
fn amount_of(text: &str) -> f64 {
    let text = js::trim(text);
    let plain = text.bytes().all(|b| b.is_ascii_digit() || matches!(b, b'.' | b'+' | b'-' | b'e' | b'E'));
    if plain && text.parse::<f64>().is_ok() { js::parse_float(text) } else { f64::NAN }
}

fn month_of(word: &str) -> Option<u32> {
    let key = word.get(..3)?.to_ascii_lowercase();
    ["jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec"]
        .iter()
        .position(|m| *m == key)
        .map(|i| i as u32 + 1)
}

/// Whether the date part of a text names a day that exists. `js::ymd` rolls `2026-02-30` over into March,
/// so the numeric and month-name forms are checked here. Other forms are left to `js::parse_date`.
fn day_exists(date: &str) -> bool {
    // Extended years such as `+002026-…` are not checked.
    if date.starts_with(['+', '-']) {
        return true;
    }
    let words: Vec<&str> = date.split(['/', '-', ' ', ',', '.']).filter(|w| !w.is_empty()).collect();
    let numbers: Vec<&str> = words.iter().copied().filter(|w| w.bytes().all(|b| b.is_ascii_digit())).collect();
    let month = words.iter().find_map(|w| month_of(w).filter(|_| w.bytes().all(|b| b.is_ascii_alphabetic())));
    let num = |s: &str| s.parse::<u32>().ok();
    // Two-digit years map as `js::full_year` does.
    let year = |s: &str| {
        let n = num(s)?;
        Some(match s.len() {
            1 | 2 if n < 50 => 2000 + n,
            1 | 2 => 1900 + n,
            _ => n,
        })
    };
    let exists = |y: Option<u32>, m: Option<u32>, d: Option<u32>| match (y, m, d) {
        (Some(y), Some(m), Some(d)) => i32::try_from(y).ok().and_then(|y| NaiveDate::from_ymd_opt(y, m, d)).is_some(),
        _ => false,
    };
    match (month, numbers.as_slice()) {
        (Some(m), [d, y]) if d.len() <= 2 => exists(year(y), Some(m), num(d)),
        (None, [y, m, d]) if y.len() >= 3 => exists(num(y), num(m), num(d)),
        (None, [m, d, y]) => exists(year(y), num(m), num(d)),
        (None, [y, _]) if y.len() >= 3 => true,
        (None, [m, d]) => exists(Some(2001), num(m), num(d)),
        _ => true,
    }
}

/// MM/DD/YYYY, YYYY-MM-DD, or anything else that JavaScript accepts as a date. A day that does not exist is refused.
pub fn row_date(text: &str) -> Option<DateTime<Utc>> {
    // The date part ends where the time starts, as in `js::parse_legacy`.
    let end = text.find(':').map_or(text.len(), |c| text[..c].rfind([' ', 'T']).unwrap_or(0));
    if !day_exists(&text[..end]) {
        return None;
    }
    let numbers = |sep: char, widths: [std::ops::RangeInclusive<usize>; 3]| -> Option<[i64; 3]> {
        let parts: Vec<&str> = text.split(sep).collect();
        let [a, b, c] = parts[..] else { return None };
        let digits = |s: &str, w: &std::ops::RangeInclusive<usize>| {
            (w.contains(&s.len()) && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse().ok()).flatten()
        };
        Some([digits(a, &widths[0])?, digits(b, &widths[1])?, digits(c, &widths[2])?])
    };
    let ymd = if let Some([m, d, y]) = numbers('/', [1..=2, 1..=2, 4..=4]) {
        Some((y, m, d))
    } else {
        numbers('-', [4..=4, 1..=2, 1..=2]).map(|[y, m, d]| (y, m, d))
    };
    match ymd {
        Some((y, m, d)) => js::ymd(js::date_year(y), m, d).map(js::midnight),
        None => js::parse_date(text),
    }
}

/// The expense of a row, or everything that is wrong with it.
async fn check_row(
    db: &PgPool,
    user: Uuid,
    tags: &[(Uuid, String)],
    cell: impl Fn(&str) -> String,
) -> Result<Result<NewExpense, Vec<String>>, ApiError> {
    let mut errors = Vec::new();
    let amount = amount_of(&cell("amount"));
    // The value that the database would store. A number that is not a `Decimal` is too large for it.
    let stored = js::decimal_from_f64(amount).map(js::round2);
    if amount.is_nan() || amount <= 0.0 || stored.is_some_and(|d| d.is_zero()) {
        errors.push("Amount must be a positive number".to_owned());
    } else if stored.is_none_or(|d| d > MAX_AMOUNT) {
        errors.push(format!("Amount must not be greater than {MAX_AMOUNT}"));
    }
    let date = row_date(&cell("date"));
    if date.is_none() {
        errors.push("Invalid date format (expected MM/DD/YYYY or YYYY-MM-DD)".to_owned());
    }
    let category_name = cell("category");
    let mut category: Option<Uuid> = None;
    if category_name.is_empty() {
        errors.push("Category is required".to_owned());
    } else {
        category = sqlx::query_scalar(
            "SELECT id FROM categories WHERE name ILIKE $1 AND (type = 'predefined' OR user_id = $2) AND deleted_at IS NULL LIMIT 1",
        )
        .bind(&category_name)
        .bind(user)
        .fetch_optional(db)
        .await?;
        if category.is_none() {
            errors.push(format!("Category \"{category_name}\" not found"));
        }
    }
    let subcategory_name = cell("subcategory");
    let subcategory_name = js::trim(&subcategory_name);
    let mut subcategory: Option<Uuid> = None;
    if subcategory_name.is_empty() {
        errors.push("Subcategory is required".to_owned());
    } else if let Some(category) = category {
        subcategory =
            sqlx::query_scalar("SELECT id FROM subcategories WHERE category_id = $1 AND name ILIKE $2 LIMIT 1")
                .bind(category)
                .bind(subcategory_name)
                .fetch_optional(db)
                .await?;
        if subcategory.is_none() {
            errors.push(format!("Subcategory \"{subcategory_name}\" not found under \"{category_name}\""));
        }
    }
    let description = js::trim(&cell("description")).to_owned();
    if description.is_empty() {
        errors.push("Description is required".to_owned());
    }
    let wanted = cell("tags");
    let wanted = split_tags(&wanted);
    let mut tag_ids = Vec::new();
    if wanted.is_empty() {
        errors.push("At least one tag is required".to_owned());
    }
    for name in wanted {
        match tags.iter().find(|(_, t)| t.to_lowercase() == name.to_lowercase()) {
            Some((id, _)) if tag_ids.contains(id) => {}
            Some((id, _)) => tag_ids.push(*id),
            None => errors.push(format!("Tag \"{name}\" not found")),
        }
    }
    match (category, subcategory, date) {
        (Some(category), Some(subcategory), Some(date)) if errors.is_empty() => Ok(Ok(NewExpense {
            category,
            subcategory,
            amount: decimal(amount)?,
            date,
            description,
            status: "confirmed".into(),
            merchant: None,
            tags: tag_ids,
        })),
        _ => Ok(Err(errors)),
    }
}

/// Inserts expenses with their tags in one transaction: the database checks at commit that each
/// expense has a tag. With an import session, rows that already exist are skipped.
/// Returns the number of new expenses.
async fn insert(db: &PgPool, user: Uuid, session: Option<Uuid>, rows: &[NewExpense]) -> Result<usize, sqlx::Error> {
    let ids: Vec<Uuid> = rows.iter().map(|_| Uuid::new_v4()).collect();
    let conflict = if session.is_some() { "ON CONFLICT DO NOTHING" } else { "" };
    let mut tx = db.begin().await?;
    let inserted: Vec<Uuid> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
        "INSERT INTO expenses (id, user_id, category_id, subcategory_id, amount, date, description, source, status,
           import_session_id, merchant_name)
         SELECT t.id, $1, t.category, t.subcategory, t.amount, t.date, t.description,
           (CASE WHEN $2::uuid IS NULL THEN 'manual' ELSE 'imported' END)::expense_source, t.status::expense_status,
           $2, t.merchant
         FROM unnest($3::uuid[], $4::uuid[], $5::uuid[], $6::numeric[], $7::date[], $8::text[], $9::text[], $10::text[])
           AS t(id, category, subcategory, amount, date, description, status, merchant)
         {conflict} RETURNING id"
    )))
    .bind(user)
    .bind(session)
    .bind(&ids)
    .bind(rows.iter().map(|r| r.category).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.subcategory).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.amount).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.date.date_naive()).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.description.as_str()).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.status.as_str()).collect::<Vec<_>>())
    .bind(rows.iter().map(|r| r.merchant.as_deref()).collect::<Vec<_>>())
    .fetch_all(&mut *tx)
    .await?;
    let inserted: HashSet<Uuid> = inserted.into_iter().collect();
    let links: Vec<(Uuid, Uuid)> = ids
        .iter()
        .zip(rows)
        .filter(|(id, _)| inserted.contains(id))
        .flat_map(|(id, r)| r.tags.iter().map(|t| (*id, *t)))
        .collect();
    sqlx::query("INSERT INTO expense_tags (expense_id, tag_id) SELECT * FROM unnest($1::uuid[], $2::uuid[])")
        .bind(links.iter().map(|l| l.0).collect::<Vec<_>>())
        .bind(links.iter().map(|l| l.1).collect::<Vec<_>>())
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(inserted.len())
}

async fn tags_of(db: &PgPool, user: Uuid) -> Result<Vec<(Uuid, String)>, sqlx::Error> {
    sqlx::query_as("SELECT id, name FROM tags WHERE user_id = $1").bind(user).fetch_all(db).await
}

/// Checks and stores all rows, then writes the result to the session.
pub async fn process(db: &PgPool, session: Uuid, user: Uuid, table: &Table) -> Result<(), ApiError> {
    let total = table.rows.len();
    tracing::info!("Processing import session {session} with {total} rows");
    let tags = tags_of(db, user).await?;
    let mut valid = Vec::new();
    let mut errors = Vec::new();
    for i in 0..total {
        match check_row(db, user, &tags, |name| table.get(i, name).to_owned()).await? {
            Ok(row) => valid.push(row),
            // Row 1 is the header line.
            Err(list) => errors.push(json!({ "row": i + 2, "errors": list })),
        }
    }
    let mut successful = 0;
    for batch in valid.chunks(BATCH) {
        successful += insert(db, user, Some(session), batch).await?;
    }
    let failed = errors.len();
    sqlx::query(
        "UPDATE import_sessions SET total_rows = $2, successful_rows = $3, failed_rows = $4, error_details = $5,
           status = $6::import_status, updated_at = now() WHERE id = $1",
    )
    .bind(session)
    .bind(total as i32)
    .bind(successful as i32)
    .bind(failed as i32)
    .bind((failed > 0).then_some(Value::Array(errors)))
    .bind(if failed == total { "failed" } else { "completed" })
    .execute(db)
    .await?;
    tracing::info!("Import session {session} completed: {successful} successful, {failed} failed");
    Ok(())
}

// ---------------------------------------------------------------- full import

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Summary {
    pub categories_created: usize,
    pub categories_updated: usize,
    pub subcategories_upserted: usize,
    pub expenses_created: usize,
    /// Rows without a subcategory, description or tag.
    pub expenses_skipped: usize,
}

impl Summary {
    fn json(&self) -> Value {
        json!({
            "categoriesCreated": self.categories_created,
            "categoriesUpdated": self.categories_updated,
            "subcategoriesUpserted": self.subcategories_upserted,
            "expensesCreated": self.expenses_created,
            "expensesSkipped": self.expenses_skipped,
        })
    }
}

async fn import_full(State(app): State<App>, user: User, req: Request) -> ApiResult {
    let file = receive(req, 50, zip_file).await?;
    let summary = import_archive(&app.db, user.id, &file.data).await?;
    Ok(reply(StatusCode::ACCEPTED, &summary.json()))
}

/// The CSV files of an archive that are present and not empty.
fn unpack(data: &[u8]) -> Result<[Option<Table>; 3], ApiError> {
    let mut zip = zip::ZipArchive::new(Cursor::new(data)).map_err(ApiError::internal)?;
    let names: Vec<String> = (0..zip.len()).filter_map(|i| Some(zip.name_for_index(i)?.ok()?.into_owned())).collect();
    let mut left = MAX_TEXT;
    let mut read = |wanted: &str| -> Result<Option<Table>, ApiError> {
        let Some(name) = names.iter().find(|n| n.eq_ignore_ascii_case(wanted)) else { return Ok(None) };
        let mut text = Vec::new();
        // A small archive can unpack to more than the memory holds, so this stops one byte after the limit.
        let file = zip.by_name(name).map_err(ApiError::internal)?;
        file.take(left as u64 + 1).read_to_end(&mut text).map_err(ApiError::internal)?;
        left = left.checked_sub(text.len()).ok_or_else(|| {
            ApiError::bad_request(format!("The archive is too large. The limit is {} MB unpacked.", MAX_TEXT >> 20))
        })?;
        if text.is_empty() {
            return Ok(None);
        }
        csv::parse(&text).map(Some).map_err(|e| ApiError::bad_request(format!("{name}: {e}")))
    };
    Ok([read("categories.csv")?, read("subcategories.csv")?, read("expenses.csv")?])
}

struct Pending {
    key: String,
    owner: Option<Uuid>,
    name: String,
    color: Option<String>,
    icon: Option<String>,
    budget: Option<(Decimal, String)>,
}

/// Adds an entry, or replaces the one with the same key: the last row wins but keeps the first position.
fn put(list: &mut Vec<Pending>, entry: Pending) {
    match list.iter_mut().find(|p| p.key == entry.key) {
        Some(old) => *old = entry,
        None => list.push(entry),
    }
}

fn some(text: &str) -> Option<String> {
    (!text.is_empty()).then(|| text.to_owned())
}

fn budget_of(table: &Table, row: usize) -> Result<Option<(Decimal, String)>, ApiError> {
    let text = table.get(row, "budget_amount");
    if text.is_empty() {
        return Ok(None);
    }
    let amount = js::decimal_from_text(text)
        .ok_or_else(|| ApiError::internal(format!("[DecimalError] Invalid argument: {text}")))?;
    Ok(Some((amount, table.get(row, "budget_period").to_owned())))
}

async fn save_budget(db: &PgPool, owner: Owner, user: Uuid, budget: &(Decimal, String)) -> Result<(), sqlx::Error> {
    let (start, end) = budgets::date_range(Some(&budget.1), None, None, js::now());
    budgets::upsert(db, owner, Some(user), budget.0, start, end).await
}

async fn import_categories(db: &PgPool, user: Uuid, t: &Table, summary: &mut Summary) -> Result<(), ApiError> {
    let known: Vec<(String, Uuid)> =
        sqlx::query_as("SELECT name, id FROM categories WHERE user_id = $1 AND type = 'custom'")
            .bind(user)
            .fetch_all(db)
            .await?;
    let mut ids: HashMap<String, Uuid> = known.into_iter().map(|(n, id)| (n.to_lowercase(), id)).collect();
    let mut pending = Vec::new();
    for i in 0..t.rows.len() {
        let name = js::trim(t.get(i, "name")).to_owned();
        // Predefined categories are shared and seeded.
        if name.is_empty() || !matches!(t.get(i, "type").to_lowercase().as_str(), "" | "custom") {
            continue;
        }
        let entry = Pending {
            key: name.to_lowercase(),
            owner: None,
            name,
            color: some(t.get(i, "color_code")),
            icon: some(t.get(i, "icon")),
            budget: budget_of(t, i)?,
        };
        put(&mut pending, entry);
    }
    let (updates, creates): (Vec<_>, Vec<_>) = pending.iter().partition(|p| ids.contains_key(&p.key));
    let mut tx = db.begin().await?;
    for p in &creates {
        let id = sqlx::query_scalar(
            "INSERT INTO categories (name, type, user_id, color_code, icon) VALUES ($1, 'custom', $2, $3, $4) RETURNING id",
        )
        .bind(&p.name)
        .bind(user)
        .bind(&p.color)
        .bind(&p.icon)
        .fetch_one(&mut *tx)
        .await?;
        ids.insert(p.key.clone(), id);
    }
    tx.commit().await?;
    let mut tx = db.begin().await?;
    for p in &updates {
        sqlx::query("UPDATE categories SET name = $2, color_code = $3, icon = $4, updated_at = now() WHERE id = $1")
            .bind(ids[&p.key])
            .bind(&p.name)
            .bind(&p.color)
            .bind(&p.icon)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    summary.categories_created = creates.len();
    summary.categories_updated = updates.len();
    for p in &pending {
        if let Some(budget) = &p.budget {
            save_budget(db, Owner::Category(ids[&p.key]), user, budget).await?;
        }
    }
    Ok(())
}

type SubcategoryIds = HashMap<(Uuid, String), Uuid>;

async fn import_subcategories(
    db: &PgPool,
    user: Uuid,
    t: &Table,
    categories: &HashMap<String, Uuid>,
    ids: &mut SubcategoryIds,
    summary: &mut Summary,
) -> Result<(), ApiError> {
    let mut pending = Vec::new();
    for i in 0..t.rows.len() {
        let name = js::trim(t.get(i, "name")).to_owned();
        let Some(category) = categories.get(&js::trim(t.get(i, "category")).to_lowercase()) else { continue };
        if name.is_empty() {
            continue;
        }
        let entry = Pending {
            key: format!("{category}|{}", name.to_lowercase()),
            owner: Some(*category),
            name,
            color: None,
            icon: None,
            budget: budget_of(t, i)?,
        };
        put(&mut pending, entry);
    }
    let key = |p: &Pending| (p.owner.unwrap_or_default(), p.name.to_lowercase());
    let (updates, creates): (Vec<_>, Vec<_>) = pending.iter().partition(|p| ids.contains_key(&key(p)));
    let mut tx = db.begin().await?;
    for p in &creates {
        let id = sqlx::query_scalar("INSERT INTO subcategories (name, category_id) VALUES ($1, $2) RETURNING id")
            .bind(&p.name)
            .bind(p.owner)
            .fetch_one(&mut *tx)
            .await?;
        ids.insert(key(p), id);
    }
    tx.commit().await?;
    let mut tx = db.begin().await?;
    for p in &updates {
        sqlx::query("UPDATE subcategories SET name = $2, updated_at = now() WHERE id = $1")
            .bind(ids[&key(p)])
            .bind(&p.name)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    summary.subcategories_upserted = pending.len();
    for p in &pending {
        if let Some(budget) = &p.budget {
            save_budget(db, Owner::Subcategory(ids[&key(p)]), user, budget).await?;
        }
    }
    Ok(())
}

async fn import_expenses(
    db: &PgPool,
    user: Uuid,
    t: &Table,
    categories: &HashMap<String, Uuid>,
    subcategories: &SubcategoryIds,
    summary: &mut Summary,
) -> Result<(), ApiError> {
    // Deleted expenses count as duplicates too.
    let known: Vec<(Decimal, chrono::NaiveDate, Option<String>)> =
        sqlx::query_as("SELECT amount, date, description FROM expenses WHERE user_id = $1")
            .bind(user)
            .fetch_all(db)
            .await?;
    let key = |amount: f64, at: DateTime<Utc>, text: Option<String>| (amount.to_bits(), at.timestamp_millis(), text);
    let mut seen: HashSet<_> = known.into_iter().map(|(a, d, t)| key(js::to_f64(a), js::midnight(d), t)).collect();
    let mut tags: HashMap<String, Uuid> =
        tags_of(db, user).await?.into_iter().map(|(id, name)| (name.to_lowercase(), id)).collect();
    let mut new = Vec::new();
    for i in 0..t.rows.len() {
        let cell = |name: &str| js::trim(t.get(i, name)).to_owned();
        let amount = amount_of(t.get(i, "amount"));
        let Some(date) = row_date(t.get(i, "date")).filter(|_| !amount.is_nan() && amount != 0.0) else { continue };
        let Some(category) = categories.get(&cell("category").to_lowercase()) else { continue };
        let description = cell("description");
        if !seen.insert(key(amount, date, Some(description.clone()))) {
            continue;
        }
        let subcategory = subcategories.get(&(*category, cell("subcategory").to_lowercase()));
        let names = split_tags(t.get(i, "tags"));
        let Some(subcategory) = subcategory.filter(|_| !description.is_empty() && !names.is_empty()) else {
            summary.expenses_skipped += 1;
            continue;
        };
        let mut tag_ids = Vec::new();
        for name in names {
            let id = match tags.get(&name.to_lowercase()) {
                Some(id) => *id,
                None => {
                    let id = sqlx::query_scalar("INSERT INTO tags (user_id, name) VALUES ($1, $2) RETURNING id")
                        .bind(user)
                        .bind(name)
                        .fetch_one(db)
                        .await?;
                    tags.insert(name.to_lowercase(), id);
                    id
                }
            };
            if !tag_ids.contains(&id) {
                tag_ids.push(id);
            }
        }
        new.push(NewExpense {
            category: *category,
            subcategory: *subcategory,
            amount: decimal(amount)?,
            date,
            description,
            status: some(t.get(i, "status")).unwrap_or_else(|| "confirmed".into()),
            merchant: some(t.get(i, "merchant_name")),
            tags: tag_ids,
        });
    }
    for batch in new.chunks(BATCH) {
        summary.expenses_created += insert(db, user, None, batch).await?;
    }
    Ok(())
}

/// Restores an archive that the full export made.
pub async fn import_archive(db: &PgPool, user: Uuid, data: &[u8]) -> Result<Summary, ApiError> {
    let [category_rows, subcategory_rows, expense_rows] = unpack(data)?;
    let mut summary = Summary::default();
    if let Some(t) = &category_rows {
        import_categories(db, user, t, &mut summary).await?;
    }
    if subcategory_rows.is_none() && expense_rows.is_none() {
        return Ok(summary);
    }
    // Deleted categories are matched too.
    let categories: Vec<(String, Uuid)> =
        sqlx::query_as("SELECT name, id FROM categories WHERE user_id = $1 OR type = 'predefined'")
            .bind(user)
            .fetch_all(db)
            .await?;
    let mut categories: HashMap<String, Uuid> = categories.into_iter().map(|(n, id)| (n.to_lowercase(), id)).collect();
    categories.remove("");
    let subs: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
        "SELECT s.category_id, s.name, s.id FROM subcategories s JOIN categories c ON c.id = s.category_id
         WHERE c.user_id = $1 OR c.type = 'predefined'",
    )
    .bind(user)
    .fetch_all(db)
    .await?;
    let mut subcategories: SubcategoryIds = subs.into_iter().map(|(c, n, id)| ((c, n.to_lowercase()), id)).collect();
    if let Some(t) = &subcategory_rows {
        import_subcategories(db, user, t, &categories, &mut subcategories, &mut summary).await?;
    }
    if let Some(t) = &expense_rows {
        import_expenses(db, user, t, &categories, &subcategories, &mut summary).await?;
    }
    Ok(summary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn row_dates() {
        let day = |s: &str| row_date(s).map(|d| d.date_naive().to_string());
        assert_eq!(day("1/2/2026").as_deref(), Some("2026-01-02"));
        assert_eq!(day("2026-1-2").as_deref(), Some("2026-01-02"));
        assert_eq!(day("March 5 2026").as_deref(), Some("2026-03-05"));
        assert_eq!(day("2024-02-29").as_deref(), Some("2024-02-29"));
        assert_eq!(day("12/31/2026 10:30").as_deref(), Some("2026-12-31"));
        assert_eq!(day("nope"), None);
        assert_eq!(day(""), None);
    }

    #[test]
    fn days_that_do_not_exist_are_refused() {
        let day = |s: &str| row_date(s).map(|d| d.date_naive().to_string());
        for text in [
            "2026-02-31",
            "2025-02-30",
            "2025-02-29",
            "2026-02-30T10:00",
            "2026-02-30 10:00:00",
            "25/12/2025",
            "13/1/2026",
            "2/30/2026",
            "Feb 30, 2026",
            "30 Feb 2026",
            "2026/02/30",
            "26/1/2",
        ] {
            assert_eq!(day(text), None, "{text}");
        }
    }

    #[test]
    fn amounts_must_be_wholly_numbers() {
        assert_eq!(amount_of(" 12.5 "), 12.5);
        assert_eq!(amount_of("1e3"), 1000.0);
        assert_eq!(amount_of("5."), 5.0);
        assert!(amount_of("1,234.56").is_nan());
        assert!(amount_of("12abc").is_nan());
        assert!(amount_of("1.2.3").is_nan());
        assert!(amount_of("").is_nan());
    }

    #[test]
    fn tags_are_split_and_trimmed() {
        assert_eq!(split_tags(" a; ;b;"), ["a", "b"]);
    }

    #[test]
    fn a_file_that_is_no_workbook_is_refused() {
        assert_eq!(parse_workbook(b"").err().as_deref(), Some("No data"));
        assert_eq!(parse_workbook(b"a,b").err().as_deref(), Some("Doesn't look like an `.xlsx` file"));
    }
}
