//! JSON-RPC messages and the MCP methods this server has. Two generations of
//! the protocol are served: "legacy" (up to 2025-11-25, opened by `initialize`)
//! and "modern" (2026-07-28, where each request carries an envelope in `_meta`).

use std::sync::LazyLock;

use serde_json::{Map, Value, json};

use crate::api_client::ApiClient;
use crate::curated::{self, Shared};
use crate::openapi;
use crate::schema::{self, Kind, Schema, zod_message};
use crate::tools::ToolSet;

pub const MODERN: &str = "2026-07-28";
pub const LEGACY: [&str; 5] = ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05", "2024-10-07"];
pub const MAX_SUBSCRIPTIONS: usize = 1024;

const VERSION_KEY: &str = "io.modelcontextprotocol/protocolVersion";
const CLIENT_KEY: &str = "io.modelcontextprotocol/clientInfo";
const CAPABILITIES_KEY: &str = "io.modelcontextprotocol/clientCapabilities";
const LOG_LEVEL_KEY: &str = "io.modelcontextprotocol/logLevel";
const SERVER_KEY: &str = "io.modelcontextprotocol/serverInfo";
const SUBSCRIPTION_KEY: &str = "io.modelcontextprotocol/subscriptionId";

pub fn is_modern(version: &str) -> bool {
    version >= MODERN
}

#[derive(Debug, Clone, PartialEq)]
pub struct RpcError {
    pub code: i64,
    pub message: String,
    pub data: Option<Value>,
}

impl RpcError {
    pub fn new(code: i64, message: impl Into<String>) -> Self {
        RpcError { code, message: message.into(), data: None }
    }

    fn with(mut self, data: Value) -> Self {
        self.data = Some(data);
        self
    }

    pub fn unsupported_version(requested: &str) -> Self {
        RpcError::new(-32022, format!("Unsupported protocol version: {requested}"))
            .with(json!({"supported": [MODERN], "requested": requested}))
    }

    pub fn bad_envelope(issue: &EnvelopeIssue) -> Self {
        let text = format!("Invalid _meta envelope for protocol revision {MODERN}: {}: {}", issue.key, issue.problem);
        RpcError::new(-32602, text).with(json!({"envelope": {"key": issue.key, "problem": issue.problem}}))
    }

    pub fn missing_envelope_keys(header: &str, missing: &[String]) -> Self {
        let text = format!(
            "Invalid params: the MCP-Protocol-Version header names protocol revision {header}, but the request is \
             missing the required per-request envelope key(s): {}",
            missing.join(", ")
        );
        RpcError::new(-32602, text).with(json!({"envelope": {"missing": missing}}))
    }

    pub fn header_mismatch(header: &str, body: &str) -> Self {
        RpcError::new(-32020, format!("Bad Request: the request headers and body disagree: {body}"))
            .with(json!({"mismatch": {"header": header, "body": body}}))
    }

    fn to_json(&self) -> Value {
        let mut error = json!({"code": self.code, "message": self.message});
        if let Some(data) = &self.data {
            error["data"] = data.clone();
        }
        error
    }
}

pub type Reply = Result<Value, RpcError>;

/// The answer to request `id`.
pub fn answer(id: &Value, reply: Reply) -> Value {
    match reply {
        Ok(result) => json!({"result": result, "jsonrpc": "2.0", "id": id}),
        Err(error) => json!({"jsonrpc": "2.0", "id": id, "error": error.to_json()}),
    }
}

/// An error that the transport reports before a server sees the message.
pub fn edge_error(error: &RpcError, id: &Value) -> Value {
    json!({"jsonrpc": "2.0", "error": error.to_json(), "id": id})
}

#[derive(Debug, Clone)]
pub struct Request {
    pub id: Value,
    pub method: String,
    pub params: Option<Value>,
}

#[derive(Debug, Clone)]
pub enum Message {
    Request(Request),
    Notification { method: String, params: Option<Value> },
    Response,
}

fn is_id(value: &Value) -> bool {
    value.is_string() || value.is_i64() || value.is_u64()
}

