//! Tests of the tools and of the
//! protocol, with a mock server in place of the expense API.

use std::sync::Arc;

use expense_tracker_mcp::api_client::ApiClient;
use expense_tracker_mcp::category_lookup::{self as lookup, CategoryCache};
use expense_tracker_mcp::curated::{self, Shared};
use expense_tracker_mcp::protocol::Source;
use expense_tracker_mcp::tools::ToolSet;
use expense_tracker_mcp::{http, openapi, stdio};
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const ID: &str = "e0000000-0000-4000-8000-000000000001";

fn client(api: &MockServer) -> ApiClient {
    ApiClient::new(&format!("{}/api/v1/", api.uri()), Some("secret".into()))
}

fn curated_tools(api: &MockServer) -> ToolSet {
    curated::tools(&Shared::new(client(api)))
}

async fn answers(api: &MockServer, verb: &str, route: &str, body: Value) {
    let response = ResponseTemplate::new(200).set_body_json(body);
    Mock::given(method(verb)).and(path(format!("/api/v1{route}"))).respond_with(response).mount(api).await;
}

async fn call(tools: &ToolSet, name: &str, args: Value) -> Value {
    tools.call(name, Some(&args)).await.expect("the tool exists")
}

fn text(result: &Value) -> &str {
    result["content"][0]["text"].as_str().expect("a text result")
}

async fn sent(api: &MockServer, verb: &str) -> Value {
    let requests = api.received_requests().await.expect("recorded requests");
    let request = requests.iter().rfind(|r| r.method.as_str() == verb).expect("a request with this method");
    serde_json::from_slice(&request.body).expect("a JSON body")
}

fn new_expense() -> Value {
    json!({
        "amount": 12.5, "categoryName": "Food", "subcategoryName": "Groceries", "date": "2026-01-15",
        "description": "Milk", "tagNames": ["Costco"],
    })
}

fn bulk_answer(created: Value, duplicates: Value, failed: Value) -> Value {
    let count = |list: &Value| list.as_array().map_or(0, Vec::len);
    let summary = json!({
        "total": 1, "created": count(&created), "duplicates": count(&duplicates), "failed": count(&failed),
    });
    json!({"created": created, "duplicates": duplicates, "failed": failed, "summary": summary})
}

// addExpense.spec.ts

#[tokio::test]
async fn add_expense_reports_the_created_id_and_sends_the_tags() {
    let api = MockServer::start().await;
    let created = bulk_answer(json!([{"id": "exp-1", "amount": 12.5}]), json!([]), json!([]));
    answers(&api, "POST", "/expenses/bulk", created).await;
    let result = call(&curated_tools(&api), "add_expense", new_expense()).await;
    assert_eq!(result.get("isError"), None);
    assert_eq!(text(&result), "Added $12.50 to Food / Groceries on 2026-01-15. Expense id: exp-1");
    let mut expected = new_expense();
    expected["source"] = json!("api");
    assert_eq!(sent(&api, "POST").await, json!({"expenses": [expected]}));
}

#[tokio::test]
async fn add_expense_reports_duplicates_and_failures() {
    for (answer, expected) in [
        (
            bulk_answer(json!([]), json!([{"index": 0, "reason": "Same amount"}]), json!([])),
            "Not added — this looks like a duplicate of an existing expense: Same amount",
        ),
        (
            bulk_answer(json!([]), json!([]), json!([{"index": 0, "error": "No such tag"}])),
            "Could not add the expense: No such tag",
        ),
    ] {
        let api = MockServer::start().await;
        answers(&api, "POST", "/expenses/bulk", answer).await;
        assert_eq!(text(&call(&curated_tools(&api), "add_expense", new_expense()).await), expected);
    }
}

#[tokio::test]
async fn api_errors_become_tool_errors() {
    let api = MockServer::start().await;
    let refusal = ResponseTemplate::new(400).set_body_json(json!({"message": ["boom", "bang"]}));
    Mock::given(method("POST")).respond_with(refusal).mount(&api).await;
    let result = call(&curated_tools(&api), "add_expense", new_expense()).await;
    assert_eq!(result, json!({"content": [{"type": "text", "text": "boom; bang"}], "isError": true}));
}

