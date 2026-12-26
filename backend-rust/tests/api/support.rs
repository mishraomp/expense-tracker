//! Each test gets its own copy of a seeded template database, so tests can run side by side.
//!
//! `TEST_DATABASE_URL` names a PostgreSQL server that is only for tests. See README.md.

use std::path::Path;

use axum::{body::Body, http::Request};
use expense_tracker_api::{App, app_state, config::*, router};
use serde_json::Value;
use sha2::{Digest, Sha256};
use sqlx::{AssertSqlSafe, Connection, PgConnection, PgPool, postgres::PgConnectOptions};
use tower::ServiceExt;
use uuid::Uuid;

pub const SECRET: &str = "test-bypass-secret";
pub const ALICE: &str = "a0000000-0000-4000-8000-000000000001";
pub const FOOD: &str = "c0000000-0000-4000-8000-000000000003";
pub const HOME: &str = "c1000000-0000-4000-8000-000000000001";
pub const PETS: &str = "c1000000-0000-4000-8000-000000000002";
pub const GROCERIES: &str = "50000000-0000-4000-8000-000000000001";
pub const RESTAURANTS: &str = "50000000-0000-4000-8000-000000000002";
pub const REPAIRS: &str = "50000000-0000-4000-8000-000000000003";
pub const VET: &str = "50000000-0000-4000-8000-000000000005";
pub const COSTCO: &str = "70000000-0000-4000-8000-000000000001";
pub const WEEKLY: &str = "70000000-0000-4000-8000-000000000002";
pub const UNUSED: &str = "70000000-0000-4000-8000-000000000003";
pub const UNKNOWN: &str = "99999999-9999-4999-8999-999999999999";

/// Expense `n` of the seed data. 1 to 30 are complete, 90 has no subcategory, description or tag.
pub fn expense(n: u32) -> String {
    format!("e0000000-0000-4000-8000-0000000000{n:02}")
}

pub fn id(text: &str) -> Uuid {
    text.parse().unwrap()
}

fn server() -> PgConnectOptions {
    let url = std::env::var("TEST_DATABASE_URL")
        .unwrap_or_else(|_| "postgres://postgres:postgres@127.0.0.1:55432/postgres".into());
    url.parse().expect("TEST_DATABASE_URL is not valid")
}

/// Creates the template database from the migrations of the TypeScript backend, when they changed.
async fn template(admin: &mut PgConnection) -> String {
    let real: bool = sqlx::query_scalar("SELECT EXISTS (SELECT FROM pg_database WHERE datname = 'expense_tracker')")
        .fetch_one(&mut *admin)
        .await
        .unwrap();
    assert!(!real, "TEST_DATABASE_URL points to a server that has an expense_tracker database. Use a test server.");

    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<_> = std::fs::read_dir(root.join("migrations")).unwrap().map(|f| f.unwrap().path()).collect();
    files.sort();
    files.push(root.join("tests/fixtures/seed.sql"));
    let scripts: Vec<String> = files.iter().map(|f| std::fs::read_to_string(f).unwrap()).collect();
    let name = format!("rust_test_template_{}", &hex::encode(Sha256::digest(scripts.concat()))[..12]);

    sqlx::raw_sql("SELECT pg_advisory_lock(7301)").execute(&mut *admin).await.unwrap();
    let ready: Option<bool> = sqlx::query_scalar("SELECT datistemplate FROM pg_database WHERE datname = $1")
        .bind(&name)
        .fetch_optional(&mut *admin)
        .await
        .unwrap();
    if ready != Some(true) {
        let run = async |c: &mut PgConnection, sql: String| sqlx::raw_sql(AssertSqlSafe(sql)).execute(c).await;
        run(admin, format!("DROP DATABASE IF EXISTS {name}")).await.unwrap();
        run(admin, format!("CREATE DATABASE {name}")).await.unwrap();
        let mut db = PgConnection::connect_with(&server().database(&name)).await.unwrap();
        for (file, script) in files.iter().zip(scripts) {
            run(&mut db, script).await.unwrap_or_else(|e| panic!("{}: {e}", file.display()));
        }
        db.close().await.unwrap();
        // The mark says that the template is complete.
        run(admin, format!("ALTER DATABASE {name} IS_TEMPLATE true")).await.unwrap();
    }
    sqlx::raw_sql("SELECT pg_advisory_unlock(7301)").execute(&mut *admin).await.unwrap();
    name
}

pub struct Api {
    pub app: App,
    pub db: PgPool,
    name: String,
}

pub struct Answer {
    pub status: u16,
    pub headers: axum::http::HeaderMap,
    pub body: Value,
}

impl Answer {
    pub fn message(&self) -> String {
        match &self.body["message"] {
            Value::String(s) => s.clone(),
            other => other.to_string(),
        }
    }
    /// Checks that validation refused the request, with a message about each of these words.
    pub fn refuses(&self, words: &[&str]) {
        assert_eq!(self.status, 400, "{}", self.body);
        let list = self.body["message"].as_array().expect("a list of messages");
        for m in list {
            assert!(words.iter().any(|w| m.as_str().unwrap().contains(w)), "unexpected: {m}");
        }
        for w in words {
            assert!(list.iter().any(|m| m.as_str().unwrap().contains(w)), "nothing about {w} in {list:?}");
        }
    }
}

