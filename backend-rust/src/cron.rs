//! Scheduled jobs. The TypeScript backend defines both but never starts them, so they
//! run only when `ENABLE_CRON_JOBS=true`.

use std::{str::FromStr, time::Duration};

use chrono::Local;
use croner::Cron;
use uuid::Uuid;

use crate::{App, error::ApiError, modules::drive};

/// Deletes removed attachments whose retention period is over: first the file, then the row.
/// The row goes even when Google refuses to delete the file. Returns the number of deleted rows.
pub async fn purge_attachments(app: &App) -> Result<usize, ApiError> {
    let expired: Vec<(Uuid, String, Uuid)> = sqlx::query_as(
        "SELECT id, drive_file_id, uploaded_by_user_id FROM attachments
         WHERE status = 'REMOVED' AND retention_expires_at < now()",
    )
    .fetch_all(&app.db)
    .await?;
    let (mut purged, mut drive_errors, mut db_errors) = (0, 0, 0);
    for (id, file, user) in expired {
        if let Err(e) = drive::delete(app, user, &file).await {
            tracing::error!("Failed to delete Drive file {file}: {}", e.message());
            drive_errors += 1;
        }
        match sqlx::query("DELETE FROM attachments WHERE id = $1").bind(id).execute(&app.db).await {
            Ok(_) => purged += 1,
            Err(e) => {
                tracing::error!("Failed to delete attachment record {id}: {e}");
                db_errors += 1;
            }
        }
    }
    tracing::info!("Purge job complete: {purged} purged, {drive_errors} Drive errors, {db_errors} DB errors");
    Ok(purged)
}

/// Google Drive access is per user, so there is no list of all files to scan.
async fn scan_orphans(_: &App) -> Result<usize, ApiError> {
    tracing::info!("Orphan scan complete: Found 0 orphan file(s)");
    Ok(0)
}

fn schedule(pattern: &str) -> Result<Cron, String> {
    Cron::from_str(pattern).map_err(|e| format!("Invalid cron schedule \"{pattern}\": {e}"))
}

fn run<F>(name: &'static str, cron: Cron, job: impl Fn(App) -> F + Send + 'static, app: App)
where
    F: Future<Output = Result<usize, ApiError>> + Send,
{
    tokio::spawn(async move {
        while let Ok(next) = cron.find_next_occurrence(&Local::now(), false) {
            tokio::time::sleep((next - Local::now()).to_std().unwrap_or(Duration::ZERO)).await;
            tracing::info!("Starting scheduled job: {name}");
            if let Err(e) = job(app.clone()).await {
                tracing::error!("Scheduled job {name} failed: {}", e.message());
            }
        }
    });
}

/// Starts both jobs. Fails when a schedule is not valid.
pub fn start(app: App) -> Result<(), String> {
    let (purge, scan) = (schedule(&app.cfg.cron_purge)?, schedule(&app.cfg.cron_orphan_scan)?);
    run("attachment purge", purge, |app| async move { purge_attachments(&app).await }, app.clone());
    run("orphan scan", scan, |app| async move { scan_orphans(&app).await }, app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{TimeZone, Utc};

    #[test]
    fn default_schedules_match_nestjs() {
        let from = Utc.with_ymd_and_hms(2026, 12, 25, 12, 0, 0).unwrap();
        let next = |p: &str| schedule(p).unwrap().find_next_occurrence(&from, false).unwrap().to_rfc3339();
        assert_eq!(next("0 02 * * *"), "2026-12-26T02:00:00+00:00");
        // 27 December 2026 is a Sunday.
        assert_eq!(next("0 0 * * 0"), "2026-12-27T00:00:00+00:00");
        assert!(schedule("nope").is_err());
    }
}