#[tokio::test]
async fn add_expense_defaults_to_today() {
    let api = MockServer::start().await;
    let created = bulk_answer(json!([{"id": "exp-2"}]), json!([]), json!([]));
    answers(&api, "POST", "/expenses/bulk", created).await;
    let mut args = new_expense();
    args.as_object_mut().unwrap().remove("date");
    let before = chrono::Local::now().format("%Y-%m-%d").to_string();
    call(&curated_tools(&api), "add_expense", args).await;
    let after = chrono::Local::now().format("%Y-%m-%d").to_string();
    let date = sent(&api, "POST").await["expenses"][0]["date"].as_str().unwrap().to_string();
    assert!(date == before || date == after, "{date}");
}

#[tokio::test]
async fn add_expense_requires_a_full_classification() {
    let api = MockServer::start().await;
    let result = call(&curated_tools(&api), "add_expense", json!({"amount": 5, "categoryName": "Food"})).await;
    assert_eq!(result["isError"], true);
    assert_eq!(
        text(&result),
        "Input validation error: Invalid arguments for tool add_expense: \
         subcategoryName: Invalid input: expected string, received undefined, \
         description: Invalid input: expected string, received undefined, \
         tagNames: Invalid input: expected array, received undefined"
    );
    assert!(api.received_requests().await.unwrap().is_empty());
}

// updateExpense.spec.ts

#[tokio::test]
async fn update_expense_resolves_names_to_ids() {
    let api = MockServer::start().await;
    answers(&api, "GET", "/categories", json!([{"id": "cat-1", "name": "Food"}])).await;
    answers(&api, "GET", "/subcategories", json!([{"id": "sub-1", "name": "Groceries"}])).await;
    answers(&api, "GET", "/tags", json!([{"id": "tag-1", "name": "Costco"}])).await;
    let updated = json!({"id": ID, "amount": 20, "date": "2026-01-15"});
    answers(&api, "PUT", &format!("/expenses/{ID}"), updated).await;
    let args = json!({
        "id": ID, "amount": 20, "categoryName": "food", "subcategoryName": "GROCERIES", "tagNames": ["costco"],
    });
    let result = call(&curated_tools(&api), "update_expense", args).await;
    assert_eq!(text(&result), "Updated. Now: $20.00 on 2026-01-15 — Uncategorized");
    let expected = json!({"amount": 20, "categoryId": "cat-1", "subcategoryId": "sub-1", "tagIds": ["tag-1"]});
    assert_eq!(sent(&api, "PUT").await, expected);
}

#[tokio::test]
async fn update_expense_ignores_a_subcategory_without_its_category() {
    let api = MockServer::start().await;
    let updated = json!({"id": ID, "amount": 20, "date": "2026-01-15"});
    answers(&api, "PUT", &format!("/expenses/{ID}"), updated).await;
    let args = json!({"id": ID, "amount": 20, "subcategoryName": "Groceries"});
    call(&curated_tools(&api), "update_expense", args).await;
    assert_eq!(api.received_requests().await.unwrap().len(), 1);
    assert_eq!(sent(&api, "PUT").await, json!({"amount": 20}));
}

#[tokio::test]
async fn update_expense_names_an_unknown_tag() {
    let api = MockServer::start().await;
    answers(&api, "GET", "/tags", json!([])).await;
    let result = call(&curated_tools(&api), "update_expense", json!({"id": ID, "tagNames": ["Nope"]})).await;
    assert_eq!(text(&result), "No tag named 'Nope'.");
    assert_eq!(result["isError"], true);
}

// categoryLookup.spec.ts

