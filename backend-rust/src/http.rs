//! What surrounds the handlers: body parsing, uploads, the web app's files and the request log.

use std::{collections::HashMap, convert::Infallible, path::Path as FsPath, sync::LazyLock, time::Instant};

use axum::{
    body::{Body as AxumBody, Bytes, HttpBody, to_bytes},
    extract::{FromRequest, FromRequestParts, Multipart, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use percent_encoding::percent_decode_str;
use serde_json::{Map, Value, json};
use tower::ServiceExt;
use tower_http::services::ServeFile;
use uuid::Uuid;

use crate::{
    App,
    error::{ApiError, ApiResult, LoggedError, reply},
    js,
};

const BODY_LIMIT: usize = 100 * 1024;

pub static OPENAPI: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../openapi.json")).expect("openapi.json is valid"));

/// The request target before the router strips `/api/v1`.
#[derive(Clone)]
struct OriginalUri(Uri);

/// The parsed body. `None` when there is no JSON or form body.
#[derive(Clone)]
struct ParsedBody(Option<Value>);

// ---------------------------------------------------------------- extractors

/// The request body as an object, ready for validation.
pub struct Body(pub Map<String, Value>);

/// The request body as sent; `None` when absent.
pub struct RawBody(pub Option<Value>);

/// The query string as Node's `querystring` parses it.
pub struct Query(pub Map<String, Value>);

pub fn into_object(v: Option<Value>) -> Map<String, Value> {
    match v {
        Some(Value::Object(o)) => o,
        // A JavaScript array is an object with index keys.
        Some(Value::Array(a)) => a.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
        _ => Map::new(),
    }
}

impl<S: Sync> FromRequestParts<S> for RawBody {
    type Rejection = Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        Ok(Self(parts.extensions.get::<ParsedBody>().and_then(|b| b.0.clone())))
    }
}

impl<S: Sync> FromRequestParts<S> for Body {
    type Rejection = Infallible;
    async fn from_request_parts(parts: &mut Parts, s: &S) -> Result<Self, Infallible> {
        let RawBody(v) = RawBody::from_request_parts(parts, s).await?;
        Ok(Self(into_object(v)))
    }
}

impl<S: Sync> FromRequestParts<S> for Query {
    type Rejection = Infallible;
    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, Infallible> {
        Ok(Self(parse_form(parts.uri.query().unwrap_or_default())))
    }
}

impl Query {
    /// A query value that is present and not empty.
    pub fn text(&self, name: &str) -> Option<String> {
        match self.0.get(name) {
            Some(Value::String(s)) if !s.is_empty() => Some(s.clone()),
            // `String(['a', 'b'])`
            Some(Value::Array(a)) => Some(a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(",")),
            _ => None,
        }
    }
}

/// Adds a value the way repeated form fields and query parameters combine.
fn append(map: &mut Map<String, Value>, key: String, value: Value) {
    match map.get_mut(&key) {
        None => {
            map.insert(key, value);
        }
        Some(Value::Array(a)) => a.push(value),
        Some(old) => *old = Value::Array(vec![old.take(), value]),
    }
}

fn parse_form(text: &str) -> Map<String, Value> {
    let decode = |s: &str| {
        let spaced = s.replace('+', " ");
        percent_decode_str(&spaced).decode_utf8_lossy().into_owned()
    };
    let mut out = Map::new();
    for pair in text.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        append(&mut out, decode(k), Value::String(decode(v)));
    }
    out
}

/// A path or body ID. PostgreSQL refuses anything else, which the API reports as a 500.
pub fn uuid(s: &str) -> Result<Uuid, ApiError> {
    Uuid::parse_str(s).map_err(|e| ApiError::internal(format!("invalid UUID: {e}")))
}

/// A string field; `None` when absent or null.
pub fn text<'a>(m: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    m.get(key).and_then(Value::as_str)
}

/// A string field that is present and not empty.
pub fn filled<'a>(m: &'a Map<String, Value>, key: &str) -> Option<&'a str> {
    text(m, key).filter(|s| !s.is_empty())
}

pub fn uuid_field(m: &Map<String, Value>, key: &str) -> Result<Option<Uuid>, ApiError> {
    filled(m, key).map(uuid).transpose()
}

pub fn date(s: &str) -> Result<chrono::NaiveDate, ApiError> {
    js::parse_date(s).map(|d| d.date_naive()).ok_or_else(|| ApiError::internal(format!("Invalid Date: {s}")))
}

