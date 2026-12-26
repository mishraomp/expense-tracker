//! What Express, body-parser, cors and multer do around the handlers.

use std::{collections::HashMap, convert::Infallible, path::Path as FsPath, sync::LazyLock, time::Instant};

use axum::{
    body::{Body as AxumBody, Bytes, HttpBody, to_bytes},
    extract::{FromRequestParts, Request, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, Uri, header, request::Parts},
    middleware::Next,
    response::{IntoResponse, Response},
};
use base64::{Engine, prelude::BASE64_STANDARD_NO_PAD};
use percent_encoding::percent_decode_str;
use serde_json::{Map, Value, json};
use sha1::{Digest, Sha1};
use tower::ServiceExt;
use tower_http::services::ServeFile;
use uuid::Uuid;

use crate::{
    App,
    error::{ApiError, ApiResult, LoggedError, reply},
    js, multipart,
};

const BODY_LIMIT: usize = 100 * 1024;

pub static OPENAPI: LazyLock<Value> =
    LazyLock::new(|| serde_json::from_str(include_str!("../openapi.json")).expect("openapi.json is valid"));

/// The fixed path segments of the API. Express matches them without regard to case.
static SEGMENTS: LazyLock<Vec<String>> = LazyLock::new(|| {
    let mut all: Vec<String> = OPENAPI["paths"]
        .as_object()
        .into_iter()
        .flat_map(|paths| paths.keys())
        .flat_map(|p| p.split('/'))
        .filter(|s| !s.is_empty() && !s.starts_with('{'))
        .map(str::to_owned)
        .collect();
    all.push("docs".into());
    all.sort();
    all.dedup();
    all
});

/// The request target before normalisation.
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
    pub fields: Map<String, Value>,
    /// False when the request was not `multipart/form-data`.
    pub multipart: bool,
}

/// Reads an upload as multer does. The caller must authenticate first.
pub async fn read_upload(req: Request, rules: UploadRules) -> Result<Upload, ApiError> {
    let kind = req.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default().to_owned();
    let essence = kind.split(';').next().unwrap_or_default().trim().to_ascii_lowercase();
    if !essence.starts_with("multipart/") {
        let fields = into_object(req.extensions().get::<ParsedBody>().and_then(|b| b.0.clone()));
        return Ok(Upload { files: Vec::new(), fields, multipart: false });
    }
    if essence != "multipart/form-data" {
        return Err(ApiError::internal(format!("Unsupported content type: {kind}")));
    }
    let boundary = multipart::boundary(&kind).ok_or_else(|| ApiError::bad_request(multipart::NO_BOUNDARY))?;
    let too_large = || ApiError::Http(StatusCode::PAYLOAD_TOO_LARGE, "File too large".into());
    let body = to_bytes(req.into_body(), rules.max_total).await.map_err(|_| too_large())?;
    let (parts, error) = multipart::parse(&body, &boundary);
    let mut out = Upload { files: Vec::new(), fields: Map::new(), multipart: true };
    for part in parts {
        let field = part.name.ok_or_else(|| ApiError::bad_request("Field name missing"))?;
        let Some(name) = part.file else {
            let value = Value::String(String::from_utf8_lossy(part.data).into_owned());
            match field.strip_suffix("[]") {
                Some(base) if !base.is_empty() => {
                    let list = out.fields.entry(base).or_insert_with(|| json!([]));
                    if let Value::Array(a) = list {
                        a.push(value);
                    }
                }
                _ => append(&mut out.fields, field, value),
            }
            continue;
        };
        if name.is_empty() {
            continue;
        }
        if field != rules.field || out.files.len() >= rules.max_files {
            return Err(ApiError::bad_request(format!("Unexpected file field - {field}")));
        }
        (rules.accept)(&name)?;
        if part.data.len() > rules.max_bytes {
            return Err(too_large());
        }
        out.files.push(UploadedFile { name, mime: part.mime, data: body.slice_ref(part.data) });
    }
    match error {
        Some(e) => Err(ApiError::bad_request(e)),
        None => Ok(out),
    }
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

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;").replace('\'', "&#39;")
}