#[tokio::test]
async fn categories_are_found_by_name_and_read_once() {
    let api = MockServer::start().await;
    let rows = json!([{"id": "cat-1", "name": "Food"}, {"id": "cat-2", "name": "Fun"}]);
    answers(&api, "GET", "/categories", rows.clone()).await;
    let (api_client, cache) = (client(&api), CategoryCache::default());
    assert_eq!(cache.category_id(&api_client, "food").await.unwrap(), "cat-1");
    assert_eq!(cache.category_id(&api_client, "FUN").await.unwrap(), "cat-2");
    assert_eq!(json!(cache.categories(&api_client).await.unwrap()), rows);
    let error = cache.category_id(&api_client, "Nope").await.unwrap_err();
    assert_eq!(error, "No category named 'Nope'. Available categories: Food, Fun");
    assert_eq!(api.received_requests().await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_subcategory_is_looked_up_under_its_category() {
    let api = MockServer::start().await;
    let rows = ResponseTemplate::new(200).set_body_json(json!([{"id": "sub-1", "name": "Groceries"}]));
    Mock::given(path("/api/v1/subcategories"))
        .and(query_param("categoryId", "cat-1"))
        .respond_with(rows)
        .mount(&api)
        .await;
    assert_eq!(lookup::subcategory_id(&client(&api), "cat-1", "groceries").await.unwrap(), "sub-1");
}

// curatedTools.spec.ts

fn fixture(json: &str) -> Value {
    serde_json::from_str(json).expect("a JSON fixture")
}

#[tokio::test]
async fn the_extension_offers_the_same_tools_as_the_typescript_one() {
    let api = MockServer::start().await;
    let expected = fixture(include_str!("fixtures/extension-tools.json"));
    // As text, so that the order of the keys counts too.
    assert_eq!(curated_tools(&api).definitions().to_string(), expected.to_string());
}

#[tokio::test]
async fn lists_subcategories_and_tags_by_name() {
    let api = MockServer::start().await;
    answers(&api, "GET", "/categories", json!([{"id": "cat-1", "name": "Food"}])).await;
    answers(&api, "GET", "/subcategories", json!([{"id": "s1", "name": "Groceries"}, {"id": "s2", "name": "Takeout"}]))
        .await;
    answers(&api, "GET", "/tags", json!([{"id": "t1", "name": "Costco"}, {"id": "t2", "name": "BCAA"}])).await;
    let tools = curated_tools(&api);
    let result = call(&tools, "list_subcategories", json!({"categoryName": "food"})).await;
    assert_eq!(text(&result), "Groceries, Takeout");
    assert_eq!(text(&call(&tools, "list_tags", json!({})).await), "Costco, BCAA");
}

// openApiTools.spec.ts

fn openapi_tools(api: &MockServer, document: &Value) -> ToolSet {
    let mut tools = ToolSet::default();
    openapi::register(&mut tools, &Arc::new(client(api)), document).expect("a valid document");
    tools
}

#[tokio::test]
async fn openapi_tools_match_the_typescript_ones() {
    let api = MockServer::start().await;
    let tools = openapi_tools(&api, &fixture(include_str!("../../backend-rust/openapi.json")));
    let expected = fixture(include_str!("fixtures/openapi-tools.json"));
    assert_eq!(tools.len(), 50);
    assert_eq!(tools.definitions().to_string(), expected.to_string());
}

#[tokio::test]
async fn nullable_union_fields_accept_what_the_api_accepts() {
    let api = MockServer::start().await;
    answers(&api, "PUT", "/categories/a%2Fb", json!({})).await;
    let document = json!({
        "paths": {"/api/v1/categories/{id}": {"put": {
            "operationId": "CategoriesController_update_v1",
            "parameters": [{"name": "id", "in": "path", "required": true, "schema": {"type": "string"}}],
            "requestBody": {"content": {"application/json": {"schema": {"$ref": "#/components/schemas/Dto"}}}},
        }}},
        "components": {"schemas": {"Dto": {"type": "object", "properties": {
            "budgetAmount": {"nullable": true, "oneOf": [{"type": "string"}, {"type": "number"}]},
            "budgetPeriod": {"nullable": true, "enum": ["monthly", "annual"]},
        }}}},
    });
    let tools = openapi_tools(&api, &document);
    for (field, value, ok) in [
        ("budgetAmount", json!(12.5), true),
        ("budgetAmount", json!(null), true),
        ("budgetPeriod", json!(null), true),
        ("budgetAmount", json!(false), false),
    ] {
        let result = call(&tools, "categories_update", json!({"id": "a/b", field: value})).await;
        assert_eq!(result.get("isError").is_none(), ok, "{field} = {value}: {result}");
        if ok {
            assert_eq!(sent(&api, "PUT").await, json!({field: value}));
        }
    }
}

// index.spec.ts, which expects tools that index.ts no longer registers, and the transports

/// An API with one operation, `GET /tags`.
async fn small_api() -> MockServer {
    let api = MockServer::start().await;
    let document = json!({"paths": {"/api/v1/tags": {"get": {"operationId": "TagsController_findAll_v1"}}}});
    let response = ResponseTemplate::new(200).set_body_json(document);
    Mock::given(path("/api/docs-json")).respond_with(response).mount(&api).await;
    answers(&api, "GET", "/tags", json!([{"id": "t1", "amount": 1.0}])).await;
    api
}

fn source(api: &MockServer) -> Source {
    Source::OpenApi(Shared::new(client(api)))
}

fn rpc(id: u32, method: &str, params: Value) -> Value {
    json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params})
}

