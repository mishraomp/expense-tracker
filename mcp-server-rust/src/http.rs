//! MCP over HTTP: `/mcp` answers each POST by itself, without sessions, and
//! `/health` is for the container health check.

use std::convert::Infallible;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::{ConnectInfo, Request as HttpRequest, State};
use axum::http::{HeaderMap, Method, StatusCode, header};
use axum::response::Response;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use futures_util::StreamExt;
use futures_util::stream::FuturesUnordered;
use reqwest::Url;
use serde_json::{Map, Value, json};
use tokio::net::TcpListener;
use tokio::sync::mpsc;

use crate::js;
use crate::log::log;
use crate::protocol::{self, Message, Request, RpcError, Source};

const DEFAULT_HOSTS: [&str; 4] = ["localhost", "127.0.0.1", "[::1]", "mcp-expense-tracker.ishaaniconsulting.ca"];
const DEFAULT_ORIGINS: [&str; 6] =
    ["localhost", "127.0.0.1", "[::1]", "mcp-expense-tracker.ishaaniconsulting.ca", "claude.ai", "claude.com"];
const MAX_BODY: usize = 100 * 1024;
const MAX_BATCH: usize = 100;
const KEEP_ALIVE: Duration = Duration::from_secs(15);

pub struct Settings {
    pub allowed_hosts: Vec<String>,
    pub allowed_origins: Vec<String>,
}

fn names(list: Option<String>, fallback: &[&str]) -> Vec<String> {
    let given: Vec<String> =
        list.iter().flat_map(|l| l.split(',')).map(str::trim).filter(|n| !n.is_empty()).map(String::from).collect();
    if given.is_empty() { fallback.iter().map(|n| n.to_string()).collect() } else { given }
}

impl Settings {
    pub fn new(hosts: Option<String>, origins: Option<String>) -> Self {
        Settings { allowed_hosts: names(hosts, &DEFAULT_HOSTS), allowed_origins: names(origins, &DEFAULT_ORIGINS) }
    }

    pub fn from_env() -> Self {
        Self::new(std::env::var("MCP_HTTP_ALLOWED_HOSTS").ok(), std::env::var("MCP_HTTP_ALLOWED_ORIGINS").ok())
    }

    /// Protects against DNS rebinding. `Some` is the reason for a refusal.
    fn refusal(&self, headers: &HeaderMap) -> Option<String> {
        let host = header(headers, "host").filter(|h| !h.is_empty());
        let Some(host) = host else { return Some("Missing Host header".into()) };
        match hostname(&format!("http://{host}")) {
            None => return Some(format!("Invalid Host header: {host}")),
            Some(name) if !self.allowed_hosts.contains(&name) => return Some(format!("Invalid Host: {name}")),
            Some(_) => {}
        }
        let origin = header(headers, "origin").filter(|o| !o.is_empty())?;
        match hostname(&origin) {
            None => Some(format!("Invalid Origin header: {origin}")),
            Some(name) if !self.allowed_origins.contains(&name) => Some(format!("Invalid Origin: {name}")),
            Some(_) => None,
        }
    }
}

fn hostname(url: &str) -> Option<String> {
    Url::parse(url).ok()?.host_str().filter(|h| !h.is_empty()).map(str::to_string)
}

/// The header's value; repeated headers are joined, as Node does.
fn header(headers: &HeaderMap, name: &str) -> Option<String> {
    let values: Vec<_> = headers.get_all(name).iter().map(|v| String::from_utf8_lossy(v.as_bytes())).collect();
    (!values.is_empty()).then(|| values.join(", "))
}

struct App {
    source: Source,
    settings: Settings,
    subscriptions: AtomicUsize,
}

pub fn router(source: Source, settings: Settings) -> Router {
    let app = App { source, settings, subscriptions: AtomicUsize::new(0) };
    Router::new().fallback(handle).with_state(Arc::new(app))
}

pub async fn serve(source: Source, host: &str, port: u16) -> std::io::Result<()> {
    let listener = TcpListener::bind((host.trim_matches(['[', ']']), port)).await?;
    eprintln!("[expense-tracker-mcp] HTTP server listening on http://{host}:{port}");
    let service = router(source, Settings::from_env()).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, service).with_graceful_shutdown(shutdown()).await
}

