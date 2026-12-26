//! HTTP client for the expense tracker API.

use reqwest::{Method, Url};
use serde_json::Value;

use crate::js;

const DEFAULT_BASE_URL: &str = "http://localhost:3000/api/v1";
const NO_SECRET: &str = "MCP_BYPASS_SECRET is not set. In Claude Code, copy mcp-server-rust/.env.example to mcp-server-rust/.env \
and fill it in. In Claude Desktop, set it in the extension settings. Either way it must match \
MCP_LOCAL_BYPASS_SECRET in backend-rust/.env.";

/// Reads the settings of `ApiClient` from the environment.
fn setting(name: &str) -> Option<String> {
    std::env::var(name).ok()
}

pub struct ApiClient {
    base_url: String,
    secret: Option<String>,
    http: reqwest::Client,
}

pub type Query = Vec<(String, String)>;

impl ApiClient {
    pub fn new(base_url: &str, secret: Option<String>) -> Self {
        ApiClient {
            base_url: base_url.trim_end_matches('/').to_string(),
            secret: secret.filter(|s| !s.is_empty()),
            http: reqwest::Client::new(),
        }
    }

    pub fn from_env() -> Self {
        let base_url = setting("EXPENSE_API_BASE_URL");
        Self::new(base_url.as_deref().unwrap_or(DEFAULT_BASE_URL), setting("MCP_BYPASS_SECRET"))
    }

    /// Scheme, host and port: for paths taken straight from the OpenAPI document.
    fn origin(&self) -> Result<String, String> {
        let url = Url::parse(&self.base_url).map_err(|_| "Invalid URL".to_string())?;
        Ok(url.origin().ascii_serialization())
    }

    /// `path` is relative to the base URL.
    pub async fn request(
        &self,
        method: Method,
        path: &str,
        query: Query,
        body: Option<Value>,
    ) -> Result<Option<Value>, String> {
        self.send(method, format!("{}{path}", self.base_url), query, body).await
    }

    /// `path` is the full path on the server, e.g. `/api/v1/expenses`.
    pub async fn request_by_path(
        &self,
        method: Method,
        path: &str,
        query: Query,
        body: Option<Value>,
    ) -> Result<Option<Value>, String> {
        self.send(method, format!("{}{path}", self.origin()?), query, body).await
    }

    pub async fn openapi_document(&self) -> Result<Value, String> {
        let url = format!("{}/api/docs-json", self.origin()?);
        let response = self.http.get(&url).send().await.map_err(|_| "fetch failed".to_string())?;
        let status = response.status();
        if !status.is_success() {
            return Err(format!("Failed to fetch OpenAPI spec from {url}: HTTP {}", status.as_u16()));
        }
        js::parse(&response.text().await.map_err(|_| "terminated".to_string())?)
    }

    fn unreachable(&self, cause: &str) -> String {
        format!(
            "Could not reach the expense tracker API at {}. Is the backend running (cd backend && npm run start:dev)? ({cause})",
            self.base_url
        )
    }

    async fn send(
        &self,
        method: Method,
        url: String,
        query: Query,
        body: Option<Value>,
    ) -> Result<Option<Value>, String> {
        let mut url = Url::parse(&url).map_err(|_| "Invalid URL".to_string())?;
        if !query.is_empty() {
            url.query_pairs_mut().extend_pairs(query);
        }
        let secret = self.secret.as_deref().ok_or_else(|| self.unreachable(NO_SECRET))?;
        let mut request = self
            .http
            .request(method, url)
            .header("Content-Type", "application/json")
            .header("x-mcp-bypass-secret", secret);
        if let Some(body) = body {
            request = request.body(js::stringify(&body));
        }
        let response = request.send().await.map_err(|_| self.unreachable("fetch failed"))?;
        let status = response.status();
        let text = response.text().await.map_err(|_| "terminated".to_string())?;
        let data = if text.is_empty() { None } else { Some(js::parse(&text)?) };
        if status.is_success() {
            return Ok(data);
        }
        Err(match data.as_ref().and_then(|d| d.get("message")) {
            Some(Value::Array(parts)) => parts.iter().map(js::string).collect::<Vec<_>>().join("; "),
            Some(message) if !message.is_null() => js::string(message),
            _ => status.canonical_reason().unwrap_or_default().to_string(),
        })
    }
}
