use serde_json::{Value, json};

use crate::support::*;

const DECEMBER: &str = "startDate=2026-12-01&endDate=2026-12-31";

async fn report(api: &Api, path: &str) -> Value {
    let answer = api.get(&format!("/reports/{path}")).await;
    assert_eq!(answer.status, 200, "{path}: {}", answer.body);
    answer.body
}

fn row<'a>(list: &'a Value, key: &str, id: &str) -> &'a Value {
    let found = list.as_array().unwrap().iter().find(|r| r[key] == id);
    found.unwrap_or_else(|| panic!("no row with {key} {id} in {list}"))
}

/// The sum that PostgreSQL gets for the same filter.
async fn spent(api: &Api, filter: &str) -> f64 {
    let sql = format!(
        "SELECT sum(amount) FROM expenses
         WHERE deleted_at IS NULL AND user_id = '{ALICE}' AND date BETWEEN '2026-12-01' AND '2026-12-31' AND {filter}"
    );
    api.value(&sql).await.parse().unwrap()
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| v.as_str().unwrap().parse().unwrap())
}

#[tokio::test]
async fn spending_over_time() {
    let api = Api::new().await;
    let body = report(&api, &format!("spending-over-time?interval=month&{DECEMBER}")).await;
    assert_eq!(body["data"].as_array().unwrap().len(), 1);
    assert_eq!(body["data"][0]["bucket"], "2026-12-01");
    assert_eq!(number(&body["data"][0]["amount"]), spent(&api, "true").await);
    assert_eq!(body["meta"]["interval"], "month");
}

#[tokio::test]
async fn spending_by_category_and_subcategory() {
    let api = Api::new().await;
    let body = report(&api, &format!("spending-by-category?{DECEMBER}")).await;
    let home = spent(&api, &format!("category_id = '{HOME}'")).await;
    assert_eq!(number(&row(&body, "categoryId", HOME)["amount"]), home);
    let body = report(&api, &format!("spending-by-subcategory?{DECEMBER}")).await;
    let vet = spent(&api, &format!("subcategory_id = '{VET}'")).await;
    assert_eq!(number(&row(&body, "subcategoryId", VET)["amount"]), vet);
}

#[tokio::test]
async fn spending_by_tags_lists_each_expense_once() {
    let api = Api::new().await;
    let body = report(&api, &format!("spending-by-category-tags?{DECEMBER}&tagIds={COSTCO},{WEEKLY}")).await;
    let ids: Vec<&str> = body["data"].as_array().unwrap().iter().map(|e| e["id"].as_str().unwrap()).collect();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(ids.len(), unique.len());
    assert_eq!(body["summary"]["count"], ids.len());
    // Expense 25 has both tags.
    assert_eq!(row(&body["data"], "id", &expense(25))["tags"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn budget_vs_actual_has_a_point_per_month() {
    let api = Api::new().await;
    api.sql("DELETE FROM budgets").await;
    api.sql(&format!("INSERT INTO budgets (amount, start_date, end_date, category_id) VALUES (200, '1970-01-01', '9999-12-31', '{FOOD}')"))
        .await;
    let body =
        report(&api, &format!("budget-vs-actual?startDate=2026-11-01&endDate=2026-12-31&categoryId={FOOD}")).await;
    let points = body.as_array().unwrap();
    assert_eq!(points.len(), 2, "{body}");
    assert!(points.iter().all(|p| number(&p["budgetAmount"]) == 200.0), "{body}");
}

#[tokio::test]
async fn budget_reports_use_the_period_of_the_budget() {
    let api = Api::new().await;
    let body = report(&api, &format!("budgets/categories?{DECEMBER}&categoryId={PETS}")).await;
    let pets = row(&body, "category_id", PETS);
    assert!(pets["period_start"].as_str().unwrap().starts_with("2026-11-15"), "{pets}");
    assert!(pets["period_end"].as_str().unwrap().starts_with("2027-01-15"), "{pets}");
    let body = report(&api, &format!("budgets/subcategories?{DECEMBER}&subcategoryId={GROCERIES}")).await;
    let groceries = row(&body, "subcategory_id", GROCERIES);
    assert!(groceries["period_start"].as_str().unwrap().starts_with("2026-12-01"), "{groceries}");
    assert!(groceries["period_end"].as_str().unwrap().starts_with("2026-12-31"), "{groceries}");
}

#[tokio::test]
async fn income_vs_expense() {
    let api = Api::new().await;
    let body = report(&api, &format!("income-vs-expense?{DECEMBER}")).await;
    assert_eq!(body["totalIncome"], 5000);
    assert_eq!(number(&body["totalExpenses"]), spent(&api, "true").await);
    assert_eq!(body["incomeByMonth"].as_array().unwrap().len(), 1);
    assert_eq!(body["incomeByMonth"][0]["month"], json!("2026-12"));
    assert!(!body["expensesBySubcategoryByMonth"].as_array().unwrap().is_empty());
}
