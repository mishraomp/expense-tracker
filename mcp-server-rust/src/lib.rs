//! MCP server for the expense tracker. `protocol` answers JSON-RPC messages;
//! `stdio` and `http` carry them; `openapi` and `curated` supply the tools.

pub mod api_client;
pub mod category_lookup;
pub mod curated;
pub mod http;
pub mod js;
pub mod log;
pub mod openapi;
pub mod protocol;
pub mod schema;
pub mod stdio;
pub mod tools;