pub fn date_field(m: &Map<String, Value>, key: &str) -> Result<Option<chrono::NaiveDate>, ApiError> {
    filled(m, key).map(date).transpose()
}

pub fn decimal(n: f64) -> Result<rust_decimal::Decimal, ApiError> {
    js::decimal_from_f64(n).ok_or_else(|| ApiError::internal(format!("not a decimal number: {n}")))
}

// ---------------------------------------------------------------- multipart

pub struct UploadedFile {
    pub name: String,
    pub mime: String,
    pub data: Bytes,
}

pub struct UploadRules {
    pub field: &'static str,
    pub max_files: usize,
    pub max_bytes: usize,
    /// The limit for the whole request, which is held in memory.
    pub max_total: usize,
    /// Rejects a file by its name.
    pub accept: fn(&str) -> Result<(), ApiError>,
}

pub struct Upload {
    pub files: Vec<UploadedFile>,
}

/// Reads an upload. The caller must authenticate first.
pub async fn read_upload(req: Request, rules: UploadRules) -> Result<Upload, ApiError> {
    let mut out = Upload { files: Vec::new() };
    let kind = req.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    if !kind.starts_with("multipart/form-data") {
        return Ok(out);
    }
    let too_large = || ApiError::Http(StatusCode::PAYLOAD_TOO_LARGE, "File too large".into());
    let bad = |e: axum::extract::multipart::MultipartError| ApiError::bad_request(e.body_text());
    // The whole request is read first, so that its size has a limit.
    let (parts, body) = req.into_parts();
    let body = to_bytes(body, rules.max_total).await.map_err(|_| too_large())?;
    let req = Request::from_parts(parts, AxumBody::from(body));
    let mut form = Multipart::from_request(req, &()).await.map_err(|e| ApiError::bad_request(e.body_text()))?;
    while let Some(part) = form.next_field().await.map_err(bad)? {
        // A part without a file name is a text field, and the API has none.
        let Some(name) = part.file_name() else { continue };
        let name = name.rsplit(['/', '\\']).next().unwrap_or_default().to_owned();
        if name.is_empty() {
            continue;
        }
        let field = part.name().unwrap_or_default();
        if field != rules.field || out.files.len() >= rules.max_files {
            return Err(ApiError::bad_request(format!("Unexpected file field - {field}")));
        }
        (rules.accept)(&name)?;
        let mime = part.content_type().unwrap_or("application/octet-stream").to_owned();
        let data = part.bytes().await.map_err(bad)?;
        if data.len() > rules.max_bytes {
            return Err(too_large());
        }
        out.files.push(UploadedFile { name, mime, data });
    }
    Ok(out)
}

/// `path.extname(name)`
pub fn extname(name: &str) -> String {
    let base = name.rsplit(['/', '\\']).next().unwrap_or_default();
    match base.rfind('.') {
        Some(i) if i > 0 && base[..i].contains(|c| c != '.') => base[i..].to_owned(),
        _ => String::new(),
    }
}

// ---------------------------------------------------------------- pipeline

pub async fn not_found(req: Request) -> Response {
    let uri = req.extensions().get::<OriginalUri>().map_or_else(|| req.uri().clone(), |u| u.0.clone());
    ApiError::not_found(format!("Cannot {} {uri}", req.method())).into_response()
}