async fn shutdown() {
    let interrupt = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    {
        use tokio::signal::unix::{SignalKind, signal};
        let mut terminate = signal(SignalKind::terminate()).expect("a SIGTERM handler can be installed");
        tokio::select! { () = interrupt => {}, _ = terminate.recv() => {} }
    }
    #[cfg(not(unix))]
    interrupt.await;
}

fn respond(status: StatusCode, content_type: &str, body: impl Into<Body>) -> Response {
    let builder = Response::builder().status(status).header(header::CONTENT_TYPE, content_type);
    builder.body(body.into()).expect("the headers are valid")
}

fn json_response(status: StatusCode, body: &Value) -> Response {
    respond(status, "application/json", js::stringify(body))
}

fn rejection(status: StatusCode, error: RpcError, id: &Value) -> Response {
    json_response(status, &protocol::edge_error(&error, id))
}

/// A refusal that names no request.
fn refuse(status: StatusCode, code: i64, message: impl Into<String>) -> Response {
    rejection(status, RpcError::new(code, message), &Value::Null)
}

fn escape_html(text: &str) -> String {
    text.replace('&', "&amp;").replace('"', "&quot;").replace('\'', "&#39;").replace('<', "&lt;").replace('>', "&gt;")
}

/// The error page of Express.
fn html_error(status: StatusCode, message: &str) -> Response {
    let page = format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n<title>Error</title>\n</head>\n\
         <body>\n<pre>{}</pre>\n</body>\n</html>\n",
        escape_html(message)
    );
    let mut response = respond(status, "text/html; charset=utf-8", page);
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_SECURITY_POLICY, "default-src 'none'".parse().expect("a valid header"));
    headers.insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().expect("a valid header"));
    response
}

/// The media type and the charset of the request body.
fn content_type(headers: &HeaderMap) -> (String, Option<String>) {
    let value = header(headers, "content-type").unwrap_or_default().to_ascii_lowercase();
    let mut parts = value.split(';').map(str::trim);
    let media_type = parts.next().unwrap_or_default().to_string();
    let charset = parts.find_map(|p| p.strip_prefix("charset=")).map(|c| c.trim_matches('"').to_string());
    (media_type, charset)
}

/// Reads a JSON body. `Ok(None)`: the request has no JSON body.
async fn read_json(headers: &HeaderMap, body: Body) -> Result<Option<Value>, StatusCode> {
    let (media_type, charset) = content_type(headers);
    let has_body = headers.contains_key(header::CONTENT_LENGTH) || headers.contains_key(header::TRANSFER_ENCODING);
    if media_type != "application/json" || !has_body {
        return Ok(None);
    }
    if charset.is_some_and(|c| c != "utf-8") {
        return Err(StatusCode::UNSUPPORTED_MEDIA_TYPE);
    }
    let bytes = axum::body::to_bytes(body, MAX_BODY).await.map_err(|_| StatusCode::PAYLOAD_TOO_LARGE)?;
    if bytes.is_empty() {
        return Ok(Some(json!({})));
    }
    let text = String::from_utf8_lossy(&bytes);
    let value = js::parse(&text).map_err(|_| StatusCode::BAD_REQUEST)?;
    if value.is_object() || value.is_array() { Ok(Some(value)) } else { Err(StatusCode::BAD_REQUEST) }
}

/// The log line of one request, written when its answer is complete.
#[derive(Clone)]
struct Access {
    start: Instant,
    fields: Map<String, Value>,
}