/// `None` if the value is not a JSON-RPC message that MCP allows.
pub fn parse_message(value: &Value) -> Option<Message> {
    let map = value.as_object()?;
    let only = |allowed: &[&str]| map.keys().all(|key| allowed.contains(&key.as_str()));
    if map.get("jsonrpc")? != "2.0" {
        return None;
    }
    let id = map.get("id");
    if let Some(method) = map.get("method") {
        let method = method.as_str()?.to_string();
        let params = map.get("params").cloned();
        let meta = match &params {
            Some(params) => params.as_object()?.get("_meta"),
            None => None,
        };
        let progress_token = match meta {
            Some(meta) => meta.as_object()?.get("progressToken"),
            None => None,
        };
        if !progress_token.is_none_or(is_id) || !only(&["jsonrpc", "id", "method", "params"]) {
            return None;
        }
        return match id {
            Some(id) => is_id(id).then(|| Message::Request(Request { id: id.clone(), method, params })),
            None => Some(Message::Notification { method, params }),
        };
    }
    let is_result = map.get("result").is_some_and(Value::is_object) && id.is_some_and(is_id);
    let is_error = map.get("error").is_some_and(|e| e["code"].is_i64() && e["message"].is_string());
    let ok = (is_result && only(&["jsonrpc", "id", "result"]))
        || (is_error && id.is_none_or(is_id) && only(&["jsonrpc", "id", "error"]));
    ok.then_some(Message::Response)
}

#[derive(Debug, PartialEq)]
pub struct EnvelopeIssue {
    pub key: String,
    pub problem: String,
}

pub fn meta_of(params: Option<&Value>) -> Option<&Map<String, Value>> {
    params?.get("_meta")?.as_object()
}

/// Whether the message says which modern protocol version it uses.
pub fn has_claim(params: Option<&Value>) -> bool {
    meta_of(params).is_some_and(|meta| meta.contains_key(VERSION_KEY))
}

pub fn claimed_version(params: Option<&Value>) -> Option<&str> {
    meta_of(params)?.get(VERSION_KEY)?.as_str()
}

pub fn is_valid_modern_claim(params: Option<&Value>) -> bool {
    claimed_version(params).is_some_and(is_modern)
        && meta_of(params).is_some_and(|meta| envelope_issues(meta).is_empty())
}

fn implementation() -> Schema {
    schema::object(vec![
        ("name", schema::string()),
        ("title", schema::string().optional()),
        ("version", schema::string()),
        ("websiteUrl", schema::string().optional()),
        ("description", schema::string().optional()),
    ])
}

static ENVELOPE: LazyLock<Schema> = LazyLock::new(|| {
    let levels = ["debug", "info", "notice", "warning", "error", "critical", "alert", "emergency"];
    schema::loose_object(vec![
        (VERSION_KEY, schema::string()),
        (CLIENT_KEY, implementation().optional()),
        (CAPABILITIES_KEY, schema::loose_object(vec![])),
        (LOG_LEVEL_KEY, Schema::new(Kind::Enum(levels.map(String::from).to_vec())).optional()),
    ])
});

static INITIALIZE: LazyLock<Schema> = LazyLock::new(|| {
    in_params(schema::loose_object(vec![
        ("protocolVersion", schema::string()),
        ("capabilities", schema::loose_object(vec![])),
        ("clientInfo", implementation()),
    ]))
});

static LIST_TOOLS: LazyLock<Schema> =
    LazyLock::new(|| in_params(schema::loose_object(vec![("cursor", schema::string().optional())]).optional()));

static CALL_TOOL: LazyLock<Schema> = LazyLock::new(|| {
    in_params(schema::loose_object(vec![
        ("name", schema::string()),
        ("arguments", Schema::new(Kind::Record(Box::new(Schema::new(Kind::Unknown)))).optional()),
    ]))
});

static LISTEN: LazyLock<Schema> = LazyLock::new(|| {
    let flag = || Schema::new(Kind::Boolean).optional();
    schema::loose_object(vec![(
        "notifications",
        schema::object(vec![
            ("toolsListChanged", flag()),
            ("promptsListChanged", flag()),
            ("resourcesListChanged", flag()),
            ("resourceSubscriptions", schema::array(schema::string(), None, None).optional()),
        ]),
    )])
});

fn in_params(params: Schema) -> Schema {
    schema::object(vec![("params", params)])
}

