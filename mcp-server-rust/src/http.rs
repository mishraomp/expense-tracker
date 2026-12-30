//! MCP over HTTP: `/mcp` answers each POST by itself, without sessions, and
//! `/health` is for the container health check.

use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Instant;

use axum::Router;
use axum::extract::{ConnectInfo, Request, State};
use axum::http::{HeaderMap, Method, StatusCode};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use reqwest::Url;
use rmcp::transport::streamable_http_server::session::never::NeverSessionManager;
use rmcp::transport::streamable_http_server::{StreamableHttpServerConfig, StreamableHttpService};
use serde_json::{Map, Value, json};
use tokio::net::TcpListener;

use crate::log::log;
use crate::protocol::{Handler, Source};

const DEFAULT_HOSTS: [&str; 4] = ["localhost", "127.0.0.1", "[::1]", "mcp-expense-tracker.ishaaniconsulting.ca"];
const DEFAULT_ORIGINS: [&str; 6] =
    ["localhost", "127.0.0.1", "[::1]", "mcp-expense-tracker.ishaaniconsulting.ca", "claude.ai", "claude.com"];
const MAX_BODY: usize = 100 * 1024;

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

pub fn router(source: Source, settings: Settings) -> Router {
    // `guard` checks hosts and origins for every route, so the SDK's own check is off.
    let mut config =
        StreamableHttpServerConfig::default().disable_allowed_hosts().with_max_request_body_bytes(MAX_BODY);
    config.legacy_session_mode = false;
    let source = Arc::new(source);
    let mcp = StreamableHttpService::new(
        move || Ok(Handler::new(source.clone())),
        Arc::new(NeverSessionManager::default()),
        config,
    );
    Router::new()
        .route_service("/mcp", mcp)
        .route("/health", get(|| async { "ok" }))
        .layer(middleware::from_fn_with_state(Arc::new(settings), guard))
}

/// Refuses foreign hosts and origins, and logs the request once its answer starts.
async fn guard(State(settings): State<Arc<Settings>>, request: Request, next: Next) -> Response {
    if let Some(reason) = settings.refusal(request.headers()) {
        return (StatusCode::FORBIDDEN, reason).into_response();
    }
    let peer = request.extensions().get::<ConnectInfo<SocketAddr>>().map(|info| info.0);
    let access = Access::new(request.method(), request.uri().path(), request.headers(), peer);
    let response = next.run(request).await;
    access.write(response.status());
    response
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

/// The log line of one request, written when its answer is complete.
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