fn html_error(status: StatusCode, message: &str) -> Response {
    let body = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Error</title>\n</head>\n<body>\n<pre>{}</pre>\n</body>\n</html>\n",
        escape_html(message)
    );
    (
        status,
        [
            (header::CONTENT_SECURITY_POLICY, "default-src 'none'"),
            (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
        ],
        body,
    )
        .into_response()
}

pub async fn not_found(req: Request) -> Response {
    let uri = req.extensions().get::<OriginalUri>().map_or_else(|| req.uri().clone(), |u| u.0.clone());
    if in_prefix(uri.path(), "/api") {
        ApiError::not_found(format!("Cannot {} {uri}", req.method())).into_response()
    } else {
        html_error(StatusCode::NOT_FOUND, &format!("Cannot {} {}", req.method(), uri.path()))
    }
}

/// Express mounts match whole segments and ignore case.
fn in_prefix(path: &str, prefix: &str) -> bool {
    let head = path.get(..prefix.len());
    head.is_some_and(|h| h.eq_ignore_ascii_case(prefix))
        && matches!(path.as_bytes().get(prefix.len()), None | Some(b'/'))
}

fn has_extension(target: &str) -> bool {
    target.rfind('.').is_some_and(|i| {
        let ext = &target[i + 1..];
        !ext.is_empty() && ext.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
    })
}

/// The Express weak ETag: body length in hex and a shortened SHA-1.
fn etag(body: &[u8]) -> String {
    if body.is_empty() {
        return "W/\"0-2jmj7l5rSw0yVb/vlWAYkK/YBwk\"".into();
    }
    let hash = BASE64_STANDARD_NO_PAD.encode(Sha1::digest(body));
    format!("W/\"{:x}-{}\"", body.len(), &hash[..27])
}

fn normalize(uri: &Uri) -> Option<Uri> {
    let path = uri.path().strip_suffix('/').filter(|p| !p.is_empty()).unwrap_or(uri.path());
    let mut path = path
        .split('/')
        .map(|s| {
            let lower = s.to_ascii_lowercase();
            if SEGMENTS.binary_search(&lower).is_ok() { lower } else { s.to_owned() }
        })
        .collect::<Vec<_>>()
        .join("/");
    // The Swagger page is served with the slash, and redirects to it without.
    if path == "/api/docs" && uri.path().ends_with('/') {
        path.push('/');
    }
    match uri.query() {
        Some(q) => format!("{path}?{q}").parse().ok(),
        None => path.parse().ok(),
    }
}