/// Checks `params` and words a failure as the SDK does: the list of zod issues.
fn check_params(schema: &Schema, request: &Request) -> Result<(), String> {
    let mut wrapper = Map::new();
    if let Some(params) = &request.params {
        wrapper.insert("params".into(), params.clone());
    }
    schema.parse(Some(&Value::Object(wrapper))).map(drop).map_err(|issues| zod_message(&issues))
}

/// Everything wrong with an envelope; missing keys come first.
pub fn envelope_issues(meta: &Map<String, Value>) -> Vec<EnvelopeIssue> {
    let mut out: Vec<EnvelopeIssue> = [VERSION_KEY, CAPABILITIES_KEY]
        .into_iter()
        .filter(|key| !meta.contains_key(*key))
        .map(|key| EnvelopeIssue { key: key.into(), problem: "missing".into() })
        .collect();
    let missing = out.len();
    for issue in ENVELOPE.parse(Some(&Value::Object(meta.clone()))).err().into_iter().flatten() {
        let key = issue.path.join(".");
        if !out[..missing].iter().any(|known| known.key == key) {
            out.push(EnvelopeIssue { key, problem: issue.message });
        }
    }
    out
}

/// The envelope keys that a request with a modern version header lacks.
pub fn missing_envelope_keys(params: Option<&Value>) -> Vec<String> {
    let Some(meta) = meta_of(params) else { return vec!["_meta".into()] };
    let missing: Vec<String> =
        envelope_issues(meta).into_iter().filter(|i| i.problem == "missing").map(|i| i.key).collect();
    if missing.is_empty() { vec![VERSION_KEY.into()] } else { missing }
}

/// Where the tools come from.
pub enum Source {
    /// One tool per API operation, read from the OpenAPI document.
    OpenApi(Shared),
    /// The hand-written set of the Claude Desktop extension.
    Curated(Shared),
}

impl Source {
    pub fn openapi() -> Self {
        Source::OpenApi(Shared::new(ApiClient::from_env()))
    }

    pub fn curated() -> Self {
        Source::Curated(Shared::new(ApiClient::from_env()))
    }

    /// Builds a server. The OpenAPI document is read each time, so a new
    /// session sees the API as it is now; without it there are no tools.
    pub async fn server(&self) -> Server {
        let shared = match self {
            Source::Curated(shared) => return Server { version: "1.1.0", tools: curated::tools(shared) },
            Source::OpenApi(shared) => shared,
        };
        let mut tools = ToolSet::default();
        let registered = match shared.api.openapi_document().await {
            Ok(document) => openapi::register(&mut tools, &shared.api, &document),
            Err(error) => Err(error),
        };
        match registered {
            Ok(count) => eprintln!("[expense-tracker-mcp] Registered {count} additional tools from the OpenAPI spec."),
            Err(error) => eprintln!(
                "[expense-tracker-mcp] Could not load the OpenAPI spec — continuing with the curated tools only: {error}"
            ),
        }
        Server { version: "1.0.0", tools }
    }
}

pub struct Server {
    pub version: &'static str,
    pub tools: ToolSet,
}

fn method_not_found() -> RpcError {
    RpcError::new(-32601, "Method not found")
}

impl Server {
    fn info(&self) -> Value {
        json!({"name": "expense-tracker", "version": self.version})
    }

    fn capabilities(&self) -> Value {
        if self.tools.is_empty() { json!({}) } else { json!({"tools": {"listChanged": true}}) }
    }

    fn has_method(&self, method: &str, modern: bool) -> bool {
        match method {
            "tools/list" | "tools/call" => !self.tools.is_empty(),
            "initialize" | "ping" => !modern,
            "server/discover" => modern,
            _ => false,
        }
    }

    async fn call_tool(&self, request: &Request) -> Reply {
        check_params(&CALL_TOOL, request)
            .map_err(|text| RpcError::new(-32602, format!("Invalid tools/call request: {text}")))?;
        let params = request.params.as_ref().unwrap_or(&Value::Null);
        let name = params["name"].as_str().unwrap_or_default();
        let result = self.tools.call(name, params.get("arguments")).await;
        result.ok_or_else(|| RpcError::new(-32602, format!("Tool {name} not found")))
    }

    fn list_tools(&self, request: &Request) -> Reply {
        check_params(&LIST_TOOLS, request).map_err(|text| RpcError::new(-32603, text))?;
        Ok(json!({"tools": self.tools.definitions()}))
    }