const TAGS_TEXT: &str = "[\n  {\n    \"id\": \"t1\",\n    \"amount\": 1\n  }\n]";

#[tokio::test]
async fn without_the_api_a_server_has_no_tools() {
    let api = MockServer::start().await;
    assert!(source(&api).tools().await.is_empty());
    assert_eq!(source(&small_api().await).tools().await.len(), 1);
}

/// Sends `input` over stdio and returns what was written back.
async fn stdio_exchange(source: Source, input: &[Value]) -> Vec<Value> {
    let (mut client, server) = tokio::io::duplex(1 << 20);
    let (read, write) = tokio::io::split(server);
    let served = tokio::spawn(stdio::serve(source, read, write));
    let lines: String = input.iter().map(|message| format!("{message}\n")).collect();
    client.write_all(lines.as_bytes()).await.unwrap();
    client.shutdown().await.unwrap();
    let mut written = String::new();
    client.read_to_string(&mut written).await.unwrap();
    served.await.unwrap();
    written.lines().map(fixture).collect()
}

fn hello() -> Value {
    json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "t", "version": "1"}})
}

#[tokio::test]
async fn stdio_answers_line_by_line() {
    let api = small_api().await;
    let input = [
        rpc(1, "initialize", hello()),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        rpc(2, "ping", json!({})),
        rpc(3, "nope", json!({})),
        rpc(4, "tools/call", json!({"name": "tags_find_all"})),
    ];
    let lines = stdio_exchange(source(&api), &input).await;
    let answer = |id: u32| lines.iter().find(|line| line["id"] == id).expect("an answer");
    assert_eq!(answer(1)["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(*answer(2), json!({"result": {}, "jsonrpc": "2.0", "id": 2}));
    assert_eq!(answer(3)["error"]["code"], -32601);
    let expected = json!({"content": [{"type": "text", "text": TAGS_TEXT}]});
    assert_eq!(answer(4)["result"], expected);
}

fn envelope() -> Value {
    json!({
        "io.modelcontextprotocol/protocolVersion": "2026-07-28", "io.modelcontextprotocol/clientCapabilities": {},
    })
}

/// The extension serves stdio; its tools must reach the client unchanged in both generations.
#[tokio::test]
async fn stdio_lists_the_extension_tools_unchanged() {
    let api = MockServer::start().await;
    let expected = fixture(include_str!("fixtures/extension-tools.json"));
    let legacy = [
        rpc(1, "initialize", hello()),
        json!({"jsonrpc": "2.0", "method": "notifications/initialized"}),
        rpc(2, "tools/list", json!({})),
    ];
    let modern = [rpc(2, "tools/list", json!({"_meta": envelope()}))];
    for input in [&legacy[..], &modern[..]] {
        let source = Source::Curated(Shared::new(client(&api)));
        let lines = stdio_exchange(source, input).await;
        let answer = lines.iter().find(|line| line["id"] == 2).expect("an answer");
        assert_eq!(answer["result"]["tools"], expected, "{answer}");
    }
}

#[tokio::test]
async fn stdio_answers_a_discovery_probe() {
    let api = small_api().await;
    let lines = stdio_exchange(source(&api), &[rpc(1, "server/discover", json!({"_meta": envelope()}))]).await;
    let result = &lines[0]["result"];
    assert_eq!(result["_meta"]["io.modelcontextprotocol/serverInfo"]["name"], "expense-tracker", "{lines:?}");
    assert_eq!(result["capabilities"], json!({"tools": {}}));
}

#[tokio::test]
async fn http_lists_the_openapi_tools_unchanged() {
    let api = MockServer::start().await;
    let document = fixture(include_str!("../../backend-rust/openapi.json"));
    let response = ResponseTemplate::new(200).set_body_json(document);
    Mock::given(path("/api/docs-json")).respond_with(response).mount(&api).await;
    let url = http_server(&api).await;
    let expected = fixture(include_str!("fixtures/openapi-tools.json"));
    let (status, body) = post(&url, &[], &rpc(1, "tools/list", json!({}))).await;
    assert_eq!((status, &message(&body)["result"]["tools"]), (200, &expected));
    let headers = [("mcp-protocol-version", "2026-07-28"), ("mcp-method", "tools/list")];
    let (status, body) = post(&url, &headers, &rpc(1, "tools/list", json!({"_meta": envelope()}))).await;
    assert_eq!((status, &message(&body)["result"]["tools"]), (200, &expected));
}

/// The JSON-RPC message of an answer, plain or as a server-sent event.
fn message(body: &str) -> Value {
    let data = body.lines().filter_map(|line| line.strip_prefix("data:")).map(str::trim).find(|d| !d.is_empty());
    fixture(data.unwrap_or(body))
}

async fn http_server(api: &MockServer) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let router = http::router(source(api), http::Settings::new(None, Some("good.example, ".into())));
    tokio::spawn(async move { axum::serve(listener, router).await.unwrap() });
    url
}

async fn post(url: &str, headers: &[(&str, &str)], body: &Value) -> (u16, String) {
    let accept = "application/json, text/event-stream";
    let mut request = reqwest::Client::new().post(format!("{url}/mcp")).header("accept", accept);
    request = request.header("content-type", "application/json").body(body.to_string());
    for (name, value) in headers {
        request = request.header(*name, *value);
    }
    let response = request.send().await.unwrap();
    (response.status().as_u16(), response.text().await.unwrap())
}

#[tokio::test]
async fn http_serves_both_protocol_generations() {
    let api = small_api().await;
    let url = http_server(&api).await;
    let expected = json!({"result": {"content": [{"type": "text", "text": TAGS_TEXT}]}, "jsonrpc": "2.0", "id": 1});
    let (status, body) = post(&url, &[], &rpc(1, "tools/call", json!({"name": "tags_find_all"}))).await;
    assert_eq!((status, message(&body)), (200, expected));

    let modern = rpc(1, "tools/call", json!({"name": "tags_find_all", "_meta": envelope()}));
    let headers = [("mcp-protocol-version", "2026-07-28"), ("mcp-method", "tools/call"), ("mcp-name", "tags_find_all")];
    let (status, body) = post(&url, &headers, &modern).await;
    let body = message(&body);
    assert_eq!(status, 200);
    assert_eq!(body["result"]["content"][0]["text"], TAGS_TEXT);
    assert_eq!(body["result"]["resultType"], "complete");
    let (status, _) = post(&url, &headers[..2], &modern).await;
    assert_eq!(status, 400, "the Mcp-Name header is required");
}

#[tokio::test]
async fn http_refuses_foreign_hosts_and_origins() {
    let url = http_server(&small_api().await).await;
    let ping = rpc(1, "ping", json!({}));
    assert_eq!(post(&url, &[("origin", "https://good.example")], &ping).await.0, 200);
    for headers in [[("origin", "https://claude.ai")], [("host", "evil.example")]] {
        assert_eq!(post(&url, &headers, &ping).await.0, 403, "{headers:?}");
    }
    let health = reqwest::get(format!("{url}/health")).await.unwrap();
    assert_eq!((health.status().as_u16(), health.text().await.unwrap().as_str()), (200, "ok"));
}

#[tokio::test]
async fn http_accepts_the_public_host() {
    let url = http_server(&small_api().await).await;
    let headers = [("host", "mcp-expense-tracker.ishaaniconsulting.ca")];
    let (status, body) = post(&url, &headers, &rpc(1, "tools/call", json!({"name": "tags_find_all"}))).await;
    assert_eq!(status, 200, "{body}");
}

#[tokio::test]
async fn a_client_that_hangs_up_does_not_stop_a_write() {
    let api = MockServer::start().await;
    let document = json!({"paths": {"/api/v1/x": {"post": {"operationId": "XController_make_v1"}}}});
    let slow = ResponseTemplate::new(200).set_body_json(document).set_delay(std::time::Duration::from_millis(300));
    Mock::given(path("/api/docs-json")).respond_with(slow).mount(&api).await;
    answers(&api, "POST", "/x", json!({})).await;
    let url = http_server(&api).await;
    let request = rpc(1, "tools/call", json!({"name": "x_make"}));
    let hang_up = tokio::time::timeout(std::time::Duration::from_millis(100), post(&url, &[], &request)).await;
    assert!(hang_up.is_err());
    tokio::time::sleep(std::time::Duration::from_millis(700)).await;
    assert_eq!(sent_count(&api, "POST").await, 1);
}

async fn sent_count(api: &MockServer, verb: &str) -> usize {
    api.received_requests().await.unwrap().iter().filter(|r| r.method.as_str() == verb).count()
}
