//! MCP over stdin and stdout.

use std::sync::Arc;

use rmcp::ServiceExt;
use tokio::io::{AsyncRead, AsyncWrite};

use crate::protocol::{Handler, Source};

/// Serves until `input` ends. API calls that are still running then finish.
pub async fn serve(
    source: Source,
    input: impl AsyncRead + Send + Unpin + 'static,
    output: impl AsyncWrite + Send + Unpin + 'static,
) {
    let handler = Handler::new(Arc::new(source));
    let running = handler.running.clone();
    match handler.serve((input, output)).await {
        Ok(service) => {
            let _ = service.waiting().await;
        }
        Err(error) => eprintln!("[expense-tracker-mcp] {error}"),
    }
    drop(running.write().await);
}
