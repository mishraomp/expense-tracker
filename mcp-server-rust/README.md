# Expense Tracker MCP server (Rust)

The MCP server of the expense tracker. It started as a port of a TypeScript server; the plan and the known differences are in [`../specs/rust-migration-plan.md`](../specs/rust-migration-plan.md).

There is one program with four commands:

| Command | Tools |
|---|---|
| `expense-tracker-mcp` or `… stdio` | One per API operation, from the API's OpenAPI document |
| `expense-tracker-mcp http` | The same, at `http://127.0.0.1:3400/mcp` |
| `expense-tracker-mcp extension` | The nine hand-written tools, for Claude Desktop |
| `expense-tracker-mcp healthcheck` | None. Asks the HTTP server for `/health` and exits with 0 or 1 |

## Set up

Copy `.env.example` to `.env` and fill it in. The program looks for `.env` in this folder when cargo built it, and next to itself otherwise. Variables in the environment win. `extension` reads no file: Claude Desktop passes the settings.

| Variable | Default | Purpose |
|---|---|---|
| `EXPENSE_API_BASE_URL` | `http://localhost:3000/api/v1` | The expense tracker API |
| `MCP_BYPASS_SECRET` | - | Must match `MCP_LOCAL_BYPASS_SECRET` in the API's settings |
| `PORT` | `3400` | HTTP only |
| `MCP_HTTP_HOST` | `127.0.0.1` | HTTP only. `0.0.0.0` in a container |
| `MCP_HTTP_ALLOWED_HOSTS`, `MCP_HTTP_ALLOWED_ORIGINS` | see `src/http.rs` | HTTP only. Comma-separated host names |

```powershell
cargo build --release
```

To use it in Claude Code over stdio, point the server's command at `target/release/expense-tracker-mcp.exe`.

## Claude Desktop extension

`manifest.json` describes a Windows binary extension. Packing it has not been tested.

```powershell
New-Item -ItemType Directory -Force staging/bin; Copy-Item manifest.json staging/; Copy-Item target/release/expense-tracker-mcp.exe staging/bin/
```

```powershell
npx @anthropic-ai/mcpb pack staging expense-tracker.mcpb
```

## Test

```powershell
cargo test
```

```powershell
cargo clippy --all-targets
```

The tests use a mock API. `tests/fixtures/*-tools.json` hold the expected tool lists. `openapi-tools.json` must match `../backend-rust/openapi.json`; update both when a route changes.

## Layout

| Path | Content |
|---|---|
| `src/protocol.rs` | JSON-RPC messages and MCP methods, for protocol 2025-11-25 and older and for 2026-07-28 |
| `src/stdio.rs`, `src/http.rs` | The two transports |
| `src/openapi.rs`, `src/curated.rs` | The two tool sets |
| `src/schema.rs` | Argument checks and JSON Schema |
| `src/api_client.rs`, `src/category_lookup.rs` | Calls to the API |
