//! Settings, read from the same environment variables as the TypeScript backend.

use std::{env, path::PathBuf};

use sqlx::postgres::{PgConnectOptions, PgPoolOptions};

#[derive(Clone, Debug)]
pub struct GoogleConfig {
    pub client_id: Option<String>,
    pub client_secret: Option<String>,
    pub redirect_uri: Option<String>,
    pub root_folder: String,
    /// Base addresses. Fixed in production; tests point them at a mock server.
    pub oauth_base: String,
    pub api_base: String,
}

#[derive(Clone, Debug)]
pub struct Config {
    pub port: u16,
    pub production: bool,
    pub cors_origin: String,
    pub frontend_path: PathBuf,
    pub upload_dir: PathBuf,
    /// Limits the session cookie to HTTPS. Set this when the app is not on localhost.
    pub cookie_secure: bool,
    pub bypass_secret: Option<String>,
    pub bypass_email: Option<String>,
    pub encryption_key: Option<String>,
    pub attachment_max_per_record: i64,
    pub attachment_max_bytes: usize,
    pub google: GoogleConfig,
    /// The TypeScript backend defines two scheduled jobs but never starts them.
    pub cron_enabled: bool,
    pub cron_orphan_scan: String,
    pub cron_purge: String,
}

/// A variable that is set and not empty.
fn var(name: &str) -> Option<String> {
    env::var(name).ok().filter(|v| !v.is_empty())
}

fn var_or(name: &str, default: &str) -> String {
    var(name).unwrap_or_else(|| default.into())
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let port = var_or("PORT", "3000");
        Ok(Self {
            port: port.parse().map_err(|_| format!("PORT is not a port number: {port}"))?,
            production: env::var("NODE_ENV").is_ok_and(|v| v == "production"),
            cors_origin: var_or("CORS_ORIGIN", "http://localhost:5173"),
            frontend_path: var_or("FRONTEND_PATH", "dist/public").into(),
            upload_dir: "./uploads".into(),
            cookie_secure: env::var("COOKIE_SECURE").is_ok_and(|v| v == "true"),
            bypass_secret: var("MCP_LOCAL_BYPASS_SECRET"),
            bypass_email: var("MCP_LOCAL_BYPASS_USER_EMAIL"),
            encryption_key: var("ENCRYPTION_KEY"),
            attachment_max_per_record: var_or("ATTACHMENT_MAX_PER_RECORD", "5").parse().unwrap_or(5),
            attachment_max_bytes: var_or("ATTACHMENT_MAX_SIZE_BYTES", "5242880").parse().unwrap_or(5_242_880),
            google: GoogleConfig {
                client_id: var("GOOGLE_DRIVE_CLIENT_ID"),
                client_secret: var("GOOGLE_DRIVE_CLIENT_SECRET"),
                redirect_uri: var("GOOGLE_DRIVE_REDIRECT_URI"),
                root_folder: var_or("GOOGLE_DRIVE_ROOT_FOLDER_NAME", "ExpenseTracker"),
                oauth_base: "https://oauth2.googleapis.com".into(),
                api_base: "https://www.googleapis.com".into(),
            },
            cron_enabled: env::var("ENABLE_CRON_JOBS").is_ok_and(|v| v == "true"),
            // NestJS CronExpression.EVERY_WEEK and EVERY_DAY_AT_2AM.
            cron_orphan_scan: var_or("CRON_ORPHAN_SCAN_SCHEDULE", "0 0 * * 0"),
            cron_purge: var_or("CRON_PURGE_SCHEDULE", "0 02 * * *"),
        })
    }
}

/// Database settings: `PGBOUNCER_URL`, or the `POSTGRES_*` parts.
pub fn database_options() -> Result<PgConnectOptions, String> {
    let schema = var_or("POSTGRES_SCHEMA", "public");
    let options = match var("PGBOUNCER_URL") {
        // PgBouncer in transaction mode cannot keep prepared statements.
        Some(url) => url
            .parse::<PgConnectOptions>()
            .map_err(|_| "PGBOUNCER_URL is not a valid address".to_string())?
            .statement_cache_capacity(0),
        None => {
            let port = var_or("POSTGRES_PORT", "5432");
            PgConnectOptions::new_without_pgpass()
                .host(&var_or("POSTGRES_HOST", "localhost"))
                .port(port.parse().map_err(|_| format!("POSTGRES_PORT is not a port number: {port}"))?)
                .username(&var_or("POSTGRES_USER", "postgres"))
                .password(&var_or("POSTGRES_PASSWORD", "postgres"))
                .database(&var_or("POSTGRES_DATABASE", "expense_tracker"))
        }
    };
    Ok(if schema == "public" { options } else { options.options([("search_path", schema)]) })
}

pub fn pool_options() -> PgPoolOptions {
    // node-postgres keeps up to 10 connections and closes idle ones after 10 seconds.
    PgPoolOptions::new().max_connections(10).idle_timeout(std::time::Duration::from_secs(10))
}
