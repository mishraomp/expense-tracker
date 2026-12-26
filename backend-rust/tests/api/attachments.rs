use expense_tracker_api::{
    cron,
    http::UploadedFile,
    modules::{
        attachments::{self, Record, sha256_hex},
        bulk::{self, BulkFile},
        bulk_mapping::{Entry, suggest},
        drive, encryption, oauth,
    },
};
use serde_json::{Value, json};
use wiremock::{
    Mock, MockServer, Request, ResponseTemplate,
    matchers::{method, path, path_regex},
};

use crate::support::*;

/// Google with an account that has no folder yet. The first file gets the ID `file-1`, and so on.
async fn google() -> MockServer {
    let server = MockServer::start().await;
    let json = |v: Value| ResponseTemplate::new(200).set_body_json(v);
    let tokens = json!({ "access_token": "access", "refresh_token": "refresh", "expires_in": 3600 });
    Mock::given(path("/token")).respond_with(json(tokens)).mount(&server).await;
    Mock::given(path("/revoke")).respond_with(json(json!({}))).mount(&server).await;
    let files = "/drive/v3/files";
    Mock::given(method("GET")).and(path(files)).respond_with(json(json!({ "files": [] }))).mount(&server).await;
    Mock::given(method("POST")).and(path(files)).respond_with(json(json!({ "id": "folder" }))).mount(&server).await;
    let count = std::sync::atomic::AtomicUsize::new(1);
    let upload = move |_: &Request| {
        let n = count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        ResponseTemplate::new(200).set_body_json(json!({ "id": format!("file-{n}"), "size": "4" }))
    };
    Mock::given(path("/upload/drive/v3/files")).respond_with(upload).mount(&server).await;
    let delete = Mock::given(method("DELETE")).and(path_regex("^/drive/v3/files/"));
    delete.respond_with(ResponseTemplate::new(204)).mount(&server).await;
    server
}

/// The API with a connected Google account.
async fn connected() -> (Api, MockServer) {
    let google = google().await;
    let api = Api::with(|c| {
        c.google.oauth_base = google.uri();
        c.google.api_base = google.uri();
    })
    .await;
    oauth::exchange_code(&api.app, id(ALICE), "code").await.unwrap();
    (api, google)
}

async fn calls(google: &MockServer, kind: &str, path: &str) -> Vec<Request> {
    let all = google.received_requests().await.unwrap();
    all.into_iter().filter(|r| r.method.as_str() == kind && r.url.path().starts_with(path)).collect()
}

fn png(data: &[u8]) -> UploadedFile {
    UploadedFile { name: "a.png".into(), mime: "image/png".into(), data: data.to_vec().into() }
}

const PNG: (&str, &str, &str) = ("file", "a.png", "image/png");
const RECEIPT: &str = "f0000000-0000-4000-8000-000000000001";

// -------------------------------------------------- attachments

#[tokio::test]
async fn upload_stores_the_file_and_the_row() {
    let (api, google) = connected().await;
    let record = expense(20);
    let fields = [("recordType", "expense"), ("recordId", record.as_str())];
    let answer = api.upload("POST", "/attachments", PNG, b"abcd", &fields).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!((&answer.body["filename"], &answer.body["sizeBytes"]), (&json!("a.png"), &json!(4)));
    assert_eq!(answer.body["webViewLink"], "https://drive.google.com/file/d/file-1/view");
    let row = "SELECT drive_file_id || ' ' || checksum || ' ' || drive_record_type || ' ' || drive_amount_minor_units
        FROM attachments WHERE created_at > '2026-12-13'";
    assert_eq!(api.value(row).await, format!("file-1 {} EXPENSE 26750", sha256_hex(b"abcd")));

    let sent = &calls(&google, "POST", "/upload/").await[0];
    let body = String::from_utf8(sent.body.clone()).unwrap();
    assert!(body.contains(r#"{"name":"a.png","parents":["folder"]}"#) && body.contains("\r\n\r\nabcd\r\n--"), "{body}");
    assert_eq!(sent.headers["authorization"], "Bearer access");
}

#[tokio::test]
async fn list_shows_only_active_attachments() {
    let api = Api::new().await;
    let list = attachments::list(&api.db, Record::Expense, id(&expense(25))).await.unwrap();
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], RECEIPT);
}