    /// Answers a request of either generation.
    pub async fn reply(&self, request: &Request, modern: bool) -> Reply {
        if modern { self.modern(request).await } else { self.legacy(request).await }
    }

    /// Protocol 2025-11-25 or older.
    async fn legacy(&self, request: &Request) -> Reply {
        if !self.has_method(&request.method, false) {
            return Err(method_not_found());
        }
        match request.method.as_str() {
            "initialize" => {
                check_params(&INITIALIZE, request).map_err(|text| RpcError::new(-32603, text))?;
                let asked = request.params.as_ref().and_then(|p| p["protocolVersion"].as_str()).unwrap_or_default();
                let version = LEGACY.into_iter().find(|v| *v == asked).unwrap_or(LEGACY[0]);
                Ok(json!({
                    "protocolVersion": version,
                    "capabilities": self.capabilities(),
                    "serverInfo": self.info(),
                }))
            }
            "tools/list" => self.list_tools(request),
            "tools/call" => self.call_tool(request).await,
            _ => Ok(json!({})),
        }
    }

    /// Protocol 2026-07-28.
    async fn modern(&self, request: &Request) -> Reply {
        if !self.has_method(&request.method, true) {
            return Err(method_not_found());
        }
        self.check_envelope(request)?;
        let (mut result, cacheable) = match request.method.as_str() {
            "tools/list" => (self.list_tools(request)?, true),
            "tools/call" => (self.call_tool(request).await?, false),
            _ => (json!({"supportedVersions": [MODERN], "capabilities": self.capabilities()}), true),
        };
        result["resultType"] = json!("complete");
        if cacheable {
            result["ttlMs"] = json!(0);
            result["cacheScope"] = json!("private");
        }
        result["_meta"] = json!({SERVER_KEY: self.info()});
        Ok(result)
    }

    fn check_envelope(&self, request: &Request) -> Result<(), RpcError> {
        let keys = [VERSION_KEY, CLIENT_KEY, CAPABILITIES_KEY, LOG_LEVEL_KEY];
        let Some(meta) = meta_of(request.params.as_ref()).filter(|meta| keys.iter().any(|k| meta.contains_key(*k)))
        else {
            return Err(RpcError::new(
                -32602,
                format!(
                    "Request is missing the required _meta envelope for protocol revision {MODERN} \
                     ({VERSION_KEY}, {CAPABILITIES_KEY})"
                ),
            ));
        };
        ENVELOPE.parse(Some(&Value::Object(meta.clone()))).map(drop).map_err(|issues| {
            let texts: Vec<String> = issues.into_iter().map(|issue| issue.message).collect();
            let text = texts.join("; ");
            RpcError::new(-32602, format!("Invalid _meta envelope for protocol revision {MODERN}: {text}"))
        })
    }

    /// The part of a `subscriptions/listen` request that this server can honour.
    /// The tool list never changes within a session, so no event ever follows.
    pub fn honoured_subscriptions(&self, params: Option<&Value>) -> Result<Value, RpcError> {
        let filter = LISTEN.parse(params).map_err(|_| {
            RpcError::new(-32602, "Invalid params: 'notifications' is required and must be a valid SubscriptionFilter")
        })?;
        let tools = filter["notifications"]["toolsListChanged"] == true && !self.tools.is_empty();
        Ok(if tools { json!({"toolsListChanged": true}) } else { json!({}) })
    }

    /// The final answer to `subscriptions/listen`.
    pub fn subscription_end(&self, id: &Value) -> Value {
        json!({
            "jsonrpc": "2.0",
            "id": id,
            "result": {"resultType": "complete", "_meta": {SUBSCRIPTION_KEY: id, SERVER_KEY: self.info()}},
        })
    }
}

pub fn subscription_limit() -> RpcError {
    RpcError::new(-32603, "Subscription limit reached")
}

/// Confirms subscription `id`.
pub fn acknowledgement(id: &Value, honoured: &Value) -> Value {
    json!({
        "jsonrpc": "2.0",
        "method": "notifications/subscriptions/acknowledged",
        "params": {"notifications": honoured, "_meta": {SUBSCRIPTION_KEY: id}},
    })
}

/// Whether this is a well-formed `initialize` request.
pub fn is_valid_initialize(request: &Request) -> bool {
    request.method == "initialize" && check_params(&INITIALIZE, request).is_ok()
}
