use serde_json::{Value, json};

use crate::support::*;

fn full() -> Value {
    json!({
        "amount": 10, "categoryId": FOOD, "subcategoryId": GROCERIES, "date": "2026-01-01",
        "description": "Milk", "tagIds": [COSTCO],
    })
}

fn with(mut base: Value, change: Value) -> Value {
    for (k, v) in change.as_object().unwrap() {
        base[k] = v.clone();
    }
    base
}

// -------------------------------------------------- expense-classification.spec.ts

#[tokio::test]
async fn create_needs_a_full_classification() {
    let api = Api::new().await;
    assert_eq!(api.post("/expenses", full()).await.status, 201);
    let bare = json!({ "amount": 1, "categoryId": FOOD, "date": "2026-01-01" });
    api.post("/expenses", bare).await.refuses(&["Description", "Subcategory", "ag"]);
    let blank = with(full(), json!({ "description": "   ", "tagIds": [] }));
    api.post("/expenses", blank).await.refuses(&["Description", "tag"]);
}

#[tokio::test]
async fn update_may_omit_but_not_clear_the_classification() {
    let api = Api::new().await;
    let path = format!("/expenses/{}", expense(5));
    assert_eq!(api.put(&path, json!({ "amount": 2 })).await.status, 200);
    let cleared = json!({ "subcategoryId": null, "description": "", "tagIds": [] });
    api.put(&path, cleared).await.refuses(&["Description", "Subcategory", "tag"]);
}

#[tokio::test]
async fn an_incomplete_expense_must_be_completed_first() {
    let api = Api::new().await;
    let path = format!("/expenses/{}", expense(90));
    let answer = api.put(&path, json!({ "date": "2026-02-01" })).await;
    assert!(answer.message().contains("subcategory, description, tags"), "{}", answer.body);
    let food_sub = json!({
        "categoryId": FOOD, "subcategoryId": GROCERIES, "description": "Milk", "tagIds": [COSTCO],
    });
    assert_eq!(api.put(&path, food_sub).await.status, 200);
}

#[tokio::test]
async fn a_new_category_needs_a_matching_subcategory() {
    let api = Api::new().await;
    let answer = api.put(&format!("/expenses/{}", expense(5)), json!({ "categoryId": HOME })).await;
    assert!(answer.message().contains("Subcategory does not belong"), "{}", answer.body);
}

fn bulk_row(change: Value) -> Value {
    let row = json!({
        "amount": 5, "categoryName": "Food & Dining", "subcategoryName": "Groceries", "date": "2026-01-01",
        "description": "Bulk milk", "tagNames": ["costco"],
    });
    with(row, change)
}

#[tokio::test]
async fn bulk_create_handles_new_duplicate_and_wrong_rows() {
    let api = Api::new().await;
    let bare = json!({ "expenses": [{ "amount": 1, "categoryName": "Food", "date": "2026-01-01" }] });
    api.post("/expenses/bulk", bare).await.refuses(&["Description", "Subcategory", "ag"]);
    let first = api.post("/expenses/bulk", json!({ "expenses": [bulk_row(json!({}))] })).await.body;
    let made = first["created"][0]["id"].as_str().unwrap();
    assert_eq!(api.value(&format!("SELECT tag_id FROM expense_tags WHERE expense_id = '{made}'")).await, COSTCO);
    let rows = json!({ "expenses": [
        bulk_row(json!({})),
        bulk_row(json!({ "tagNames": ["Nope"], "description": "b" })),
        bulk_row(json!({ "categoryName": "Nope", "description": "c" })),
    ] });
    let body = api.post("/expenses/bulk", rows).await.body;
    assert_eq!(body["summary"], json!({ "total": 3, "created": 0, "duplicates": 1, "failed": 2 }), "{body}");
    assert!(body["failed"][0]["error"].as_str().unwrap().contains("Tag 'Nope' not found"));
}

// -------------------------------------------------- expenses.service.spec.ts

#[tokio::test]
async fn create_checks_the_amount_and_the_subcategory() {
    let api = Api::new().await;
    assert_eq!(api.post("/expenses", with(full(), json!({ "amount": 0 }))).await.status, 400);
    assert_eq!(api.post("/expenses", with(full(), json!({ "amount": -1 }))).await.status, 400);
    assert_eq!(api.post("/expenses", with(full(), json!({ "subcategoryId": REPAIRS }))).await.status, 400);
}

#[tokio::test]
async fn create_adds_taxes_on_top() {
    let api = Api::new().await;
    let made = api.post("/expenses", with(full(), json!({ "gstApplicable": true, "pstApplicable": true }))).await;
    let id = made.body["id"].as_str().unwrap();
    let row = api
        .value(&format!("SELECT amount || ' ' || gst_amount || ' ' || pst_amount FROM expenses WHERE id = '{id}'"))
        .await;
    assert_eq!(row, "10.00 0.50 0.70");
}

async fn recurring(api: &Api, change: Value) -> String {
    let base = with(full(), json!({ "recurring": true, "description": "Rent" }));
    let answer = api.post("/expenses", with(base, change)).await;
    assert_eq!(answer.status, 201, "{}", answer.body);
    let untagged = "SELECT count(*) FROM expenses e WHERE description = 'Rent'
        AND NOT EXISTS (SELECT FROM expense_tags WHERE expense_id = e.id)";
    assert_eq!(api.value(untagged).await, "0");
    api.value("SELECT string_agg(date::text, ' ' ORDER BY date) FROM expenses WHERE description = 'Rent'").await
}