impl Access {
    fn new(method: &Method, path: &str, headers: &HeaderMap, peer: Option<SocketAddr>) -> Self {
        let ip = header(headers, "cf-connecting-ip").or_else(|| peer.map(|p| p.ip().to_string()));
        let all: Map<String, Value> =
            headers.keys().map(|name| (name.to_string(), json!(header(headers, name.as_str())))).collect();
        let fields = [
            ("method", Some(json!(method.as_str()))),
            ("path", Some(json!(path))),
            ("status", Some(Value::Null)),
            ("durationMs", Some(Value::Null)),
            ("clientIp", ip.map(Value::from)),
            ("cfRay", header(headers, "cf-ray").map(Value::from)),
            ("accessUser", header(headers, "cf-access-authenticated-user-email").map(Value::from)),
            ("userAgent", header(headers, "user-agent").map(Value::from)),
            ("headers", Some(Value::Object(all))),
        ];
        let fields = fields.into_iter().filter_map(|(key, value)| Some((key.to_string(), value?))).collect();
        Access { start: Instant::now(), fields }
    }

    fn write(mut self, status: StatusCode) {
        self.fields["status"] = json!(status.as_u16());
        self.fields["durationMs"] = json!(self.start.elapsed().as_millis() as u64);
        log("http_request", Value::Object(self.fields));
    }
}

/// An answer, or an event stream that writes the log line itself when it ends.
enum Outcome {
    Done(Response),
    Stream(Response),
}

async fn handle(State(app): State<Arc<App>>, request: HttpRequest) -> Response {
    let peer = request.extensions().get::<ConnectInfo<SocketAddr>>().map(|info| info.0);
    let (parts, body) = request.into_parts();
    if let Some(reason) = app.settings.refusal(&parts.headers) {
        let mut response = refuse(StatusCode::FORBIDDEN, -32000, reason);
        let json = "application/json; charset=utf-8".parse().expect("a valid header");
        response.headers_mut().insert(header::CONTENT_TYPE, json);
        return response;
    }
    let body = match read_json(&parts.headers, body).await {
        Ok(body) => body,
        Err(status) => {
            let reason = status.canonical_reason().unwrap_or_default();
            eprintln!("Error reading the request body: {reason}");
            return html_error(status, reason);
        }
    };

    let path = parts.uri.path();
    let access = Access::new(&parts.method, path, &parts.headers, peer);
    let route = path.strip_suffix('/').unwrap_or(path).to_ascii_lowercase();
    let is_read = parts.method == Method::GET || parts.method == Method::HEAD;
    let response = match route.as_str() {
        "/mcp" => match mcp(app, &parts.method, &parts.headers, body, access.clone()).await {
            Outcome::Stream(response) => return response,
            Outcome::Done(response) => response,
        },
        "/health" if is_read => respond(StatusCode::OK, "text/plain; charset=utf-8", "ok"),
        "/health" if parts.method == Method::OPTIONS => {
            let mut response = respond(StatusCode::OK, "text/plain", "GET, HEAD");
            response.headers_mut().insert(header::ALLOW, "GET, HEAD".parse().expect("a valid header"));
            response.headers_mut().insert(header::X_CONTENT_TYPE_OPTIONS, "nosniff".parse().expect("a valid header"));
            response
        }
        _ => html_error(StatusCode::NOT_FOUND, &format!("Cannot {} {path}", parts.method)),
    };
    access.write(response.status());
    response
}

/// The MCP headers that must agree with the body.
struct McpHeaders {
    version: Option<String>,
    method: Option<String>,
    name: Option<String>,
}

impl McpHeaders {
    fn new(headers: &HeaderMap) -> Self {
        let get = |name| header(headers, name).map(|v| v.trim_matches([' ', '\t']).to_string());
        McpHeaders { version: get("mcp-protocol-version"), method: get("mcp-method"), name: get("mcp-name") }
    }

    fn modern_version(&self) -> Option<&str> {
        self.version.as_deref().filter(|v| protocol::is_modern(v))
    }

    fn check_version(&self, subject: &str, claimed: &str) -> Result<(), RpcError> {
        match &self.version {
            Some(version) if version != claimed => {
                let text = format!(
                    "the {subject} envelope names protocol version {claimed} but the MCP-Protocol-Version header names {version}"
                );
                Err(RpcError::header_mismatch(version, &text))
            }
            _ => Ok(()),
        }
    }

    fn check_method(&self, subject: &str, method: &str) -> Result<(), RpcError> {
        match &self.method {
            Some(named) if named != method => {
                let text = format!("the {subject} names method {method} but the Mcp-Method header names {named}");
                Err(RpcError::header_mismatch(named, &text))
            }
            _ => Ok(()),
        }
    }

