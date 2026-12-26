use axum::{body::Body, http::Request};
use expense_tracker_api::auth::set_password;
use serde_json::{Value, json};

use crate::support::{ALICE, Answer, Api, SECRET};

const PASSWORD: &str = "correct horse battery";
const EMAIL: &str = "alice@example.com";
const HOST: (&str, &str) = ("host", "localhost:5173");
const ORIGIN: (&str, &str) = ("origin", "http://localhost:5173");

async fn send(api: &Api, method: &str, path: &str, headers: &[(&str, &str)], body: Option<Value>) -> Answer {
    let mut req = Request::builder().method(method).uri(format!("/api/v1{path}"));
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let req = match body {
        Some(b) => req.header("content-type", "application/json").body(Body::from(b.to_string())),
        None => req.body(Body::empty()),
    };
    api.send(req.unwrap()).await
}

async fn login(api: &Api, email: &str, password: &str) -> Answer {
    send(api, "POST", "/auth/login", &[HOST, ORIGIN], Some(json!({ "email": email, "password": password }))).await
}

async fn ready() -> Api {
    let api = Api::new().await;
    set_password(&api.db, EMAIL, PASSWORD, false).await.unwrap();
    api
}

/// The `name=value` part of the cookie that the answer sets.
fn cookie(answer: &Answer) -> String {
    let all = answer.headers["set-cookie"].to_str().unwrap();
    all.split(';').next().unwrap().to_owned()
}

#[tokio::test]
async fn login_gives_a_session_and_logout_ends_it() {
    let api = ready().await;
    let answer = login(&api, " Alice@Example.com ", PASSWORD).await;
    assert_eq!((answer.status, &answer.body["email"]), (200, &json!(EMAIL)), "{}", answer.body);
    let set = answer.headers["set-cookie"].to_str().unwrap();
    for part in ["; HttpOnly", "; SameSite=Strict", "; Path=/api", "; Max-Age=2592000"] {
        assert!(set.contains(part), "{part} in {set}");
    }
    assert!(!set.contains("Secure"));

    let cookie = cookie(&answer);
    let other = format!("a=b; {cookie}; c=d");
    let tags = send(&api, "GET", "/tags", &[("cookie", &other)], None).await;
    assert_eq!((tags.status, tags.body.as_array().unwrap().len()), (200, 3));
    assert_eq!(send(&api, "GET", "/auth/me", &[("cookie", &cookie)], None).await.body["email"], EMAIL);
    // The table does not hold the cookie value.
    let token = cookie.split_once('=').unwrap().1;
    let same = format!("SELECT count(*) FROM user_sessions WHERE token_hash = convert_to('{token}', 'UTF8')");
    assert_eq!(api.value(&same).await, "0");

    let out = send(&api, "POST", "/auth/logout", &[HOST, ORIGIN, ("cookie", &cookie)], None).await;
    assert!(out.status == 200 && out.headers["set-cookie"].to_str().unwrap().contains("Max-Age=0"));
    assert_eq!(send(&api, "GET", "/tags", &[("cookie", &cookie)], None).await.status, 401);
}

#[tokio::test]
async fn https_only_cookie_is_a_setting() {
    let api = Api::with(|c| c.cookie_secure = true).await;
    set_password(&api.db, EMAIL, PASSWORD, false).await.unwrap();
    let answer = login(&api, EMAIL, PASSWORD).await;
    assert!(answer.headers["set-cookie"].to_str().unwrap().ends_with("; Secure"));
}

#[tokio::test]
async fn wrong_details_get_one_and_the_same_answer() {
    let api = ready().await;
    // Bob exists, but has no password.
    for (email, password) in [(EMAIL, "wrong password"), ("bob@example.com", PASSWORD), ("nobody@x.com", PASSWORD)] {
        let answer = login(&api, email, password).await;
        assert_eq!((answer.status, answer.message().as_str()), (401, "Wrong email or password"), "{email}");
        assert!(!answer.headers.contains_key("set-cookie"));
    }
    for body in [json!({}), json!({ "email": EMAIL }), json!({ "email": EMAIL, "password": 1 }), json!([])] {
        assert_eq!(send(&api, "POST", "/auth/login", &[HOST, ORIGIN], Some(body)).await.status, 400);
    }
}

#[tokio::test]
async fn guessing_has_to_wait_and_open_sessions_continue() {
    let api = ready().await;
    let cookie = cookie(&login(&api, EMAIL, PASSWORD).await);
    for _ in 0..5 {
        assert_eq!(login(&api, EMAIL, "wrong password").await.status, 401);
    }
    let answer = login(&api, EMAIL, PASSWORD).await;
    assert_eq!(answer.status, 429, "{}", answer.body);
    assert_eq!(send(&api, "GET", "/tags", &[("cookie", &cookie)], None).await.status, 200);
    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
    assert_eq!(login(&api, EMAIL, PASSWORD).await.status, 200);
    // A correct password starts the count again.
    assert_eq!(login(&api, EMAIL, "wrong password").await.status, 401);
    assert_eq!(login(&api, EMAIL, PASSWORD).await.status, 200);
}

#[tokio::test]
async fn sessions_end_with_time_and_with_a_new_password() {
    let api = ready().await;
    let first = cookie(&login(&api, EMAIL, PASSWORD).await);
    api.sql("UPDATE user_sessions SET expires_at = now() - interval '1 second'").await;
    assert_eq!(send(&api, "GET", "/tags", &[("cookie", &first)], None).await.status, 401);
    let second = cookie(&login(&api, EMAIL, PASSWORD).await);
    assert_eq!(api.value("SELECT count(*) FROM user_sessions").await, "1");

    set_password(&api.db, EMAIL, "a different password", false).await.unwrap();
    assert_eq!(send(&api, "GET", "/tags", &[("cookie", &second)], None).await.status, 401);
    assert_eq!(login(&api, EMAIL, PASSWORD).await.status, 401);
    assert_eq!(login(&api, EMAIL, "a different password").await.status, 200);
}

