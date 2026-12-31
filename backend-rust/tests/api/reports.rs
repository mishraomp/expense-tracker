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

/// The sum that PostgreSQL gets for the same filter. Spending includes GST and PST.
async fn spent(api: &Api, filter: &str) -> f64 {
    let sql = format!(
        "SELECT coalesce(sum(amount + gst_amount + pst_amount), 0) FROM expenses
         WHERE deleted_at IS NULL AND user_id = '{ALICE}' AND date BETWEEN '2026-12-01' AND '2026-12-31' AND {filter}"
    );
    api.value(&sql).await.parse().unwrap()
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| v.as_str().unwrap().parse().unwrap())
}

/// Compares money in cents, so float rounding cannot fail a test.
fn cents(amount: f64) -> i64 {
    (amount * 100.0).round() as i64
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

#[tokio::test]
async fn reports_leave_out_excluded_tags() {
    let api = Api::new().await;
    let cents = |amount: f64| (amount * 100.0).round() as i64;
    let food = |body: &Value| row(body, "category_id", FOOD).clone();
    let total = |list: &Value, key: &str| list.as_array().unwrap().iter().map(|r| cents(number(&r[key]))).sum::<i64>();
    let tagged = format!("id IN (SELECT expense_id FROM expense_tags WHERE tag_id = '{COSTCO}')");
    let untagged = "id NOT IN (SELECT expense_id FROM expense_tags)";
    let gone = spent(&api, &tagged).await;
    let left = spent(&api, "true").await - gone;
    assert!(gone > 0.0);
    // The expenses with no tag at all must stay.
    assert!(spent(&api, untagged).await > 0.0);
    // A line item of a tagged expense goes with it.
    api.sql(&format!(
        "INSERT INTO expense_items (expense_id, name, amount, category_id, subcategory_id)
         SELECT id, 'tagged item', 1, category_id, subcategory_id FROM expenses WHERE deleted_at IS NULL
           AND date BETWEEN '2026-12-01' AND '2026-12-31' AND {tagged} LIMIT 1"
    ))
    .await;
    // The subcategory reports only count expenses that have a subcategory.
    let filed = spent(&api, &format!("subcategory_id IS NOT NULL AND NOT ({tagged})")).await;
    let exclude = format!("{DECEMBER}&excludeTagIds={COSTCO}");

    let body = report(&api, &format!("spending-over-time?interval=month&{exclude}")).await;
    assert_eq!(total(&body["data"], "amount"), cents(left), "{body}");
    let body = report(&api, &format!("spending-by-category?{exclude}")).await;
    assert_eq!(total(&body, "amount"), cents(left), "{body}");
    let body = report(&api, &format!("spending-by-subcategory?{exclude}")).await;
    assert_eq!(total(&body, "amount"), cents(filed), "{body}");
    let body = report(&api, &format!("spending-by-category-tags?{exclude}&tagIds={COSTCO},{WEEKLY}")).await;
    assert!(body["data"].as_array().unwrap().iter().all(|e| !e["tags"].to_string().contains(COSTCO)), "{body}");

    let body = report(&api, &format!("income-vs-expense?{exclude}")).await;
    assert_eq!(body["totalIncome"], 5000);
    assert_eq!(cents(number(&body["totalExpenses"])), cents(left), "{body}");
    assert_eq!(cents(number(&body["incomeByMonth"][0]["expenses"])), cents(left), "{body}");
    assert_eq!(total(&body["expensesBySubcategoryByMonth"], "amount"), cents(filed), "{body}");

    let items = api.value("SELECT subcategory_id::text FROM expense_items WHERE name = 'tagged item'").await;
    let body = report(&api, &format!("subcategory/{items}/items?{exclude}")).await;
    assert!(!body.to_string().contains("tagged item"), "{body}");

    let budgeted = |body: Value| number(&body["budgetedExpenses"]);
    let all = budgeted(report(&api, &format!("budgets/expenses?{DECEMBER}")).await);
    assert!(budgeted(report(&api, &format!("budgets/expenses?{exclude}")).await) < all);

    // A budget that only the tagged spending breaks is no longer over.
    api.sql("DELETE FROM budgets").await;
    let in_food = spent(&api, &format!("category_id = '{FOOD}'")).await;
    let food_left = spent(&api, &format!("category_id = '{FOOD}' AND NOT ({tagged})")).await;
    assert!(food_left < in_food);
    api.sql(&format!("INSERT INTO budgets (amount, start_date, end_date, category_id) VALUES ({food_left} + 0.01, '2026-12-01', '2026-12-31', '{FOOD}')"))
        .await;
    let before = food(&report(&api, &format!("budgets/categories?{DECEMBER}")).await);
    assert_eq!(before["is_over_budget"], true, "{before}");
    let after = food(&report(&api, &format!("budgets/categories?{exclude}")).await);
    assert_eq!(number(&after["total_spent"]), food_left, "{after}");
    assert_eq!(after["is_over_budget"], false, "{after}");
    assert_eq!(number(&after["over_budget_amount"]), 0.0);
    api.sql(&format!("INSERT INTO budgets (amount, start_date, end_date, subcategory_id) VALUES (500, '2026-12-01', '2026-12-31', '{GROCERIES}')"))
        .await;
    let body = report(&api, &format!("budgets/subcategories?{exclude}")).await;
    let kept = spent(&api, &format!("subcategory_id = '{GROCERIES}' AND NOT ({tagged})")).await;
    assert_eq!(number(&row(&body, "subcategory_id", GROCERIES)["total_spent"]), kept);

    // A report that does not apply the filter must refuse it, not ignore it.
    assert_eq!(api.get(&format!("/reports/budget-vs-actual?{exclude}")).await.status, 400);
    assert_eq!(api.get("/reports/budgets/categories?excludeTagIds=nope").await.status, 400);
}

#[tokio::test]
async fn subcategory_report_counts_each_item_under_its_own_subcategory() {
    let api = Api::new().await;
    // Expense 25 is Groceries and totals 334.35. Its Shovel item (112 with tax) is in Repairs.
    // Its Milk item (11.03) is in Groceries, the same as the expense, so it stays there.
    let body = report(&api, &format!("spending-by-subcategory?{DECEMBER}")).await;
    let groceries = spent(&api, &format!("subcategory_id = '{GROCERIES}'")).await;
    let repairs = spent(&api, &format!("subcategory_id = '{REPAIRS}'")).await;
    assert_eq!(cents(number(&row(&body, "subcategoryId", GROCERIES)["amount"])), cents(groceries - 112.0), "{body}");
    assert_eq!(cents(number(&row(&body, "subcategoryId", REPAIRS)["amount"])), cents(repairs + 112.0), "{body}");
    // Splitting moves money between subcategories but never adds or drops any.
    let total: i64 = body.as_array().unwrap().iter().map(|r| cents(number(&r["amount"]))).sum();
    assert_eq!(total, cents(spent(&api, "subcategory_id IS NOT NULL").await), "{body}");
}

#[tokio::test]
async fn budget_vs_actual_adds_only_the_budgets_that_cover_each_month() {
    let api = Api::new().await;
    api.sql("DELETE FROM budgets").await;
    api.sql(&format!(
        "INSERT INTO budgets (amount, start_date, end_date, category_id) VALUES
         (100, '2026-11-01', '2026-11-30', '{FOOD}'), (300, '2026-12-01', '2026-12-31', '{FOOD}')"
    ))
    .await;
    let body =
        report(&api, &format!("budget-vs-actual?startDate=2026-11-01&endDate=2026-12-31&categoryId={FOOD}")).await;
    let points = body.as_array().unwrap();
    assert_eq!(points.len(), 2, "{body}");
    assert_eq!(points[0]["bucket"], "2026-11-01");
    assert_eq!(number(&points[0]["budgetAmount"]), 100.0, "{body}");
    assert_eq!(number(&points[1]["budgetAmount"]), 300.0, "{body}");
}

#[tokio::test]
async fn taxed_expense_counts_its_tax_in_category_and_budget_reports() {
    let api = Api::new().await;
    let food_before = report(&api, &format!("spending-by-category?{DECEMBER}")).await;
    let food_before = number(&row(&food_before, "categoryId", FOOD)["amount"]);
    // Expense 25 is Food in December. Its GST and PST go on top of its amount of 334.35.
    api.sql(&format!("UPDATE expenses SET gst_amount = 5, pst_amount = 7 WHERE id = '{}'", expense(25))).await;
    let sql = format!("SELECT amount + gst_amount + pst_amount FROM expenses WHERE id = '{}'", expense(25));
    assert_eq!(api.value(&sql).await, "346.35");

    let body = report(&api, &format!("spending-by-category?{DECEMBER}")).await;
    let food_after = number(&row(&body, "categoryId", FOOD)["amount"]);
    assert_eq!(cents(food_after), cents(food_before + 12.0), "{body}");

    api.sql("DELETE FROM budgets").await;
    api.sql(&format!(
        "INSERT INTO budgets (amount, start_date, end_date, category_id) VALUES (1000, '2026-12-01', '2026-12-31', '{FOOD}')"
    ))
    .await;
    let body = report(&api, &format!("budgets/categories?{DECEMBER}&categoryId={FOOD}")).await;
    assert_eq!(cents(number(&row(&body, "category_id", FOOD)["total_spent"])), cents(food_after), "{body}");
}