#[tokio::test]
async fn create_recurring_makes_one_tagged_expense_per_date() {
    let api = Api::new().await;
    let dates = recurring(&api, json!({ "recurrenceFrequency": "monthly", "numberOfRecurrences": 3 })).await;
    assert_eq!(dates, "2026-01-01 2026-02-01 2026-03-01");
    let api = Api::new().await;
    let dates = recurring(&api, json!({ "recurrenceFrequency": "biweekly", "numberOfRecurrences": 3 })).await;
    assert_eq!(dates, "2026-01-01 2026-01-15 2026-01-29");
    let api = Api::new().await;
    let dates = recurring(&api, json!({ "recurrenceFrequency": "weekly", "numberOfRecurrences": 2 })).await;
    assert_eq!(dates, "2026-01-01 2026-01-08");
}

#[tokio::test]
async fn totals_use_the_most_specific_budget() {
    let api = Api::new().await;
    let totals = async |query: &str| api.get(&format!("/expenses/totals?{query}")).await.body;
    let december = "startDate=2026-12-01&endDate=2026-12-31";
    let all = totals(december).await;
    assert_eq!((&all["count"], &all["budgetAmount"]), (&json!(6), &Value::Null), "{all}");
    let category = totals(&format!("{december}&categoryId={FOOD}")).await;
    assert_eq!(category["budgetAmount"].to_string().trim_matches('"'), "650.5", "{category}");
    let subcategory = totals(&format!("{december}&categoryId={FOOD}&subcategoryId={GROCERIES}")).await;
    assert_eq!(subcategory["budgetAmount"].to_string().trim_matches('"'), "99.9", "{subcategory}");
    let fallback = totals(&format!("{december}&categoryId={FOOD}&subcategoryId={RESTAURANTS}")).await;
    assert_eq!(fallback["budgetAmount"].to_string().trim_matches('"'), "650.5", "{fallback}");
    let none = totals(&format!("startDate=2027-06-01&endDate=2027-06-30&categoryId={PETS}")).await;
    assert_eq!(none["budgetAmount"], Value::Null, "{none}");
}

#[tokio::test]
async fn find_all_pages_filters_and_counts_attachments() {
    let api = Api::new().await;
    let page = api.get("/expenses?page=2&pageSize=10").await.body;
    assert_eq!(page["data"].as_array().unwrap().len(), 10);
    let month = api.get("/expenses?filterYear=2026&filterMonth=9&pageSize=100").await.body;
    let dates: Vec<&str> = month["data"].as_array().unwrap().iter().map(|e| e["date"].as_str().unwrap()).collect();
    assert_eq!(dates.len(), 5);
    assert!(dates.iter().all(|d| d.starts_with("2026-09")));
    let day = api.get("/expenses?startDate=2026-12-12&endDate=2026-12-12").await.body;
    assert_eq!((&day["data"][0]["id"], &day["data"][0]["attachmentCount"]), (&json!(expense(25)), &json!(1)), "{day}");
}

#[tokio::test]
async fn find_all_leaves_out_excluded_tags() {
    let api = Api::new().await;
    let summary = async |query: &str| api.get(&format!("/expenses?pageSize=100{query}")).await.body["summary"].clone();
    let count = |s: &Value| s["count"].as_i64().unwrap();
    let total = |s: &Value| s["totalAmount"].to_string().trim_matches('"').parse::<f64>().unwrap();
    let all = summary("").await;
    let tagged = summary(&format!("&tagIds={COSTCO}")).await;
    let rest = summary(&format!("&excludeTagIds={COSTCO}")).await;
    assert!(count(&tagged) > 0);
    // Everything without the tag stays, expenses with no tag at all included.
    assert_eq!(count(&rest), count(&all) - count(&tagged), "{all} {tagged} {rest}");
    assert!((total(&rest) - (total(&all) - total(&tagged))).abs() < 0.001, "{all} {tagged} {rest}");
    // Excluding wins over including the same tag.
    assert_eq!(count(&summary(&format!("&tagIds={COSTCO}&excludeTagIds={COSTCO}")).await), 0);
    assert_eq!(api.get("/expenses?excludeTagIds=nope").await.status, 400);
}

#[tokio::test]
async fn find_one_includes_attachments() {
    let api = Api::new().await;
    let body = api.get(&format!("/expenses/{}", expense(25))).await.body;
    assert_eq!(body["attachments"][0]["originalFilename"], "receipt.pdf");
    assert_eq!(body["attachments"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn remove_is_a_soft_delete() {
    let api = Api::new().await;
    let path = format!("/expenses/{}", expense(5));
    assert!(api.delete(&path).await.status < 300);
    assert_eq!(api.get(&path).await.status, 404);
    assert_eq!(api.delete(&path).await.status, 404);
    let sql = format!("SELECT deleted_at IS NOT NULL FROM expenses WHERE id = '{}'", expense(5));
    assert_eq!(api.value(&sql).await, "true");
}

#[tokio::test]
async fn an_amount_too_large_to_tax_gets_an_answer() {
    let api = Api::new().await;
    let huge = with(full(), json!({ "amount": 7e28, "gstApplicable": true }));
    assert_eq!(api.post("/expenses", huge).await.status, 500);
}
