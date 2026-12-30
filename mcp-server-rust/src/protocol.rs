//! The MCP methods this server has: it lists and calls tools. The SDK does the protocol.

use std::sync::Arc;

use rmcp::model::{
    CallToolRequestParams, CallToolResponse, CallToolResult, Implementation, ListToolsResult, PaginatedRequestParams,
    ResultType, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{ErrorData, RoleServer, ServerHandler};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::sync::{OnceCell, RwLock};

use crate::api_client::ApiClient;
use crate::curated::{self, Shared};
use crate::js;
use crate::openapi;
use crate::tools::ToolSet;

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

    fn version(&self) -> &'static str {
        match self {
            Source::OpenApi(_) => "1.0.0",
            Source::Curated(_) => "1.1.0",
        }
    }

    /// The tools. The OpenAPI document is read each time, so a new session
    /// sees the API as it is now; without it there are no tools.
    pub async fn tools(&self) -> ToolSet {
        let shared = match self {
            Source::Curated(shared) => return curated::tools(shared),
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
        tools
    }
}

/// One session: a stdio connection, or a single HTTP request.
#[derive(Clone)]
pub struct Handler {
    source: Arc<Source>,
    tools: Arc<OnceCell<ToolSet>>,
    /// Held by each tool call while it runs.
    pub running: Arc<RwLock<()>>,
}

impl Handler {
    pub fn new(source: Arc<Source>) -> Self {
        Handler { source, tools: Arc::default(), running: Arc::default() }
    }
}

/// A tool result or definition in the SDK's type.
fn typed<T: DeserializeOwned>(value: Value) -> Result<T, ErrorData> {
    serde_json::from_value(value).map_err(|e| ErrorData::internal_error(e.to_string(), None))
}

impl ServerHandler for Handler {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new("expense-tracker", self.source.version()))
    }

    async fn list_tools(
        &self,
        _: Option<PaginatedRequestParams>,
        _: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        let tools = self.tools.get_or_init(|| self.source.tools()).await;
        typed(json!({"tools": tools.definitions()}))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name.to_string();
        let mut arguments = request.arguments.map(Value::Object);
        // Clients may write a whole number as `10.0`.
        arguments.iter_mut().for_each(js::normalise);
        let (source, tools) = (self.source.clone(), self.tools.clone());
        let running = self.running.clone().read_owned().await;
        // In a task of its own: a client that hangs up must not stop a write half way.
        let task = tokio::spawn(async move {
            let _running = running;
            let tools = tools.get_or_init(|| source.tools()).await;
            tools.call(&name, arguments.as_ref()).await.ok_or(name)
        });
        let result = task.await.map_err(|e| ErrorData::internal_error(e.to_string(), None))?;
        let result = result.map_err(|name| ErrorData::invalid_params(format!("Tool {name} not found"), None))?;
        let mut result: CallToolResult = typed(result)?;
        result.result_type = Some(ResultType::COMPLETE);
        Ok(result.into())
    }
}
