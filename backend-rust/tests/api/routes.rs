use axum::{body::Body, http::Request};
use expense_tracker_api::http::OPENAPI;
use serde_json::json;

use crate::support::{Api, UNKNOWN};

#[tokio::test]
async fn tax_rates_are_the_system_default_for_a_user_without_their_own() {
    let api = Api::new().await;
    let answer = api.get("/tax-rates").await;
    assert_eq!((answer.status, answer.body), (200, json!({ "gstRate": 5, "pstRate": 7 })));
}

/// Every operation of the TypeScript backend's OpenAPI document has a route here.
#[tokio::test]
async fn every_documented_operation_is_routed() {
    let api = Api::new().await;
    let paths = OPENAPI["paths"].as_object().unwrap();
    let mut count = 0;
    for (path, operations) in paths {
        let path = path.trim_start_matches("/api/v1");
        let path: String = path
            .split('/')
            .map(|part| if part.starts_with('{') { UNKNOWN } else { part })
            .collect::<Vec<_>>()
            .join("/");
        for method in operations.as_object().unwrap().keys() {
            let method = method.to_uppercase();
            let answer = api.call(&method, &path, None).await;
            assert!(!answer.message().starts_with("Cannot "), "{method} {path} has no route");
            count += 1;
        }
    }
    assert!(count >= 51, "only {count} operations");
}

#[tokio::test]
async fn unknown_paths_say_what_was_asked() {
    let api = Api::new().await;
    let answer = api.get("/nope").await;
    assert_eq!(answer.status, 404);
    assert_eq!(answer.message(), "Cannot GET /api/v1/nope");
}

#[tokio::test]
async fn the_openapi_document_is_served() {
    let api = Api::new().await;
    let get = async |path: &str| api.send(Request::get(path).body(Body::empty()).unwrap()).await;
    let document = get("/api/docs-json").await;
    assert_eq!((document.status, document.body), (200, OPENAPI.clone()));
    assert_eq!(get("/api/docs").await.status, 404);
}

#[tokio::test]
async fn production_serves_the_frontend_and_its_routes() {
    // Any folder with an index.html will do, so the test makes one.
    let folder = std::env::temp_dir().join(format!("expense-frontend-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("index.html"), "home").unwrap();
    std::fs::write(folder.join("app.js"), "code").unwrap();
    let api = Api::with(|cfg| {
        cfg.production = true;
        cfg.frontend_path = folder.clone();
    })
    .await;
    let send = async |method: &str, path: &str| {
        api.send(Request::builder().method(method).uri(path).body(Body::empty()).unwrap()).await
    };
    for (method, path, status, text) in [
        ("GET", "/", 200, "home"),
        ("GET", "/expenses/1", 200, "home"),
        ("POST", "/expenses", 200, "home"),
        ("GET", "/app.js", 200, "code"),
        ("HEAD", "/app.js", 200, ""),
    ] {
        let answer = send(method, path).await;
        assert_eq!((answer.status, answer.body), (status, text.into()), "{method} {path}");
    }
    let missing = send("GET", "/nope.js").await;
    assert_eq!((missing.status, missing.message().as_str()), (404, "Cannot GET /nope.js"));
    assert_eq!(send("GET", "/..%2fsecret.txt").await.status, 403);
    let tags = send("GET", "/api/v1/tags").await;
    assert_eq!(tags.status, 401);
    assert!(!tags.headers.contains_key("content-security-policy"));
    let page = send("GET", "/").await;
    assert_eq!(page.headers["x-frame-options"], "SAMEORIGIN");
    let policy = page.headers["content-security-policy"].to_str().unwrap();
    assert_eq!(
        policy,
        "default-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; frame-ancestors 'self'; form-action 'self';"
    );
    std::fs::remove_dir_all(folder).unwrap();
}

#[tokio::test]
async fn deeply_nested_json_is_refused_without_sign_in() {
    let api = Api::new().await;
    for text in ["[".repeat(100_000), r#"{"a":"#.repeat(20_000)] {
        let req = Request::post("/api/v1/auth/login").header("content-type", "application/json");
        let answer = api.send(req.body(Body::from(text)).unwrap()).await;
        assert_eq!(answer.status, 400);
        assert!(answer.message().contains("recursion limit"), "{}", answer.body);
    }
}
