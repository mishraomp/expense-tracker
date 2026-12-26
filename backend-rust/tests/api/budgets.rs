use chrono::{NaiveDate, TimeZone, Utc};
use expense_tracker_api::budgets::{self, Owner};
use serde_json::json;

use crate::support::*;

fn day(text: &str) -> NaiveDate {
    text.parse().unwrap()
}

#[test]
fn derive_period() {
    let derive = |a: &str, b: &str| budgets::derive_period(day(a), day(b));
    assert_eq!(derive("2024-02-01", "2024-02-29"), Some("monthly"));
    assert_eq!(derive("2025-01-01", "2025-12-31"), Some("annual"));
    assert_eq!(derive("1970-01-01", "9999-12-31"), None);
    assert_eq!(derive("2025-01-15", "2025-02-15"), None);
    assert_eq!(derive("2025-01-01", "2025-01-15"), None);
    assert_eq!(derive("2025-01-01", "2025-02-28"), None);
}

#[test]
fn date_range() {
    let now = Utc.with_ymd_and_hms(2024, 2, 10, 12, 0, 0).unwrap();
    let explicit = (Some(day("2025-03-01")), Some(day("2025-03-31")));
    assert_eq!(budgets::date_range(None, explicit.0, explicit.1, now), (day("2025-03-01"), day("2025-03-31")));
    assert_eq!(budgets::date_range(Some("monthly"), None, None, now), (day("2024-02-01"), day("2024-02-29")));
    assert_eq!(budgets::date_range(Some("annual"), None, None, now), (day("2024-01-01"), day("2024-12-31")));
    assert_eq!(budgets::date_range(None, None, None, now), (day("1970-01-01"), day("9999-12-31")));
}

#[tokio::test]
async fn active_budget_of_a_date() {
    let api = Api::new().await;
    let amount = async |owner, on: &str| {
        budgets::active(&api.db, owner, day(on)).await.unwrap().map(|b| b.amount.normalize().to_string())
    };
    assert_eq!(amount(Owner::Category(id(PETS)), "2026-12-01").await.as_deref(), Some("80"));
    assert_eq!(amount(Owner::Category(id(PETS)), "2027-03-01").await, None);
    assert_eq!(amount(Owner::Subcategory(id(GROCERIES)), "2026-12-15").await.as_deref(), Some("99.9"));
    // Two budgets cover this day: the one that was updated last wins.
    assert_eq!(amount(Owner::Category(id(FOOD)), "2026-12-15").await.as_deref(), Some("650.5"));
    api.sql("UPDATE budgets SET updated_at = now() WHERE amount = 500").await;
    assert_eq!(amount(Owner::Category(id(FOOD)), "2026-12-15").await.as_deref(), Some("500"));
}

#[tokio::test]
async fn effective_budget_prefers_the_subcategory() {
    let api = Api::new().await;
    let effective = async |category: &str, subcategory: Option<&str>, on: &str| {
        let found = budgets::effective(&api.db, id(category), subcategory.map(id), day(on)).await.unwrap();
        found.map(|e| (e.source, e.budget.amount.normalize().to_string()))
    };
    assert_eq!(effective(FOOD, Some(GROCERIES), "2026-12-15").await, Some(("subcategory", "99.9".into())));
    assert_eq!(effective(FOOD, Some(RESTAURANTS), "2026-12-15").await, Some(("category", "650.5".into())));
    assert_eq!(effective(FOOD, None, "2026-12-15").await, Some(("category", "650.5".into())));
    assert_eq!(effective(PETS, Some(VET), "2027-03-01").await, None);
}

#[tokio::test]
async fn lists_show_the_budget_of_the_target_date() {
    let api = Api::new().await;
    let budget = async |path: &str, id: &str| {
        let list = api.get(path).await.body;
        list.as_array().unwrap().iter().find(|x| x["id"] == id).unwrap()["budgetAmount"].clone()
    };
    assert_eq!(budget("/subcategories?targetDate=2026-12-05", GROCERIES).await, "99.9");
    assert_eq!(budget("/subcategories?targetDate=2027-01-01", GROCERIES).await, json!(null));
    assert_eq!(budget("/categories?targetDate=2027-01-10", PETS).await, "80");
    assert_eq!(api.get("/subcategories?targetDate=soon").await.status, 400);
}

#[tokio::test]
async fn clearing_removes_only_the_given_period() {
    let api = Api::new().await;
    let left = async |column: &str, id: &str| {
        api.value(&format!("SELECT string_agg(start_date::text, ' ') FROM budgets WHERE {column} = '{id}'")).await
    };
    let december = json!({ "budgetAmount": null, "budgetStartDate": "2026-12-01", "budgetEndDate": "2026-12-31" });
    let answer = api.put(&format!("/categories/{FOOD}"), december.clone()).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(left("category_id", FOOD).await, "1970-01-01");
    let answer = api.patch(&format!("/subcategories/{REPAIRS}"), december.clone()).await;
    assert_eq!(answer.status, 200, "{}", answer.body);
    assert_eq!(left("subcategory_id", REPAIRS).await, "2026-01-01");
    api.patch(&format!("/subcategories/{GROCERIES}"), december).await;
    assert_eq!(left("subcategory_id", GROCERIES).await, "null");
}