#[tokio::test]
async fn replace_retires_the_old_attachment_and_links_the_new_one() {
    let (api, _google) = connected().await;
    let new = attachments::replace_with(&api.app, id(RECEIPT), &png(b"new"), None).await.unwrap();
    assert_eq!((new.status.as_str(), new.linked_expense_id), ("ACTIVE", Some(id(&expense(25)))));
    let old = format!(
        "SELECT status || ' ' || replaced_by_attachment_id || ' ' || (retention_expires_at::date - now()::date)
         FROM attachments WHERE id = '{RECEIPT}'"
    );
    assert_eq!(api.value(&old).await, format!("REMOVED {} 90", new.id));
    let again = attachments::replace_with(&api.app, id(RECEIPT), &png(b"new"), None).await;
    assert_eq!(again.err().unwrap().message(), "Cannot replace non-active attachment");
}

#[tokio::test]
async fn remove_sets_the_status_and_the_retention_date() {
    let api = Api::new().await;
    let gone = attachments::remove_by_id(&api.db, id(RECEIPT)).await.unwrap();
    assert_eq!(gone.status, "REMOVED");
    assert_eq!((gone.retention_expires_at.unwrap() - chrono::Utc::now()).num_hours(), 90 * 24 - 1);
    assert_eq!(api.delete(&format!("/attachments/{UNKNOWN}")).await.status, 404);
}

#[tokio::test]
async fn a_record_takes_a_limited_number_of_attachments() {
    let api = Api::new().await;
    let check = async |max| attachments::check_limit(&api.db, Record::Expense, id(&expense(25)), max).await;
    assert!(check(3).await.is_ok());
    assert_eq!(check(2).await.err().unwrap().message(), "Maximum attachments reached");
}