    /// The headers that a modern request must have.
    fn check_present(&self, request: &Request, version: &str) -> Result<(), RpcError> {
        let missing = |text: String| Err(RpcError::header_mismatch("(missing)", &text));
        if self.version.is_none() {
            return missing(format!(
                "the body envelope names protocol version {version} but the required MCP-Protocol-Version header is absent"
            ));
        }
        if self.method.is_none() {
            return missing(format!(
                "the body names method {} but the required Mcp-Method header is absent",
                request.method
            ));
        }
        let field = match request.method.as_str() {
            "tools/call" | "prompts/get" => "name",
            "resources/read" => "uri",
            "tasks/get" | "tasks/update" | "tasks/cancel" => "taskId",
            _ => return Ok(()),
        };
        let value = request.params.as_ref().and_then(|p| p[field].as_str());
        let Some(name) = &self.name else {
            return match value {
                Some(value) => missing(format!(
                    "the body carries params.{field}=\"{value}\" but the required Mcp-Name header is absent"
                )),
                None => Ok(()),
            };
        };
        let Some(decoded) = decode_name(name) else {
            let text = "the Mcp-Name header carries an invalid Base64 sentinel value";
            return Err(RpcError::header_mismatch(name, text));
        };
        match value {
            Some(value) if value != decoded => {
                let text =
                    format!("the body carries params.{field}=\"{value}\" but the Mcp-Name header names \"{decoded}\"");
                Err(RpcError::header_mismatch(name, &text))
            }
            _ => Ok(()),
        }
    }
}

/// `=?base64?…?=` carries names that a header cannot hold.
fn decode_name(value: &str) -> Option<String> {
    match value.strip_prefix("=?base64?").and_then(|v| v.strip_suffix("?=")) {
        Some(encoded) => String::from_utf8(BASE64_STANDARD.decode(encoded).ok()?).ok(),
        None => Some(value.to_string()),
    }
}

/// How a POST body is to be served.
enum Route {
    Legacy(Vec<Message>),
    ModernRequest(Request, String),
    ModernNotification,
}

fn invalid(message: &str) -> RpcError {
    RpcError::new(-32600, message)
}

fn classify(headers: &McpHeaders, body: &Value) -> Result<Route, RpcError> {
    if let Value::Array(items) = body {
        if items.is_empty() {
            return Err(invalid("Bad Request: empty JSON-RPC batch"));
        }
        let mut messages = Vec::new();
        for item in items {
            if protocol::has_claim(item.get("params")) {
                return Err(invalid(
                    "Bad Request: JSON-RPC batches may not contain requests for protocol revision 2026-07-28 or later",
                ));
            }
            let message = protocol::parse_message(item);
            messages.push(message.ok_or_else(|| invalid("Bad Request: JSON-RPC batch contains an invalid message"))?);
        }
        return Ok(Route::Legacy(messages));
    }
    let message = protocol::parse_message(body)
        .ok_or_else(|| invalid("Bad Request: the request body is not a valid JSON-RPC message"))?;
    match &message {
        Message::Response => {}
        Message::Request(request) => {
            let params = request.params.as_ref();
            if request.method == "initialize" && !protocol::is_valid_modern_claim(params) {
                if let Some(version) = headers.modern_version() {
                    let text =
                        "an initialize request (legacy handshake) was sent with a modern MCP-Protocol-Version header";
                    return Err(RpcError::header_mismatch(version, text));
                }
            } else if let Some(meta) = protocol::meta_of(params).filter(|_| protocol::has_claim(params)) {
                if let Some(issue) = protocol::envelope_issues(meta).first() {
                    return Err(RpcError::bad_envelope(issue));
                }
                let claimed = protocol::claimed_version(params).unwrap_or("unknown");
                headers.check_version("body", claimed)?;
                headers.check_method("body", &request.method)?;
                return Ok(Route::ModernRequest(request.clone(), claimed.to_string()));
            } else if let Some(version) = headers.modern_version() {
                return Err(RpcError::missing_envelope_keys(version, &protocol::missing_envelope_keys(params)));
            }
        }
        Message::Notification { method, params } => {
            let params = params.as_ref();
            let version = if protocol::has_claim(params) {
                let Some(claimed) = protocol::claimed_version(params) else {
                    let issues = protocol::meta_of(params).map(protocol::envelope_issues).unwrap_or_default();
                    let issue = issues.iter().find(|i| i.key.ends_with("/protocolVersion"));
                    return Err(issue.map_or_else(|| invalid("Bad Request"), RpcError::bad_envelope));
                };
                headers.check_version("notification", claimed)?;
                claimed
            } else if let Some(version) = headers.modern_version() {
                version
            } else {
                return Ok(Route::Legacy(vec![message]));
            };
            if protocol::is_modern(version) {
                headers.check_method("notification body", method)?;
            }
            if version != protocol::MODERN {
                return Err(RpcError::unsupported_version(version));
            }
            return Ok(Route::ModernNotification);
        }
    }
    Ok(Route::Legacy(vec![message]))
}