#[tokio::test]
async fn changes_from_a_different_origin_are_refused() {
    let api = ready().await;
    let cookie = cookie(&login(&api, EMAIL, PASSWORD).await);
    let new = || Some(json!({ "name": "From elsewhere" }));
    // A different port of localhost is the same "site", so the browser sends the cookie.
    let cases: [&[(&str, &str)]; 4] = [
        &[HOST, ("origin", "http://localhost:3001")],
        &[HOST, ("origin", "https://evil.example")],
        &[HOST, ("origin", "null")],
        &[HOST],
    ];
    for headers in cases {
        let mut headers = headers.to_vec();
        let login = json!({ "email": EMAIL, "password": PASSWORD });
        assert_eq!(send(&api, "POST", "/auth/login", &headers, Some(login)).await.status, 403, "{headers:?}");
        headers.push(("cookie", &cookie));
        assert_eq!(send(&api, "POST", "/tags", &headers, new()).await.status, 403, "{headers:?}");
        assert_eq!(send(&api, "POST", "/auth/logout", &headers, None).await.status, 403, "{headers:?}");
    }
    let own = send(&api, "POST", "/tags", &[HOST, ORIGIN, ("cookie", &cookie)], new()).await;
    assert_eq!(own.status, 201, "{}", own.body);
}

#[tokio::test]
async fn many_logins_at_the_same_time_all_work() {
    let api = ready().await;
    let (a, b, c, d) = tokio::join!(
        login(&api, EMAIL, PASSWORD),
        login(&api, EMAIL, PASSWORD),
        login(&api, EMAIL, PASSWORD),
        login(&api, EMAIL, PASSWORD)
    );
    assert_eq!([a.status, b.status, c.status, d.status], [200; 4]);
    assert_eq!(api.value("SELECT count(DISTINCT token_hash) FROM user_sessions").await, "4");
}

#[tokio::test]
async fn set_password_never_adds_a_user_by_accident() {
    let api = Api::new().await;
    let count = "SELECT count(*) FROM users";
    assert!(set_password(&api.db, EMAIL, "too short", false).await.unwrap_err().contains("at least 12"));
    assert!(set_password(&api.db, EMAIL, &"x".repeat(1025), false).await.unwrap_err().contains("at most"));
    assert!(set_password(&api.db, "new@example.com", PASSWORD, false).await.unwrap_err().contains("no user"));
    assert_eq!(api.value(count).await, "2");
    set_password(&api.db, "new@example.com", PASSWORD, true).await.unwrap();
    assert_eq!(api.value(count).await, "3");
    set_password(&api.db, EMAIL, PASSWORD, true).await.unwrap();
    assert_eq!(api.value(count).await, "3");
    let owner =
        format!("SELECT count(*) FROM user_credentials WHERE user_id = '{ALICE}' AND password_hash LIKE '$argon2id$%'");
    assert_eq!(api.value(&owner).await, "1");
}

#[test]
fn sign_in_routes_do_not_become_mcp_tools() {
    let api: Value = serde_json::from_str(include_str!("../../openapi.json")).unwrap();
    assert!(!api["paths"].as_object().unwrap().keys().any(|p| p.contains("/auth/")));
}

const NOT_SIGNED_IN: &str = "Not signed in";

#[tokio::test]
async fn bypass_accepts_the_matching_secret() {
    let api = Api::new().await;
    assert_eq!(send(&api, "GET", "/tags", &[("x-mcp-bypass-secret", SECRET)], None).await.status, 200);
    // It needs no origin, because it is not a browser.
    let new = Some(json!({ "name": "From MCP" }));
    assert_eq!(send(&api, "POST", "/tags", &[("x-mcp-bypass-secret", SECRET)], new).await.status, 201);
}

#[tokio::test]
async fn bypass_falls_through_to_the_session_check() {
    let api = Api::new().await;
    let cases: [&[(&str, &[u8])]; 5] = [
        &[],
        &[("x-mcp-bypass-secret", b"wrong")],
        &[("x-mcp-bypass-secret", b"")],
        &[("x-mcp-bypass-secret", b"\xff\xfe")],
        &[("authorization", b"Bearer abc")],
    ];
    for headers in cases {
        let mut req = Request::builder().uri("/api/v1/tags");
        for (k, v) in headers {
            req = req.header(*k, *v);
        }
        let answer = api.send(req.body(Body::empty()).unwrap()).await;
        assert_eq!((answer.status, answer.message().as_str()), (401, NOT_SIGNED_IN), "{headers:?}");
    }
    let made_up = [("cookie", "expense_tracker_session=made-up")];
    assert_eq!(send(&api, "GET", "/tags", &made_up, None).await.status, 401);
    let api = Api::with(|c| c.bypass_secret = None).await;
    let answer = send(&api, "GET", "/tags", &[("x-mcp-bypass-secret", "")], None).await;
    assert_eq!((answer.status, answer.message().as_str()), (401, NOT_SIGNED_IN));
}

#[tokio::test]
async fn bypass_needs_an_existing_user() {
    let api = Api::with(|c| c.bypass_email = Some("nobody@example.com".into())).await;
    let answer = send(&api, "GET", "/tags", &[("x-mcp-bypass-secret", SECRET)], None).await;
    assert_eq!(answer.status, 401);
    assert!(answer.message().contains("MCP bypass user 'nobody@example.com' not found"));
}
