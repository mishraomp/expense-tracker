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
async fn find_all_pages_and_filters() {
    let api = Api::new().await;
    let page = api.get("/expenses?page=2&pageSize=10").await.body;
    assert_eq!(page["data"].as_array().unwrap().len(), 10);
    let month = api.get("/expenses?filterYear=2026&filterMonth=9&pageSize=100").await.body;
    let dates: Vec<&str> = month["data"].as_array().unwrap().iter().map(|e| e["date"].as_str().unwrap()).collect();
    assert_eq!(dates.len(), 5);
    assert!(dates.iter().all(|d| d.starts_with("2026-09")));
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

#[tokio::test]
async fn a_repeated_expense_is_a_conflict() {
    let api = Api::new().await;
    assert_eq!(api.post("/expenses", full()).await.status, 201);
    let again = api.post("/expenses", with(full(), json!({ "description": "milk" }))).await;
    assert_eq!(again.status, 409, "{}", again.body);
    assert!(again.message().contains("already exists"), "{}", again.body);
}

#[tokio::test]
async fn bulk_create_reports_repeats_and_saves_the_rest() {
    let api = Api::new().await;
    let rows = json!({ "expenses": [
        bulk_row(json!({ "description": "Repeat" })),
        bulk_row(json!({ "description": "REPEAT" })),
        bulk_row(json!({ "amount": 6, "description": "Other" })),
    ] });
    let body = api.post("/expenses/bulk", rows).await.body;
    assert_eq!(body["summary"], json!({ "total": 3, "created": 2, "duplicates": 1, "failed": 0 }), "{body}");
    let again = api.post("/expenses/bulk", json!({ "expenses": [bulk_row(json!({ "description": "repeat" }))] })).await;
    assert_eq!(
        again.body["summary"],
        json!({ "total": 1, "created": 0, "duplicates": 1, "failed": 0 }),
        "{}",
        again.body
    );
}

#[tokio::test]
async fn monthly_repeats_clamp_to_the_end_of_the_month() {
    let api = Api::new().await;
    let dates =
        recurring(&api, json!({ "date": "2026-01-31", "recurrenceFrequency": "monthly", "numberOfRecurrences": 3 }))
            .await;
    assert_eq!(dates, "2026-01-31 2026-02-28 2026-03-31");
}

#[tokio::test]
async fn recurring_expenses_store_tax_on_every_repeat() {
    let api = Api::new().await;
    let dates =
        recurring(&api, json!({ "recurrenceFrequency": "monthly", "numberOfRecurrences": 3, "gstApplicable": true }))
            .await;
    assert_eq!(dates, "2026-01-01 2026-02-01 2026-03-01");
    let gst = api
        .value("SELECT string_agg(gst_amount::text, ' ' ORDER BY date) FROM expenses WHERE description = 'Rent'")
        .await;
    assert_eq!(gst, "0.50 0.50 0.50");
}

#[tokio::test]
async fn recurring_expenses_refuse_line_items() {
    let api = Api::new().await;
    let base = with(
        full(),
        json!({
            "recurring": true, "recurrenceFrequency": "monthly", "numberOfRecurrences": 2,
            "description": "Rent", "items": [{ "name": "Part", "amount": 1 }],
        }),
    );
    let answer = api.post("/expenses", base).await;
    assert_eq!(answer.status, 400, "{}", answer.body);
    assert!(answer.message().contains("Line items are not supported on recurring expenses"), "{}", answer.body);
}

#[tokio::test]
async fn totals_include_tax() {
    let api = Api::new().await;
    let taxed = with(full(), json!({ "amount": 10, "gstApplicable": true, "date": "2027-03-01" }));
    assert_eq!(api.post("/expenses", taxed).await.status, 201);
    let totals = api.get("/expenses/totals?startDate=2027-03-01&endDate=2027-03-01").await.body;
    assert_eq!(totals["total"].to_string().trim_matches('"'), "10.5", "{totals}");
}

// -------------------------------------------------- tax on line items

fn taxed_expense(amount: u32, items: Value) -> Value {
    json!({
        "amount": amount, "categoryId": FOOD, "subcategoryId": GROCERIES, "date": "2027-03-01",
        "description": "Mixed", "tagIds": [COSTCO], "items": items,
    })
}

/// The stored GST and PST amounts of an expense, as text.
async fn tax_of(api: &Api, id: &str) -> String {
    api.value(&format!("SELECT gst_amount || ' ' || pst_amount FROM expenses WHERE id = '{id}'")).await
}

#[tokio::test]
async fn a_description_edit_keeps_mixed_item_taxes() {
    let api = Api::new().await;
    let items = json!([
        { "name": "Taxed", "amount": 50, "gstApplicable": true },
        { "name": "Plain", "amount": 50, "gstApplicable": false },
    ]);
    let made = api.post("/expenses", taxed_expense(100, items)).await;
    assert_eq!(made.status, 201, "{}", made.body);
    let id = made.body["id"].as_str().unwrap().to_owned();
    assert_eq!(tax_of(&api, &id).await, "2.50 0.00");
    // The edit form sends the stored boxes and amount back unchanged.
    let edit = json!({
        "description": "Mixed fixed", "categoryId": FOOD, "subcategoryId": GROCERIES, "tagIds": [COSTCO],
        "amount": 100, "gstApplicable": true, "pstApplicable": false,
    });
    assert_eq!(api.put(&format!("/expenses/{id}"), edit).await.status, 200);
    assert_eq!(tax_of(&api, &id).await, "2.50 0.00");
}

#[tokio::test]
async fn adding_editing_and_deleting_items_retaxes_the_expense() {
    let api = Api::new().await;
    let items = json!([
        { "name": "Taxed", "amount": 50, "gstApplicable": true },
        { "name": "Plain", "amount": 50, "gstApplicable": false },
    ]);
    let made = api.post("/expenses", taxed_expense(200, items)).await;
    let id = made.body["id"].as_str().unwrap().to_owned();
    assert_eq!(tax_of(&api, &id).await, "2.50 0.00");

    let added = api
        .post(
            &format!("/expenses/{id}/items"),
            json!({ "name": "Added", "amount": 10, "gstApplicable": true, "pstApplicable": true }),
        )
        .await;
    assert_eq!(added.status, 201, "{}", added.body);
    let added_id = added.body["id"].as_str().unwrap().to_owned();
    assert_eq!(tax_of(&api, &id).await, "3.00 0.70");

    let untax = json!({ "gstApplicable": false, "pstApplicable": false });
    assert_eq!(api.put(&format!("/expenses/{id}/items/{added_id}"), untax).await.status, 200);
    assert_eq!(tax_of(&api, &id).await, "2.50 0.00");

    let taxed_id =
        api.value(&format!("SELECT id::text FROM expense_items WHERE expense_id = '{id}' AND name = 'Taxed'")).await;
    assert!(api.delete(&format!("/expenses/{id}/items/{taxed_id}")).await.status < 300);
    assert_eq!(tax_of(&api, &id).await, "0.00 0.00");
}

#[tokio::test]
async fn deleting_the_last_item_zeroes_the_tax() {
    let api = Api::new().await;
    let items = json!([{ "name": "Only", "amount": 50, "gstApplicable": true, "pstApplicable": true }]);
    let made = api.post("/expenses", taxed_expense(200, items)).await;
    let id = made.body["id"].as_str().unwrap().to_owned();
    assert_eq!(tax_of(&api, &id).await, "2.50 3.50");
    let item_id = api.value(&format!("SELECT id::text FROM expense_items WHERE expense_id = '{id}'")).await;
    assert!(api.delete(&format!("/expenses/{id}/items/{item_id}")).await.status < 300);
    assert_eq!(tax_of(&api, &id).await, "0.00 0.00");
    let flags = api
        .value(&format!("SELECT gst_applicable::text || ' ' || pst_applicable::text FROM expenses WHERE id = '{id}'"))
        .await;
    assert_eq!(flags, "false false");
}

#[tokio::test]
async fn removing_no_items_keeps_the_tax_of_the_expense() {
    let api = Api::new().await;
    let made = api.post("/expenses", taxed_expense(200, json!([]))).await;
    let id = made.body["id"].as_str().unwrap().to_owned();
    api.sql(&format!("UPDATE expenses SET gst_applicable = true, gst_amount = 10 WHERE id = '{id}'")).await;
    assert!(api.delete(&format!("/expenses/{id}/items")).await.status < 300);
    assert_eq!(tax_of(&api, &id).await, "10.00 0.00");
}

#[tokio::test]
async fn bulk_create_matches_repeats_the_way_the_index_does() {
    let api = Api::new().await;
    let rows = json!({ "expenses": [
        bulk_row(json!({ "date": "2026-12-01", "description": "Time of day" })),
        bulk_row(json!({ "date": "2026-12-01T10:00:00Z", "description": "Time of day" })),
        bulk_row(json!({ "amount": 7.001, "description": "Past the cents" })),
        bulk_row(json!({ "amount": 7.002, "description": "Past the cents" })),
    ] });
    let body = api.post("/expenses/bulk", rows).await.body;
    assert_eq!(body["summary"], json!({ "total": 4, "created": 2, "duplicates": 2, "failed": 0 }), "{body}");
}