/// The id that an error about `body` can name.
fn request_id(body: &Value) -> Value {
    let id = &body["id"];
    if body["method"].is_string() && (id.is_string() || id.is_number()) { id.clone() } else { Value::Null }
}

async fn mcp(app: Arc<App>, method: &Method, headers: &HeaderMap, body: Option<Value>, access: Access) -> Outcome {
    if method != Method::POST {
        return Outcome::Done(refuse(StatusCode::METHOD_NOT_ALLOWED, -32000, "Method not allowed."));
    }
    if content_type(headers).0 != "application/json" {
        let message = "Unsupported Media Type: Content-Type must be application/json";
        return Outcome::Done(refuse(StatusCode::UNSUPPORTED_MEDIA_TYPE, -32000, message));
    }
    let body = body.unwrap_or(Value::Null);
    let mcp_headers = McpHeaders::new(headers);
    match classify(&mcp_headers, &body) {
        Err(error) => Outcome::Done(rejection(StatusCode::BAD_REQUEST, error, &request_id(&body))),
        Ok(Route::ModernNotification) => Outcome::Done(accepted()),
        Ok(Route::ModernRequest(request, version)) => modern(app, &mcp_headers, request, &version, access).await,
        Ok(Route::Legacy(messages)) => legacy(app, headers, &mcp_headers, messages, access),
    }
}

fn accepted() -> Response {
    let mut response = Response::new(Body::empty());
    *response.status_mut() = StatusCode::ACCEPTED;
    response
}

async fn modern(app: Arc<App>, headers: &McpHeaders, request: Request, version: &str, access: Access) -> Outcome {
    let checked = if version == protocol::MODERN {
        headers.check_present(&request, version)
    } else {
        Err(RpcError::unsupported_version(version))
    };
    if let Err(error) = checked {
        return Outcome::Done(rejection(StatusCode::BAD_REQUEST, error, &request.id));
    }
    if request.method == "subscriptions/listen" {
        return listen(app, request, access).await;
    }
    // In a task of its own: a client that hangs up must not stop a write half way.
    let task = tokio::spawn(async move {
        let reply = app.source.server().await.reply(&request, true).await;
        let status = match &reply {
            Err(error) if error.code == -32601 => StatusCode::NOT_FOUND,
            _ => StatusCode::OK,
        };
        json_response(status, &protocol::answer(&request.id, reply))
    });
    Outcome::Done(
        task.await.unwrap_or_else(|_| refuse(StatusCode::INTERNAL_SERVER_ERROR, -32603, "Internal server error")),
    )
}

type Events = mpsc::UnboundedSender<Bytes>;

fn event(message: &Value) -> Bytes {
    format!("event: message\ndata: {}\n\n", js::stringify(message)).into()
}