/// Whether `path` is `prefix` or is below it.
fn in_prefix(path: &str, prefix: &str) -> bool {
    path.strip_prefix(prefix).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

fn has_extension(target: &str) -> bool {
    target.rfind('.').is_some_and(|i| {
        let ext = &target[i + 1..];
        !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

async fn parse_body(headers: &HeaderMap, body: AxumBody) -> Result<(Option<Value>, AxumBody), Response> {
    let kind = headers.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
    let kind = kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    let is_json = kind == "application/json";
    if !is_json && kind != "application/x-www-form-urlencoded" {
        return Ok((None, body));
    }
    let too_large =
        || reply(StatusCode::PAYLOAD_TOO_LARGE, &json!({ "statusCode": 413, "message": "request entity too large" }));
    if body.size_hint().lower() > BODY_LIMIT as u64 {
        return Err(too_large());
    }
    let Ok(bytes) = to_bytes(body, BODY_LIMIT).await else {
        return Err(too_large());
    };
    if bytes.is_empty() {
        return Ok((None, AxumBody::empty()));
    }
    let text = String::from_utf8_lossy(&bytes);
    if !is_json {
        return Ok((Some(Value::Object(parse_form(&text))), AxumBody::empty()));
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    match serde_json::from_str(text) {
        Ok(v) => Ok((Some(v), AxumBody::empty())),
        Err(e) => Err(ApiError::bad_request(e.to_string()).into_response()),
    }
}

fn redact(body: &Value) -> Value {
    let mut copy = body.clone();
    if let Value::Object(o) = &mut copy {
        for name in ["password", "token", "secret", "refreshToken", "accessToken"] {
            if let Some(v) = o.get_mut(name).filter(|v| js::truthy(v)) {
                *v = "[REDACTED]".into();
            }
        }
    }
    copy
}

fn request_id(headers: &HeaderMap) -> String {
    match headers.get("x-request-id").and_then(|v| v.to_str().ok()) {
        Some(id) if !id.is_empty() => id.to_owned(),
        _ => format!("req_{}_{:08x}", chrono::Utc::now().timestamp_millis(), rand::random::<u32>()),
    }
}

/// Wraps the router. The steps are in the order in which the TypeScript app runs them.
pub async fn pipeline(State(app): State<App>, req: Request, next: Next) -> Response {
    let started = Instant::now();
    let method = req.method().clone();
    let target = req.uri().to_string();
    let agent = req.headers().get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
    let id = request_id(req.headers());
    let is_api = target.starts_with("/api/");

    let path = req.uri().path().to_owned();

    let mut response = respond(&app, req, next, &id).await;
    if app.cfg.production && !in_prefix(&path, "/api") && !in_prefix(&path, "/health") {
        page_headers(response.headers_mut());
    }

    let ms = started.elapsed().as_millis();
    let status = response.status().as_u16();
    if is_api {
        let error = response.extensions().get::<LoggedError>().map(|e| e.0.as_str());
        match error {
            Some(e) => tracing::error!("{method} {target} {status} - {ms}ms - {e} requestId={id} userAgent={agent:?}"),
            None => tracing::info!("{method} {target} {status} - {ms}ms requestId={id} userAgent={agent:?}"),
        }
    } else if target != "/health" {
        // Without the query, because the Google sign-in reply has its code there.
        tracing::info!("static {method} {path} {status} - {ms}ms userAgent={agent:?}");
    }
    response
}

/// The security headers of the frontend files.
fn page_headers(headers: &mut HeaderMap) {
    let policy = "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'self'; form-action 'self';";
    headers.insert(header::CONTENT_SECURITY_POLICY, HeaderValue::from_static(policy));
    for (name, value) in [
        ("x-frame-options", "SAMEORIGIN"),
        ("x-xss-protection", "1;mode=block"),
        ("x-content-type-options", "nosniff"),
        ("strict-transport-security", "max-age=31536000"),
        ("referrer-policy", "same-origin"),
        ("permissions-policy", "fullscreen=(self), camera=(), microphone=()"),
        ("cross-origin-resource-policy", "same-origin"),
        ("cross-origin-opener-policy", "same-origin"),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
}

async fn respond(app: &App, mut req: Request, next: Next, id: &str) -> Response {
    let target = req.uri().to_string();
    if app.cfg.production
        && !(target.starts_with("/api/")
            || target == "/health"
            || target.starts_with("/docs")
            // Only the path, so that a query with a dot in it still gets the page.
            || has_extension(req.uri().path()))
    {
        let index = app.cfg.frontend_path.join("index.html");
        if index.exists() {
            return serve_file(&index, req).await;
        }
    }
    if in_prefix(req.uri().path(), "/health") {
        return reply(StatusCode::OK, &json!({ "status": "ok" }));
    }
    match dispatch(app, &mut req, id).await {
        Err(res) => res,
        Ok(()) => next.run(req).await,
    }
}

/// Parses the body for the handlers, or answers with a file of the web app.
async fn dispatch(app: &App, req: &mut Request, id: &str) -> Result<(), Response> {
    let body = std::mem::take(req.body_mut());
    let (parsed, rest) = parse_body(req.headers(), body).await?;
    *req.body_mut() = rest;
    let original = req.uri().clone();
    if in_prefix(original.path(), "/api") {
        let shown = parsed.as_ref().map_or(Value::Null, redact);
        tracing::info!("-> {} {original} requestId={id} body={shown}", req.method());
    } else if app.cfg.production {
        // Only asset paths get here: the SPA fallback has taken the others.
        if !matches!(*req.method(), Method::GET | Method::HEAD) {
            return Err(StatusCode::METHOD_NOT_ALLOWED.into_response());
        }
        return Err(match asset(&app.cfg.frontend_path, original.path()) {
            Ok(Some(file)) => serve_file(&file, std::mem::take(req)).await,
            Ok(None) => ApiError::not_found(format!("Cannot {} {original}", req.method())).into_response(),
            Err(status) => {
                reply(status, &json!({ "statusCode": status.as_u16(), "message": status.canonical_reason() }))
            }
        });
    }
    req.extensions_mut().insert(OriginalUri(original));
    req.extensions_mut().insert(ParsedBody(parsed));
    Ok(())
}

/// A file below `root`, if there is one. The error is for a path that is hidden or leaves `root`.
fn asset(root: &FsPath, path: &str) -> Result<Option<std::path::PathBuf>, StatusCode> {
    let decoded = percent_decode_str(path).decode_utf8().map_err(|_| StatusCode::BAD_REQUEST)?;
    let parts = decoded.split(['/', '\\']).filter(|p| !p.is_empty() && *p != ".");
    if parts.clone().any(|p| p == "..") {
        return Err(StatusCode::FORBIDDEN);
    }
    if parts.clone().any(|p| p.starts_with('.')) {
        return Err(StatusCode::NOT_FOUND);
    }
    // On Windows a backslash separates folders, and a colon can select a drive or a stream.
    if decoded.contains(['\\', ':', '\0']) {
        return Ok(None);
    }
    let file = parts.fold(root.to_path_buf(), |file, part| file.join(part));
    Ok(file.is_file().then_some(file))
}

/// Every method gets the file. The browser asks again each time, and `ServeFile` answers 304
/// when the file has not changed.
async fn serve_file(file: &FsPath, mut req: Request) -> Response {
    if req.method() != Method::HEAD {
        *req.method_mut() = Method::GET;
    }
    match ServeFile::new(file).oneshot(req).await {
        Ok(res) => {
            let mut res = res.map(AxumBody::new).into_response();
            res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=0"));
            res
        }
        Err(never) => match never {},
    }
}

/// Groups rows by a key while keeping their order.
pub fn group_by<K: std::hash::Hash + Eq, V>(rows: impl IntoIterator<Item = (K, V)>) -> HashMap<K, Vec<V>> {
    let mut out: HashMap<K, Vec<V>> = HashMap::new();
    for (k, v) in rows {
        out.entry(k).or_default().push(v);
    }
    out
}

/// A 200 response with no body, for handlers that return `undefined`.
pub fn empty_ok() -> ApiResult {
    Ok(StatusCode::OK.into_response())
}

pub fn no_content() -> ApiResult {
    Ok(StatusCode::NO_CONTENT.into_response())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeated_query_parameters_become_a_list() {
        let q = parse_form("a=1&b=x+y%21&a=2&c");
        assert_eq!(Value::Object(q), json!({ "a": ["1", "2"], "b": "x y!", "c": "" }));
    }

    #[test]
    fn asset_paths_cannot_leave_the_frontend_folder() {
        let root = FsPath::new(env!("CARGO_MANIFEST_DIR"));
        assert!(asset(root, "/Cargo.toml").unwrap().is_some());
        assert_eq!(asset(root, "/nope.js"), Ok(None));
        assert_eq!(asset(root, "/src%5cmain.rs"), Ok(None));
        for path in ["/src/../Cargo.toml", "/..%2f..%2fcompose.yml", "/..%5cCargo.toml"] {
            assert_eq!(asset(root, path), Err(StatusCode::FORBIDDEN), "{path}");
        }
        assert_eq!(asset(root, "/.gitignore"), Err(StatusCode::NOT_FOUND));
    }

    #[test]
    fn extname_matches_node() {
        for (name, ext) in [("a.CSV", ".CSV"), ("a.b.zip", ".zip"), (".csv", ""), ("a", ""), ("a.", ".")] {
            assert_eq!(extname(name), ext, "{name}");
        }
    }

    #[test]
    fn secrets_are_redacted_in_logs() {
        assert_eq!(redact(&json!({ "token": "x", "a": 1 })), json!({ "token": "[REDACTED]", "a": 1 }));
    }
}