#[test]
fn checksum() {
    assert_eq!(sha256_hex(b"hello"), "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
}

#[tokio::test]
async fn purge_deletes_expired_files_and_rows() {
    let (api, google) = connected().await;
    assert_eq!(cron::purge_attachments(&api.app).await.unwrap(), 0);
    api.sql("UPDATE attachments SET retention_expires_at = now() - interval '1 day'").await;
    // Only the removed one, although the date has passed for all.
    assert_eq!(cron::purge_attachments(&api.app).await.unwrap(), 1);
    assert_eq!(calls(&google, "DELETE", "/drive/v3/files/drv2").await.len(), 1);
    assert_eq!(api.value("SELECT count(*) FROM attachments").await, "2");
}

// -------------------------------------------------- Google Drive

#[tokio::test]
async fn the_folder_is_made_once() {
    let (api, google) = connected().await;
    for _ in 0..2 {
        let file = drive::upload(&api.app, id(ALICE), "test.png", "image/png", b"abcd").await.unwrap();
        assert_eq!((file.name.as_str(), file.size), ("test.png", 4));
    }
    assert_eq!(calls(&google, "GET", "/drive/v3/files").await.len(), 1);
    assert_eq!(calls(&google, "POST", "/drive/v3/files").await.len(), 1);
    drive::delete(&api.app, id(ALICE), "file-1").await.unwrap();
    assert_eq!(calls(&google, "DELETE", "/drive/v3/files/file-1").await.len(), 1);
}

// -------------------------------------------------- OAuth

#[tokio::test]
async fn exchange_stores_the_refresh_token_encrypted() {
    let (api, _google) = connected().await;
    let answer = api.post("/drive/oauth/exchange", json!({ "code": "abc" })).await;
    assert_eq!((&answer.body["accessToken"], &answer.body["refreshStored"]), (&json!("access"), &json!(true)));
    let stored = api.value("SELECT encrypted_refresh_token FROM user_drive_auth").await;
    assert_eq!(encryption::decrypt(Some("test-key"), &stored).unwrap(), "refresh");
    assert_eq!(
        oauth::exchange_code(&api.app, id(ALICE), "").await.err().unwrap().message(),
        "Missing authorization code"
    );
}

#[tokio::test]
async fn access_token_needs_a_connection_and_notes_its_use() {
    let (api, _google) = connected().await;
    let bob = id("a0000000-0000-4000-8000-000000000002");
    assert_eq!(oauth::access_token(&api.app, bob).await.err().unwrap().message(), "Google Drive not connected");
    api.sql("UPDATE user_drive_auth SET last_validated_at = '2020-01-01'").await;
    assert_eq!(oauth::access_token(&api.app, id(ALICE)).await.unwrap(), "access");
    assert_eq!(api.value("SELECT last_validated_at > '2021-01-01' FROM user_drive_auth").await, "true");
    assert_eq!(api.get("/drive/oauth/status").await.body, json!({ "connected": true }));
}

#[tokio::test]
async fn revoke_tells_google_and_forgets_the_token() {
    let (api, google) = connected().await;
    oauth::revoke(&api.app, id(ALICE)).await.unwrap();
    let sent = &calls(&google, "POST", "/revoke").await[0];
    assert_eq!(sent.url.query(), Some("token=refresh"));
    assert_eq!(api.value("SELECT count(*) FROM user_drive_auth").await, "0");
    assert_eq!(api.get("/drive/oauth/status").await.body, json!({ "connected": false }));
}

// -------------------------------------------------- bulk upload

const JOB: &str = "90000000-0000-4000-8000-000000000001";

#[tokio::test]
async fn a_running_job_can_be_canceled() {
    let api = Api::new().await;
    assert_eq!(bulk::find_job(&api.db, id(JOB)).await.unwrap().unwrap().total_files, 3);
    assert!(bulk::cancel_job(&api.db, id(UNKNOWN)).await.unwrap().is_none());
    let job = bulk::create_job(&api.db, id(ALICE), 1).await.unwrap();
    assert_eq!(bulk::cancel_job(&api.db, job.id).await.unwrap().unwrap().status, "canceled");
}

#[tokio::test]
async fn bulk_upload_counts_each_result() {
    let (api, google) = connected().await;
    let file = |data: &[u8], record: Option<String>| BulkFile { file: png(data), record };
    let files = vec![
        file(b"one", Some(expense(20))),
        file(b"one", Some(expense(20))),
        file(b"two", None),
        file(b"three", Some(UNKNOWN.into())),
    ];
    let job = bulk::create_job(&api.db, id(ALICE), files.len()).await.unwrap();
    bulk::process(&api.app, job.id, Record::Expense, files).await.unwrap();
    let job = bulk::find_job(&api.db, job.id).await.unwrap().unwrap();
    let counts = (job.uploaded_count, job.duplicate_count, job.skipped_count, job.error_count);
    assert_eq!((job.status.as_str(), counts), ("completed", (1, 1, 1, 1)));
    assert_eq!(calls(&google, "POST", "/upload/").await.len(), 1);
}

#[test]
fn a_file_name_suggests_an_expense() {
    let entry = |n, date: &str, amount, text: &str| Entry {
        id: id(&expense(n)),
        date: date.parse().unwrap(),
        amount,
        description: Some(text.into()),
    };
    let entries = [
        entry(1, "2024-01-15", 125.5, "Hydro bill"),
        entry(2, "2024-01-15", 9.0, "Milk"),
        entry(3, "2023-05-05", 7.0, "Other"),
    ];
    let found = suggest("2024-01-15_hydro_125.50.pdf", &entries, Record::Expense);
    assert_eq!(found.iter().map(|c| c.record).collect::<Vec<_>>(), [id(&expense(1)), id(&expense(2))]);
    assert_eq!(found[0].matched_on, ["date", "amount", "filename"]);
    assert!((found[0].confidence - 1.0).abs() < 1e-9 && (found[1].confidence - 0.5).abs() < 1e-9);
}
