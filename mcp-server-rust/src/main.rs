//! `expense-tracker-mcp [stdio|http|extension|healthcheck]`; stdio is the default.

use std::path::PathBuf;
use std::process::ExitCode;
use std::time::Duration;

use expense_tracker_mcp::protocol::Source;
use expense_tracker_mcp::{http, stdio};

const DEFAULT_PORT: u16 = 3400;

/// Next to the program, or in the crate's folder for a program that cargo built.
fn env_file() -> Option<PathBuf> {
    let program = std::env::current_exe().ok()?;
    let folder = program.parent()?;
    let target = folder.parent().filter(|parent| parent.file_name().is_some_and(|name| name == "target"));
    Some(target.and_then(|target| target.parent()).unwrap_or(folder).join(".env"))
}

/// Settings already in the environment win over the file.
fn load_env() -> Result<(), String> {
    let Some(file) = env_file() else { return Ok(()) };
    if file.exists() {
        return dotenvy::from_path(&file).map_err(|e| format!("Could not read {}: {e}", file.display()));
    }
    if std::env::var("MCP_BYPASS_SECRET").unwrap_or_default().is_empty() {
        eprintln!(
            "[expense-tracker-mcp] No .env file found and MCP_BYPASS_SECRET is unset. \
             Copy mcp-server-rust/.env.example to mcp-server-rust/.env and fill it in."
        );
    }
    Ok(())
}

fn port() -> u16 {
    std::env::var("PORT").ok().and_then(|p| p.trim().parse().ok()).filter(|p| *p != 0).unwrap_or(DEFAULT_PORT)
}

async fn run(command: &str) -> Result<(), String> {
    match command {
        "stdio" => {
            load_env()?;
            eprintln!("[expense-tracker-mcp] Serving via stdio.");
            stdio::serve(Source::openapi(), tokio::io::stdin(), tokio::io::stdout()).await;
            Ok(())
        }
        // Claude Desktop passes the settings as environment variables, so there is no .env file.
        "extension" => {
            stdio::serve(Source::curated(), tokio::io::stdin(), tokio::io::stdout()).await;
            Ok(())
        }
        "http" => {
            load_env()?;
            let host = std::env::var("MCP_HTTP_HOST").ok().filter(|h| !h.is_empty());
            let served = http::serve(Source::openapi(), host.as_deref().unwrap_or("127.0.0.1"), port()).await;
            served.map_err(|e| format!("Fatal error starting HTTP server: {e}"))
        }
        "healthcheck" => {
            let request = reqwest::Client::new().get(format!("http://127.0.0.1:{}/health", port()));
            let response = request.timeout(Duration::from_secs(5)).send().await.map_err(|e| e.to_string())?;
            response.error_for_status().map(drop).map_err(|e| e.to_string())
        }
        other => Err(format!("Unknown command '{other}'. Use stdio, http, extension or healthcheck.")),
    }
}

fn main() -> ExitCode {
    let command = std::env::args().nth(1).unwrap_or_else(|| "stdio".into());
    let runtime = tokio::runtime::Runtime::new().expect("the async runtime starts");
    let outcome = runtime.block_on(run(&command));
    // tokio reads stdin on a thread that only ends with the process.
    runtime.shutdown_background();
    match outcome {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