/// The first path segment that `decodeURIComponent` refuses.
fn undecodable(path: &str) -> Option<&str> {
    path.split('/').find(|s| {
        let b = s.as_bytes();
        let broken = b
            .iter()
            .enumerate()
            .any(|(i, c)| *c == b'%' && !(b.get(i + 1..i + 3).is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))));
        broken || percent_decode_str(s).decode_utf8().is_err()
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
    if let Some(message) = js::json_error(text, true) {
        return Err(ApiError::bad_request(message).into_response());
    }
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

/// The headers that the Caddy server in `frontend/Caddyfile` adds to the frontend files.
fn page_headers(headers: &mut HeaderMap) {
    let policy = "default-src 'self' https://*.gov.bc.ca; \
         script-src 'self' https://*.gov.bc.ca; \
         style-src 'self' https://fonts.googleapis.com https://use.fontawesome.com 'unsafe-inline'; \
         font-src 'self' https://fonts.gstatic.com; \
         img-src 'self' data: https://fonts.googleapis.com https://www.w3.org https://*.gov.bc.ca https://*.tile.openstreetmap.org; \
         frame-ancestors 'self'; \
         form-action 'self'; \
         connect-src 'self' https://*.gov.bc.ca wss://*.gov.bc.ca;";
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
    let head = req.method() == Method::HEAD;
    let target = req.uri().to_string();
    let no_cache = req.headers().get(header::CACHE_CONTROL).and_then(|v| v.to_str().ok());
    if no_cache.is_some_and(|v| v.split(',').any(|part| part.trim() == "no-cache")) {
        req.headers_mut().remove(header::IF_NONE_MATCH);
        req.headers_mut().remove(header::IF_MODIFIED_SINCE);
    }
    let conditional = req.headers().get(header::IF_NONE_MATCH).cloned();
    let is_get = head || req.method() == Method::GET;

    if app.cfg.production
        && !(target.starts_with("/api/")
            || target == "/health"
            || target.starts_with("/docs")
            // Only the path: the Google sign-in reply has a query that ends in "drive.file".
            || has_extension(req.uri().path()))
    {
        let index = app.cfg.frontend_path.join("index.html");
        if index.exists() {
            return serve_file(&index, req).await;
        }
    }
    let path = req.uri().path().to_owned();
    if in_prefix(&path, "/health") {
        let res = reply(StatusCode::OK, &json!({ "status": "ok" }));
        return finish(res, head, is_get, conditional).await;
    }
    if req.method() == Method::OPTIONS {
        let mut res = StatusCode::NO_CONTENT.into_response();
        let h = res.headers_mut();
        h.insert(header::VARY, HeaderValue::from_static("Origin, Access-Control-Request-Headers"));
        h.insert(header::ACCESS_CONTROL_ALLOW_METHODS, HeaderValue::from_static("GET,HEAD,PUT,PATCH,POST,DELETE"));
        if let Some(wanted) = req.headers().get(header::ACCESS_CONTROL_REQUEST_HEADERS) {
            h.insert(header::ACCESS_CONTROL_ALLOW_HEADERS, wanted.clone());
        }
        return with_cors(app, res);
    }

    let res = match dispatch(app, &mut req, id).await {
        Err(res) => res,
        Ok(()) => {
            if head {
                *req.method_mut() = Method::GET;
            }
            next.run(req).await
        }
    };
    with_cors(app, finish(res, head, is_get, conditional).await)
}

/// Parses the body and prepares the path for the router.
async fn dispatch(app: &App, req: &mut Request, id: &str) -> Result<(), Response> {
    let body = std::mem::take(req.body_mut());
    let (parsed, rest) = parse_body(req.headers(), body).await?;
    *req.body_mut() = rest;
    let original = req.uri().clone();
    if in_prefix(original.path(), "/api") {
        let shown = parsed.as_ref().map_or(Value::Null, redact);
        tracing::info!("-> {} {original} requestId={id} body={shown}", req.method());
        if let Some(bad) = undecodable(original.path()) {
            return Err(ApiError::bad_request(format!("Failed to decode param '{bad}'")).into_response());
        }
        if let Some(uri) = normalize(&original) {
            *req.uri_mut() = uri;
        }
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

/// The Express ETag of a file: size and time of change in milliseconds, both in hex.
fn file_etag(file: &FsPath) -> Option<String> {
    let data = file.metadata().ok()?;
    let changed = data.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?;
    // Node rounds the time to the nearest millisecond.
    Some(format!("W/\"{:x}-{:x}\"", data.len(), (changed.as_micros() + 500) / 1000))
}

/// Whether the client already has the version with this ETag.
fn is_current(conditional: Option<&HeaderValue>, tag: &str) -> bool {
    let bare = tag.trim_start_matches("W/");
    conditional
        .and_then(|v| v.to_str().ok())
        .is_some_and(|given| given == "*" || given.split(',').any(|t| t.trim().trim_start_matches("W/") == bare))
}

async fn serve_file(file: &FsPath, mut req: Request) -> Response {
    let tag = file_etag(file);
    // `ServeFile` has its own ETag format, so the comparison is done here.
    let conditional = req.headers_mut().remove(header::IF_NONE_MATCH);
    if conditional.is_some() {
        req.headers_mut().remove(header::IF_MODIFIED_SINCE);
    }
    let unchanged = tag.as_deref().is_some_and(|tag| is_current(conditional.as_ref(), tag));
    // The page is the answer to every method.
    if req.method() != Method::HEAD {
        *req.method_mut() = Method::GET;
    }
    match ServeFile::new(file).oneshot(req).await {
        Ok(res) => {
            let mut res = res.map(AxumBody::new).into_response();
            if let Some(tag) = tag.and_then(|t| HeaderValue::from_str(&t).ok()) {
                res.headers_mut().insert(header::ETAG, tag);
            }
            res.headers_mut().insert(header::CACHE_CONTROL, HeaderValue::from_static("public, max-age=0"));
            let kind = res.headers().get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()).unwrap_or_default();
            if matches!(kind, "text/html" | "text/css" | "text/javascript" | "text/plain" | "application/manifest+json")
            {
                let kind = HeaderValue::from_str(&format!("{kind}; charset=utf-8"));
                if let Ok(kind) = kind {
                    res.headers_mut().insert(header::CONTENT_TYPE, kind);
                }
            }
            if res.status() == StatusCode::RANGE_NOT_SATISFIABLE {
                let mut told = reply(res.status(), &json!({ "statusCode": 416, "message": "Range Not Satisfiable" }));
                res.headers_mut().remove(header::CONTENT_LENGTH);
                res.headers_mut().remove(header::CONTENT_TYPE);
                told.headers_mut().extend(std::mem::take(res.headers_mut()));
                return told;
            }
            if unchanged {
                for name in [header::CONTENT_TYPE, header::CONTENT_LENGTH, header::CONTENT_RANGE] {
                    res.headers_mut().remove(name);
                }
                *res.status_mut() = StatusCode::NOT_MODIFIED;
                *res.body_mut() = AxumBody::empty();
            }
            res
        }
        Err(never) => match never {},
    }
}

fn with_cors(app: &App, mut res: Response) -> Response {
    let h = res.headers_mut();
    if let Ok(origin) = HeaderValue::from_str(&app.cfg.cors_origin) {
        h.insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, origin);
    }
    h.insert(header::ACCESS_CONTROL_ALLOW_CREDENTIALS, HeaderValue::from_static("true"));
    h.entry(header::VARY).or_insert(HeaderValue::from_static("Origin"));
    res
}

/// Adds the ETag, answers 304 to a matching conditional GET, and drops the body for HEAD.
async fn finish(res: Response, head: bool, is_get: bool, conditional: Option<HeaderValue>) -> Response {
    let taggable = res
        .headers()
        .get(header::CONTENT_TYPE)
        .is_some_and(|v| v.as_bytes().starts_with(b"application/json") || v.as_bytes().starts_with(b"text/html"))
        && !res.headers().contains_key(header::ETAG)
        && res.headers().get(header::CONTENT_SECURITY_POLICY).is_none();
    if !taggable && !head {
        return res;
    }
    let (mut parts, body) = res.into_parts();
    if parts.headers.get(header::CONTENT_TYPE).is_some_and(|v| v == "application/json") {
        parts.headers.insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));
    }
    let bytes = to_bytes(body, usize::MAX).await.unwrap_or_default();
    if taggable {
        let tag = etag(&bytes);
        let matches = is_current(conditional.as_ref(), &tag);
        if let Ok(v) = HeaderValue::from_str(&tag) {
            parts.headers.insert(header::ETAG, v);
        }
        if matches && is_get && parts.status.is_success() {
            parts.status = StatusCode::NOT_MODIFIED;
            parts.headers.remove(header::CONTENT_TYPE);
            parts.headers.remove(header::CONTENT_LENGTH);
            return Response::from_parts(parts, AxumBody::empty());
        }
    }
    if head {
        // A file reply to HEAD has its length already, and no body to measure.
        parts.headers.entry(header::CONTENT_LENGTH).or_insert(bytes.len().into());
        return Response::from_parts(parts, AxumBody::empty());
    }
    Response::from_parts(parts, AxumBody::from(bytes))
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
    fn etag_matches_express() {
        // node -p "require('etag')('{\"status\":\"ok\"}', {weak: true})"
        assert_eq!(etag(br#"{"status":"ok"}"#), "W/\"f-VaSQ4oDUiZblZNAEkkN+sX+q3Sg\"");
    }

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