pub fn config() -> Config {
    Config {
        port: 0,
        production: false,
        cors_origin: "http://localhost:5173".into(),
        frontend_path: "no-frontend".into(),
        upload_dir: std::env::temp_dir().join("expense-tracker-rust-tests"),
        cookie_secure: false,
        bypass_secret: Some(SECRET.into()),
        bypass_email: Some("alice@example.com".into()),
        encryption_key: Some("test-key".into()),
        attachment_max_per_record: 5,
        attachment_max_bytes: 5_242_880,
        google: GoogleConfig {
            client_id: Some("client".into()),
            client_secret: Some("secret".into()),
            redirect_uri: Some("http://localhost:5173/oauth/callback".into()),
            root_folder: "ExpenseTracker".into(),
            // Nothing listens here: a test that needs Google starts a mock server.
            oauth_base: "http://127.0.0.1:1".into(),
            api_base: "http://127.0.0.1:1".into(),
        },
        cron_enabled: false,
        cron_orphan_scan: "0 0 * * 0".into(),
        cron_purge: "0 02 * * *".into(),
    }
}

impl Api {
    pub async fn new() -> Self {
        Self::with(|_| {}).await
    }

    pub async fn with(change: impl FnOnce(&mut Config)) -> Self {
        let mut admin = PgConnection::connect_with(&server()).await.unwrap_or_else(|e| {
            panic!("No test database: {e}. Start one or set TEST_DATABASE_URL; see backend-rust/README.md")
        });
        let template = template(&mut admin).await;
        let name = format!("rust_test_{}", Uuid::new_v4().simple());
        let create = format!("CREATE DATABASE {name} TEMPLATE {template}");
        sqlx::raw_sql(AssertSqlSafe(create)).execute(&mut admin).await.unwrap();
        admin.close().await.unwrap();
        let db = pool_options().max_connections(4).connect_with(server().database(&name)).await.unwrap();
        let mut cfg = config();
        change(&mut cfg);
        Self { app: app_state(db.clone(), cfg), db, name }
    }

    pub async fn send(&self, req: Request<Body>) -> Answer {
        let res = router(self.app.clone()).oneshot(req).await.unwrap();
        let status = res.status().as_u16();
        let headers = res.headers().clone();
        let data = axum::body::to_bytes(res.into_body(), usize::MAX).await.unwrap();
        let body = serde_json::from_slice(&data)
            .unwrap_or_else(|_| Value::String(data.iter().map(|b| char::from(*b)).collect()));
        Answer { status, headers, body }
    }

    pub async fn call(&self, method: &str, path: &str, body: Option<Value>) -> Answer {
        let req = Request::builder().method(method).uri(format!("/api/v1{path}")).header("x-mcp-bypass-secret", SECRET);
        let req = match body {
            Some(b) => req.header("content-type", "application/json").body(Body::from(b.to_string())),
            None => req.body(Body::empty()),
        };
        self.send(req.unwrap()).await
    }

    pub async fn get(&self, path: &str) -> Answer {
        self.call("GET", path, None).await
    }
    pub async fn post(&self, path: &str, body: Value) -> Answer {
        self.call("POST", path, Some(body)).await
    }
    pub async fn put(&self, path: &str, body: Value) -> Answer {
        self.call("PUT", path, Some(body)).await
    }
    pub async fn patch(&self, path: &str, body: Value) -> Answer {
        self.call("PATCH", path, Some(body)).await
    }
    pub async fn delete(&self, path: &str) -> Answer {
        self.call("DELETE", path, None).await
    }

    /// Sends one file and text fields as a form.
    pub async fn upload(
        &self,
        method: &str,
        path: &str,
        (field, name, mime): (&str, &str, &str),
        data: &[u8],
        fields: &[(&str, &str)],
    ) -> Answer {
        let mut body = Vec::new();
        for (k, v) in fields {
            body.extend(format!("--XX\r\nContent-Disposition: form-data; name=\"{k}\"\r\n\r\n{v}\r\n").into_bytes());
        }
        let head = format!(
            "--XX\r\nContent-Disposition: form-data; name=\"{field}\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n"
        );
        body.extend(head.into_bytes());
        body.extend(data);
        body.extend(b"\r\n--XX--\r\n");
        let req = Request::builder()
            .method(method)
            .uri(format!("/api/v1{path}"))
            .header("x-mcp-bypass-secret", SECRET)
            .header("content-type", "multipart/form-data; boundary=XX");
        self.send(req.body(Body::from(body)).unwrap()).await
    }

    pub async fn sql(&self, sql: &str) {
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned())).execute(&self.db).await.unwrap();
    }

    /// The first column of the first row, as text.
    pub async fn value(&self, sql: &str) -> String {
        let sql = format!("SELECT x::text FROM ({sql}) t(x)");
        let v: Option<String> = sqlx::query_scalar(AssertSqlSafe(sql)).fetch_one(&self.db).await.unwrap();
        v.unwrap_or_else(|| "null".into())
    }
}

impl Drop for Api {
    /// Removes the database, also after a failed test.
    fn drop(&mut self) {
        let sql = format!("DROP DATABASE IF EXISTS {} WITH (FORCE)", self.name);
        let done = std::thread::spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
            runtime.block_on(async {
                let mut c = PgConnection::connect_with(&server()).await?;
                sqlx::raw_sql(AssertSqlSafe(sql)).execute(&mut c).await?;
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>(())
            })
        });
        if !matches!(done.join(), Ok(Ok(()))) {
            eprintln!("could not remove the test database {}", self.name);
        }
    }
}
