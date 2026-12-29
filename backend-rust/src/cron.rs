//! The daily attachment purge. It runs only when `ENABLE_CRON_JOBS=true`. The TypeScript
//! backend defines it but never starts it.

use std::time::Duration;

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

/// Starts the attachment purge, once every 24 hours.
pub fn start(app: App) {
    tokio::spawn(async move {
        let mut ticks = tokio::time::interval(Duration::from_secs(24 * 60 * 60));
        loop {
            ticks.tick().await;
            if let Err(e) = purge_attachments(&app).await {
                tracing::error!("Scheduled job attachment purge failed: {}", e.message());
            }
        }
    });
}
