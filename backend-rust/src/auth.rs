//! The global authentication guard: a session cookie, or the local MCP bypass header.
//!
//! The routes here are not in `openapi.json`, because the MCP server makes a tool from each route in it.

use std::{
    sync::{Arc, LazyLock},
    time::{Duration, Instant},
};

use argon2::{
    Argon2,
    password_hash::{PasswordHasher, PasswordVerifier, phc::PasswordHash},
};
use axum::{
    Router,
    extract::{FromRequestParts, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header, request::Parts},
    routing::{get, post},
};
use base64::{Engine, prelude::BASE64_URL_SAFE_NO_PAD};
use serde_json::json;
use sha2::{Digest, Sha256};
use sqlx::PgPool;
use subtle::ConstantTimeEq;
use tokio::sync::Mutex;
use uuid::Uuid;

use crate::{
    App,
    error::{ApiError, ApiResult, ok},
    http::{Body, text},
};

/// Cookies are shared by all ports of localhost, so the name must be specific to this app.
const COOKIE: &str = "expense_tracker_session";
const SESSION_DAYS: i32 = 30;
pub const MIN_PASSWORD: usize = 12;
const MAX_PASSWORD: usize = 1024;
/// Wrong passwords in a row before each new try has to wait.
const FREE_TRIES: u32 = 5;
const LONGEST_WAIT: u64 = 60;

/// The authenticated user. Every API handler takes this as its first request argument.
#[derive(Clone, Debug)]
pub struct User {
    pub id: Uuid,
}

pub fn routes() -> Router<App> {
    Router::new().route("/auth/login", post(login)).route("/auth/logout", post(logout)).route("/auth/me", get(me))
}

// ---------------------------------------------------------------- passwords

/// Password checks run one at a time: each needs 19 MB, and the container has little memory.
#[derive(Default)]
pub struct SignIn(Arc<Mutex<Tries>>);

#[derive(Default)]
struct Tries {
    failures: u32,
    wait_until: Option<Instant>,
}

impl Tries {
    fn failed(&mut self) {
        self.failures = self.failures.saturating_add(1);
        if let Some(extra) = self.failures.checked_sub(FREE_TRIES) {
            let seconds = 2u64.saturating_pow(extra.saturating_add(1)).min(LONGEST_WAIT);
            self.wait_until = Some(Instant::now() + Duration::from_secs(seconds));
        }
    }
}

fn hash(password: &str) -> Result<String, String> {
    Argon2::default().hash_password(password.as_bytes()).map(|h: PasswordHash| h.to_string()).map_err(|e| e.to_string())
}

fn matches(password: &str, hash: &str) -> bool {
    PasswordHash::new(hash).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok())
}

impl SignIn {
    async fn check(&self, password: String, stored: Option<String>) -> Result<bool, ApiError> {
        // Without this, an unknown email would get a faster answer than a wrong password.
        static NOBODY: LazyLock<String> = LazyLock::new(|| hash("no user has this password").unwrap_or_default());

        let mut tries = self.0.clone().lock_owned().await;
        if let Some(left) = tries.wait_until.and_then(|t| t.checked_duration_since(Instant::now())) {
            let message = format!("Too many attempts. Try again in {} seconds.", left.as_secs() + 1);
            return Err(ApiError::Http(StatusCode::TOO_MANY_REQUESTS, message.into()));
        }
        // The lock moves into the task: a caller that hangs up cannot start a second check beside this one.
        tokio::task::spawn_blocking(move || {
            let known = stored.is_some();
            let correct = matches(&password, stored.as_deref().unwrap_or(&NOBODY)) && known;
            if correct {
                *tries = Tries::default();
            } else {
                tries.failed();
            }
            correct
        })
        .await
        .map_err(ApiError::internal)
    }
}

/// Finds the user for `email`, or adds one when `create` is set, and gives the user this password.
/// All open sessions of the user end.
pub async fn set_password(db: &PgPool, email: &str, password: &str, create: bool) -> Result<(), String> {
    if password.chars().count() < MIN_PASSWORD {
        return Err(format!("The password must have at least {MIN_PASSWORD} characters"));
    }
    if password.len() > MAX_PASSWORD {
        return Err(format!("The password must have at most {MAX_PASSWORD} bytes"));
    }
    let hash = hash(password)?;
    let store = async {
        let mut tx = db.begin().await?;
        let mut user: Option<Uuid> = sqlx::query_scalar("SELECT id FROM users WHERE lower(email) = lower($1)")
            .bind(email)
            .fetch_optional(&mut *tx)
            .await?;
        if user.is_none() && create {
            user = sqlx::query_scalar("INSERT INTO users (email) VALUES ($1) RETURNING id")
                .bind(email)
                .fetch_optional(&mut *tx)
                .await?;
        }
        let Some(user) = user else { return Ok(false) };
        sqlx::query(
            "INSERT INTO user_credentials (user_id, password_hash) VALUES ($1, $2)
             ON CONFLICT (user_id) DO UPDATE SET password_hash = excluded.password_hash, updated_at = now()",
        )
        .bind(user)
        .bind(hash)
        .execute(&mut *tx)
        .await?;
        sqlx::query("DELETE FROM user_sessions WHERE user_id = $1").bind(user).execute(&mut *tx).await?;
        tx.commit().await?;
        Ok::<_, sqlx::Error>(true)
    };
    match store.await {
        Ok(true) => Ok(()),
        Ok(false) => Err(format!("There is no user with the email {email}. To add one, use create-user")),
        Err(e) => Err(e.to_string()),
    }
}

// ---------------------------------------------------------------- sessions

fn token_hash(token: &str) -> Vec<u8> {
    Sha256::digest(token.as_bytes()).to_vec()
}

