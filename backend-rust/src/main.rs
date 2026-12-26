use std::{
    io::{IsTerminal, Write},
    net::TcpStream,
    process::ExitCode,
    time::Duration,
};

use expense_tracker_api::{app_state, auth, config, cron, router};
use tracing_subscriber::EnvFilter;

/// Asks the running server for `/health`. The container image has no shell or curl.
fn healthcheck() -> ExitCode {
    use std::io::Read;
    let port = std::env::var("PORT").ok().filter(|p| !p.is_empty()).unwrap_or_else(|| "3000".into());
    let check = || -> std::io::Result<bool> {
        let mut s = TcpStream::connect(format!("127.0.0.1:{port}"))?;
        s.set_read_timeout(Some(Duration::from_secs(5)))?;
        s.write_all(b"GET /health HTTP/1.1\r\nHost: localhost\r\nConnection: close\r\n\r\n")?;
        let mut answer = String::new();
        s.read_to_string(&mut answer)?;
        Ok(answer.starts_with("HTTP/1.1 200"))
    };
    if check().unwrap_or(false) { ExitCode::SUCCESS } else { ExitCode::FAILURE }
}

async fn stopped() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! { () = ctrl_c => {}, () = terminate => {} }
}

async fn connect() -> Result<sqlx::PgPool, String> {
    config::pool_options()
        .connect_with(config::database_options()?)
        .await
        .map_err(|e| format!("Cannot connect to the database: {e}"))
}

/// Asks two times on a terminal. Otherwise takes the first line of the input.
fn read_password() -> Result<String, String> {
    if !std::io::stdin().is_terminal() {
        let mut line = String::new();
        std::io::stdin().read_line(&mut line).map_err(|e| e.to_string())?;
        return Ok(line.trim_end_matches(['\r', '\n']).to_owned());
    }
    let ask = |prompt: &str| rpassword::prompt_password(prompt).map_err(|e| e.to_string());
    let password = ask(&format!("New password, at least {} characters: ", auth::MIN_PASSWORD))?;
    if ask("The same password again: ")? != password {
        return Err("The two passwords are different. Nothing changed".into());
    }
    Ok(password)
}

/// `set-password [email]` and `create-user <email>`.
async fn manage_user(email: Option<String>, create: bool) -> Result<(), String> {
    let owner = || std::env::var("MCP_LOCAL_BYPASS_USER_EMAIL").ok().filter(|e| !e.is_empty() && !create);
    let email = email.or_else(owner).ok_or("Add the email of the user after the command")?;
    let db = connect().await?;
    println!("User: {email}");
    auth::set_password(&db, &email, &read_password()?, create).await?;
    println!("Password saved. All earlier sessions of this user have ended.");
    Ok(())
}

async fn serve() -> Result<(), String> {
    let cfg = config::Config::from_env()?;
    let db = connect().await?;
    let port = cfg.port;
    let app = app_state(db, cfg);
    if app.cfg.cron_enabled {
        cron::start(app.clone())?;
    }
    let listener = tokio::net::TcpListener::bind(("0.0.0.0", port))
        .await
        .map_err(|e| format!("Cannot listen on port {port}: {e}"))?;
    tracing::info!("Listening on port {port}");
    axum::serve(listener, router(app)).with_graceful_shutdown(stopped()).await.map_err(|e| e.to_string())
}

fn main() -> ExitCode {
    // Like @nestjs/config: values that are already set win over the .env file.
    let _ = dotenvy::dotenv();
    let command = std::env::args().nth(1);
    if command.as_deref() == Some("healthcheck") {
        return healthcheck();
    }
    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).with_target(false).init();
    let runtime = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            tracing::error!("Cannot start the runtime: {e}");
            return ExitCode::FAILURE;
        }
    };
    let email = std::env::args().nth(2);
    let done = match command.as_deref() {
        Some("set-password") => runtime.block_on(manage_user(email, false)),
        Some("create-user") => runtime.block_on(manage_user(email, true)),
        Some(other) => Err(format!("Unknown command: {other}")),
        None => runtime.block_on(serve()),
    };
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("{e}");
            ExitCode::FAILURE
        }
    }
}
