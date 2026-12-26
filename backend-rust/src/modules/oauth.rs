use axum::{
    Router,
    extract::State,
    routing::{delete, get, post},
};
use reqwest::Url;
use serde::Deserialize;
use serde_json::{Value, json};
use uuid::Uuid;

use super::encryption;
use crate::{
    App,
    auth::User,
    error::{ApiError, ApiResult, ok},
    http::RawBody,
    js,
};

pub fn routes() -> Router<App> {
    Router::new()
        .route("/drive/oauth/authorize", get(authorize))
        .route("/drive/oauth/exchange", post(exchange))
        .route("/drive/oauth/revoke", delete(revoke_grant))
        .route("/drive/oauth/status", get(status))
}

const SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

struct Client<'a> {
    id: &'a str,
    secret: &'a str,
    redirect: &'a str,
}

fn client(app: &App) -> Result<Client<'_>, ApiError> {
    let g = &app.cfg.google;
    match (&g.client_id, &g.client_secret, &g.redirect_uri) {
        (Some(id), Some(secret), Some(redirect)) => Ok(Client { id, secret, redirect }),
        _ => Err(ApiError::internal(
            "Missing Google Drive OAuth env vars (GOOGLE_DRIVE_CLIENT_ID / SECRET / REDIRECT_URI)",
        )),
    }
}

pub fn authorization_url(app: &App) -> Result<String, ApiError> {
    let c = client(app)?;
    // `offline` and `consent` make Google send a refresh token.
    let url = Url::parse_with_params(
        "https://accounts.google.com/o/oauth2/v2/auth",
        [
            ("access_type", "offline"),
            ("prompt", "consent"),
            ("scope", SCOPE),
            ("response_type", "code"),
            ("client_id", c.id),
            ("redirect_uri", c.redirect),
        ],
    );
    Ok(url.map_err(ApiError::internal)?.into())
}

/// Turns a failed answer from Google into an error. The caller of the API sees a 500.
pub async fn google(req: reqwest::RequestBuilder) -> Result<reqwest::Response, ApiError> {
    // Without the address: it can hold a token.
    let res = req.send().await.map_err(|e| ApiError::internal(e.without_url()))?;
    if res.status().is_success() {
        return Ok(res);
    }
    let status = res.status();
    let text = res.text().await.unwrap_or_default();
    Err(ApiError::internal(format!("Google answered {status}: {text}")))
}

pub async fn google_json<T: serde::de::DeserializeOwned>(req: reqwest::RequestBuilder) -> Result<T, ApiError> {
    google(req).await?.json().await.map_err(|e| ApiError::internal(e.without_url()))
}

#[derive(Deserialize)]
struct Tokens {
    access_token: Option<String>,
    refresh_token: Option<String>,
    expires_in: Option<i64>,
}

async fn token_request(app: &App, form: &[(&str, &str)]) -> Result<Tokens, ApiError> {
    google_json(app.http.post(format!("{}/token", app.cfg.google.oauth_base)).form(form)).await
}

/// Exchanges the code and stores the refresh token in encrypted form.
pub async fn exchange_code(app: &App, user: Uuid, code: &str) -> Result<Value, ApiError> {
    if code.is_empty() {
        return Err(ApiError::bad_request("Missing authorization code"));
    }
    let c = client(app)?;
    let tokens = token_request(
        app,
        &[
            ("client_id", c.id),
            ("client_secret", c.secret),
            ("redirect_uri", c.redirect),
            ("grant_type", "authorization_code"),
            ("code", code),
        ],
    )
    .await?;
    let access = tokens.access_token.filter(|t| !t.is_empty());
    let access = access.ok_or_else(|| ApiError::bad_request("Failed to obtain access token from Google"))?;
    let refresh = tokens.refresh_token.filter(|t| !t.is_empty());
    match &refresh {
        Some(token) => {
            let sealed = encryption::encrypt(app.cfg.encryption_key.as_deref(), token).map_err(ApiError::internal)?;
            sqlx::query(
                "INSERT INTO user_drive_auth (user_id, encrypted_refresh_token, scopes) VALUES ($1, $2, ARRAY[$3])
                 ON CONFLICT (user_id) DO UPDATE SET encrypted_refresh_token = excluded.encrypted_refresh_token,
                   scopes = excluded.scopes, last_validated_at = now()",
            )
            .bind(user)
            .bind(sealed)
            .bind(SCOPE)
            .execute(&app.db)
            .await?;
        }
        // Google does not always send it again after an earlier consent.
        None => tracing::warn!("No refresh token received for user {user}"),
    }
    let mut out = json!({ "accessToken": access });
    if let Some(seconds) = tokens.expires_in {
        out["expiresAt"] = (js::now().timestamp_millis() + seconds * 1000).into();
    }
    out["refreshStored"] = refresh.is_some().into();
    Ok(out)
}

async fn refresh_token(app: &App, user: Uuid) -> Result<Option<String>, sqlx::Error> {
    sqlx::query_scalar("SELECT encrypted_refresh_token FROM user_drive_auth WHERE user_id = $1")
        .bind(user)
        .fetch_optional(&app.db)
        .await
}

/// A fresh access token for the user's Google Drive.
pub async fn access_token(app: &App, user: Uuid) -> Result<String, ApiError> {
    let sealed = refresh_token(app, user).await?.ok_or_else(|| ApiError::bad_request("Google Drive not connected"))?;
    let token = encryption::decrypt(app.cfg.encryption_key.as_deref(), &sealed).map_err(ApiError::internal)?;
    let c = client(app)?;
    let form = [
        ("refresh_token", token.as_str()),
        ("client_id", c.id),
        ("client_secret", c.secret),
        ("grant_type", "refresh_token"),
    ];
    let access = token_request(app, &form).await?.access_token.filter(|t| !t.is_empty());
    let access = access.ok_or_else(|| ApiError::bad_request("Failed to refresh access token"))?;
    sqlx::query("UPDATE user_drive_auth SET last_validated_at = now() WHERE user_id = $1")
        .bind(user)
        .execute(&app.db)
        .await?;
    Ok(access)
}

pub async fn revoke(app: &App, user: Uuid) -> Result<(), ApiError> {
    let Some(sealed) = refresh_token(app, user).await? else { return Ok(()) };
    // Best effort: the stored token is removed even when Google refuses.
    let told = async {
        let token = encryption::decrypt(app.cfg.encryption_key.as_deref(), &sealed).map_err(ApiError::internal)?;
        let url = format!("{}/revoke", app.cfg.google.oauth_base);
        google(app.http.post(url).query(&[("token", token)]).header("content-length", 0)).await
    };
    if let Err(e) = told.await {
        tracing::warn!("Token revoke failed for user {user}: {}", e.message());
    }
    sqlx::query("DELETE FROM user_drive_auth WHERE user_id = $1").bind(user).execute(&app.db).await?;
    Ok(())
}

async fn authorize(State(app): State<App>, _: User) -> ApiResult {
    ok(json!({ "url": authorization_url(&app)? }))
}

async fn exchange(State(app): State<App>, user: User, RawBody(body): RawBody) -> ApiResult {
    let body = body.ok_or_else(|| ApiError::internal("the request has no body"))?;
    let code = body.get("code").and_then(Value::as_str).unwrap_or_default();
    ok(exchange_code(&app, user.id, code).await?)
}

async fn revoke_grant(State(app): State<App>, user: User) -> ApiResult {
    revoke(&app, user.id).await?;
    ok(json!({ "success": true }))
}

async fn status(State(app): State<App>, user: User) -> ApiResult {
    ok(json!({ "connected": access_token(&app, user.id).await.is_ok() }))
}