/// An event stream, and the channel that feeds it.
fn stream() -> (Events, Response) {
    let (sender, receiver) = mpsc::unbounded_channel::<Bytes>();
    let events = futures_util::stream::unfold(receiver, |mut receiver| async move {
        let next = tokio::time::timeout(KEEP_ALIVE, receiver.recv()).await;
        let bytes = next.unwrap_or_else(|_| Some(Bytes::from_static(b": keepalive\n\n")))?;
        Some((Ok::<_, Infallible>(bytes), receiver))
    });
    let mut response = respond(StatusCode::OK, "text/event-stream", Body::from_stream(events));
    let headers = response.headers_mut();
    headers.insert(header::CACHE_CONTROL, "no-cache, no-transform".parse().expect("a valid header"));
    headers.insert("x-accel-buffering", "no".parse().expect("a valid header"));
    (sender, response)
}

fn legacy(
    app: Arc<App>,
    headers: &HeaderMap,
    mcp_headers: &McpHeaders,
    messages: Vec<Message>,
    access: Access,
) -> Outcome {
    let accept = header(headers, "accept").unwrap_or_default();
    if !accept.contains("application/json") || !accept.contains("text/event-stream") {
        let message = "Not Acceptable: Client must accept both application/json and text/event-stream";
        return Outcome::Done(refuse(StatusCode::NOT_ACCEPTABLE, -32000, message));
    }
    let bad = |code, message: String| Outcome::Done(refuse(StatusCode::BAD_REQUEST, code, message));
    if messages.len() > MAX_BATCH {
        return bad(-32600, format!("Invalid Request: Batch must not exceed {MAX_BATCH} messages"));
    }
    let total = messages.len();
    let requests: Vec<Request> = messages
        .into_iter()
        .filter_map(|message| match message {
            Message::Request(request) => Some(request),
            _ => None,
        })
        .collect();
    let handshake = requests.iter().any(protocol::is_valid_initialize);
    if handshake && total > 1 {
        return bad(-32600, "Invalid Request: Only one initialization request is allowed".into());
    }
    if let Some(version) = mcp_headers.version.as_deref().filter(|v| !handshake && !protocol::LEGACY.contains(v)) {
        let known = protocol::LEGACY.join(", ");
        return bad(
            -32000,
            format!("Bad Request: Unsupported protocol version: {version} (supported versions: {known})"),
        );
    }
    if requests.is_empty() {
        return Outcome::Done(accepted());
    }
    let (events, response) = stream();
    tokio::spawn(async move {
        let server = app.source.server().await;
        let answers =
            requests.iter().map(async |request| protocol::answer(&request.id, server.reply(request, false).await));
        let mut answers: FuturesUnordered<_> = answers.collect();
        while let Some(answer) = answers.next().await {
            // Nobody may be listening any more; the remaining calls still finish.
            let _ = events.send(event(&answer));
        }
        if !events.is_closed() {
            access.write(StatusCode::OK);
        }
    });
    Outcome::Stream(response)
}

/// Counts an open subscription for as long as it exists.
struct Subscription(Arc<App>);

impl Subscription {
    fn open(app: &Arc<App>) -> Option<Self> {
        let subscription = Subscription(app.clone());
        let before = app.subscriptions.fetch_add(1, Ordering::Relaxed);
        (before < protocol::MAX_SUBSCRIPTIONS).then_some(subscription)
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.0.subscriptions.fetch_sub(1, Ordering::Relaxed);
    }
}

async fn listen(app: Arc<App>, request: Request, access: Access) -> Outcome {
    let fail = |error| Outcome::Done(rejection(StatusCode::OK, error, &request.id));
    let Some(subscription) = Subscription::open(&app) else { return fail(protocol::subscription_limit()) };
    let server = app.source.server().await;
    let honoured = match server.honoured_subscriptions(request.params.as_ref()) {
        Ok(honoured) => honoured,
        Err(error) => return fail(error),
    };
    let (events, response) = stream();
    let _ = events.send(event(&protocol::acknowledgement(&request.id, &honoured)));
    if honoured == json!({}) {
        let _ = events.send(event(&server.subscription_end(&request.id)));
        access.write(StatusCode::OK);
    } else {
        // Nothing more to say: hold the stream open until the client leaves.
        tokio::spawn(async move {
            events.closed().await;
            drop(subscription);
        });
    }
    Outcome::Stream(response)
}
