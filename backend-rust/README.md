# Expense Tracker API (Rust)

The API of the expense tracker, written with axum and sqlx. It checks the password itself. It also serves the built frontend. It started as a port of a NestJS service; the plan and the known differences are in [`../specs/rust-migration-plan.md`](../specs/rust-migration-plan.md).

## Run

```powershell
cargo run
```

It reads `backend-rust/.env` and the shell. Variables in the shell win. Port 3000 must be free: stop the `api` container first, or set `PORT`.

| Variable | Default | Purpose |
|---|---|---|
| `COOKIE_SECURE` | off | `true` limits the session cookie to HTTPS. Set it when the app is not on localhost. |
| `ENABLE_CRON_JOBS` | off | `true` deletes expired removed attachments once a day. |

The database schema still comes from the Flyway migrations in `migrations/`. The program does not change the schema.

## Users

There is no sign-up page. These commands ask for the password, or read it from the input when there is no terminal. They need only the database settings.

| Command | Purpose |
|---|---|
| `expense-tracker-api set-password [email]` | Sets the password of a user and ends all open sessions of that user. The default is `MCP_LOCAL_BYPASS_USER_EMAIL`. |
| `expense-tracker-api create-user <email>` | The same, but adds the user first if necessary. |

## Health check

`expense-tracker-api healthcheck` asks a running server for `/health` and exits with 0 or 1. The container image has no shell, so use this command for its health check.

## Test

The tests need a PostgreSQL server that is only for tests. They stop if the server has an `expense_tracker` database.

```powershell
podman run -d --name expense-test-db -e POSTGRES_PASSWORD=postgres -p 127.0.0.1:55432:5432 postgres:19
```

```powershell
cargo test
```

`TEST_DATABASE_URL` selects a different server. The default is the one above. Google Drive is replaced by a mock server.

```powershell
cargo clippy --all-targets
```

```powershell
cargo fmt --check
```

## Layout

| Path | Content |
|---|---|
| `src/modules/` | One file per feature |
| `src/http.rs`, `src/validate.rs`, `src/error.rs` | Routing helpers, request checks and error replies |
| `src/js.rs` | JavaScript number, date and JSON behaviour that shows in replies |
| `src/auth.rs` | Passwords, sessions and the local MCP bypass. Its routes are not in `openapi.json`, so that they do not become MCP tools. |
| `openapi.json` | The document served at `/api/docs-json`. Edit it when a route changes: the MCP server builds its tools from it. |
