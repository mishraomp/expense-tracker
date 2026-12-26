use serde_json::{Value, json};

use crate::support::*;

fn income(change: Value) -> Value {
    let mut base = json!({ "amount": 100, "date": "2026-10-15", "source": "salary", "frequency": "monthly" });
    for (k, v) in change.as_object().unwrap() {
        base[k] = v.clone();
    }
    base
}

const DATES: &str =
    "SELECT string_agg(date::text, ' ' ORDER BY date) FROM incomes WHERE amount = 100 AND date > '2026-01-01'";

#[tokio::test]
async fn create_once() {
    let api = Api::new().await;
    let made = api.post("/incomes", income(json!({}))).await;
    assert_eq!((made.status, &made.body["source"]), (201, &json!("salary")), "{}", made.body);
}

#[tokio::test]
async fn create_recurring() {
    let api = Api::new().await;
    let made = api.post("/incomes", income(json!({ "isRecurring": true, "numberOfRecurrences": 4 }))).await;
    assert_eq!(made.status, 201, "{}", made.body);
    // The number counts the payments after the first one.
    assert_eq!(api.value(DATES).await, "2026-10-15 2026-11-15 2026-12-15 2027-01-15 2027-02-15");
    // Without a number, the entries go on for one year.
    let api = Api::new().await;
    api.post("/incomes", income(json!({ "isRecurring": true }))).await;
    let dates = api.value(DATES).await;
    assert!(dates.starts_with("2026-10-15 2026-11-15") && dates.ends_with("2027-10-15"), "{dates}");
}

#[tokio::test]
async fn find_all_filters_by_date() {
    let api = Api::new().await;
    let count = async |query: &str| api.get(&format!("/incomes?{query}")).await.body.as_array().unwrap().len();
    assert_eq!(count("startDate=2026-11-15&endDate=2026-12-31").await, 1);
    assert_eq!(count("year=2025").await, 1);
    assert_eq!(count("year=2026&month=11").await, 1);
    assert_eq!(api.get("/incomes?month=11").await.status, 400);
}

#[tokio::test]
async fn attachments_are_counted_and_listed() {
    let api = Api::new().await;
    let list = api.get("/incomes?year=2026&month=12").await.body;
    assert_eq!(list[0]["attachmentCount"], 1, "{list}");
    let one = api.get("/incomes/d0000000-0000-4000-8000-000000000001").await.body;
    assert_eq!(one["attachments"][0]["originalFilename"], "stub.jpg");
}

#[tokio::test]
async fn an_unknown_income_is_not_found() {
    let api = Api::new().await;
    let path = format!("/incomes/{UNKNOWN}");
    assert_eq!(api.get(&path).await.status, 404);
    assert_eq!(api.put(&path, json!({ "amount": 1 })).await.status, 404);
    assert_eq!(api.delete(&path).await.status, 404);
}

#[tokio::test]
async fn a_recurring_income_is_stored_completely_or_not_at_all() {
    let api = Api::new().await;
    // The first payment fits and the later ones do not.
    api.sql("ALTER TABLE incomes ADD CONSTRAINT stop CHECK (date < '2026-12-01') NOT VALID").await;
    let made = api.post("/incomes", income(json!({ "isRecurring": true, "numberOfRecurrences": 4 }))).await;
    assert_eq!(made.status, 500);
    assert_eq!(api.value(DATES).await, "null");
}

#[tokio::test]
async fn an_income_repeats_at_most_365_times() {
    let api = Api::new().await;
    let make =
        async |n: i64| api.post("/incomes", income(json!({ "isRecurring": true, "numberOfRecurrences": n }))).await;
    let refused = make(366).await;
    assert_eq!(
        (refused.status, &refused.body["message"]),
        (400, &json!(["numberOfRecurrences must not be greater than 365"]))
    );
    assert_eq!(make(365).await.status, 201);
}