fn session_token(headers: &HeaderMap) -> Option<&str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|pair| pair.trim().split_once('='))
        .find(|(name, value)| *name == COOKIE && !value.is_empty())
        .map(|(_, value)| value)
}

fn cookie(app: &App, value: &str, seconds: i64) -> Result<HeaderValue, ApiError> {
    let secure = if app.cfg.cookie_secure { "; Secure" } else { "" };
    HeaderValue::from_str(&format!("{COOKIE}={value}; Path=/api; Max-Age={seconds}; HttpOnly; SameSite=Strict{secure}"))
        .map_err(ApiError::internal)
}

/// Refuses requests that a different site sends with the user's cookie. `SameSite` is not enough:
/// a page on a different port of localhost counts as the same site.
fn same_origin(headers: &HeaderMap) -> Result<(), ApiError> {
    let value = |name| headers.get(name).and_then(|v| v.to_str().ok());
    let origin = value(header::ORIGIN).and_then(|o| o.split_once("://")).map(|(_, host)| host);
    match (origin, value(header::HOST)) {
        (Some(origin), Some(host)) if origin.eq_ignore_ascii_case(host) => Ok(()),
        _ => Err(ApiError::forbidden("Request from a different origin")),
    }
}

async fn login(State(app): State<App>, headers: HeaderMap, Body(body): Body) -> ApiResult {
    same_origin(&headers)?;
    // The request log hides the field "password". A different name would be logged.
    let (Some(email), Some(password)) = (text(&body, "email"), text(&body, "password")) else {
        return Err(ApiError::bad_request("Enter your email and password"));
    };
    let found: Option<(Uuid, String)> = sqlx::query_as(
        "SELECT u.id, c.password_hash FROM users u JOIN user_credentials c ON c.user_id = u.id
         WHERE lower(u.email) = lower($1)",
    )
    .bind(email.trim())
    .fetch_optional(&app.db)
    .await?;
    let (user, stored) = found.unzip();
    let correct = password.len() <= MAX_PASSWORD && app.sign_in.check(password.to_owned(), stored).await?;
    let Some(user) = user.filter(|_| correct) else {
        return Err(ApiError::unauthorized("Wrong email or password"));
    };

    let token = BASE64_URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>());
    sqlx::query("DELETE FROM user_sessions WHERE expires_at <= now()").execute(&app.db).await?;
    sqlx::query(
        "INSERT INTO user_sessions (token_hash, user_id, expires_at) VALUES ($1, $2, now() + make_interval(days => $3))",
    )
    .bind(token_hash(&token))
    .bind(user)
    .bind(SESSION_DAYS)
    .execute(&app.db)
    .await?;
    let mut res = profile(&app, user).await?;
    res.headers_mut().insert(header::SET_COOKIE, cookie(&app, &token, i64::from(SESSION_DAYS) * 86_400)?);
    Ok(res)
}

async fn logout(State(app): State<App>, headers: HeaderMap) -> ApiResult {
    same_origin(&headers)?;
    if let Some(token) = session_token(&headers) {
        sqlx::query("DELETE FROM user_sessions WHERE token_hash = $1").bind(token_hash(token)).execute(&app.db).await?;
    }
    let mut res = ok(json!({ "success": true }))?;
    res.headers_mut().insert(header::SET_COOKIE, cookie(&app, "", 0)?);
    Ok(res)
}

async fn me(State(app): State<App>, user: User) -> ApiResult {
    profile(&app, user.id).await
}

async fn profile(app: &App, user: Uuid) -> ApiResult {
    let (email, first, last): (String, Option<String>, Option<String>) =
        sqlx::query_as("SELECT email, first_name, last_name FROM users WHERE id = $1")
            .bind(user)
            .fetch_one(&app.db)
            .await?;
    let name = [first, last].into_iter().flatten().filter(|n| !n.is_empty()).collect::<Vec<_>>().join(" ");
    let mut res = ok(json!({ "email": email, "name": if name.is_empty() { &email } else { &name } }))?;
    res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    Ok(res)
}

// ---------------------------------------------------------------- guard

async fn bypass(app: &App, parts: &Parts) -> Result<Option<User>, ApiError> {
    let (Some(expected), Some(given)) = (&app.cfg.bypass_secret, parts.headers.get("x-mcp-bypass-secret")) else {
        return Ok(None);
    };
    if !bool::from(given.as_bytes().ct_eq(expected.as_bytes())) {
        return Ok(None);
    }
    let Some(email) = &app.cfg.bypass_email else {
        return Err(ApiError::unauthorized("MCP_LOCAL_BYPASS_USER_EMAIL is not configured"));
    };
    let id: Option<Uuid> =
        sqlx::query_scalar("SELECT id FROM users WHERE email = $1").bind(email).fetch_optional(&app.db).await?;
    match id {
        Some(id) => {
            tracing::warn!("Request authenticated via MCP local bypass as {email}");
            Ok(Some(User { id }))
        }
        None => Err(ApiError::unauthorized(format!("MCP bypass user '{email}' not found"))),
    }
}

impl FromRequestParts<App> for User {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, app: &App) -> Result<Self, ApiError> {
        if let Some(user) = bypass(app, parts).await? {
            return Ok(user);
        }
        let token = session_token(&parts.headers).ok_or_else(|| ApiError::unauthorized("Not signed in"))?;
        if !matches!(parts.method, Method::GET | Method::HEAD) {
            same_origin(&parts.headers)?;
        }
        let id: Option<Uuid> =
            sqlx::query_scalar("SELECT user_id FROM user_sessions WHERE token_hash = $1 AND expires_at > now()")
                .bind(token_hash(token))
                .fetch_optional(&app.db)
                .await?;
        id.map(|id| User { id }).ok_or_else(|| ApiError::unauthorized("Your session has ended. Sign in again."))
    }
}
