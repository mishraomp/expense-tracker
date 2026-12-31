use serde_json::json;

use crate::support::*;

#[tokio::test]
async fn find_all_returns_predefined_and_own_categories() {
    let api = Api::new().await;
    let answer = api.get("/categories").await;
    let names: Vec<&str> = answer.body.as_array().unwrap().iter().map(|c| c["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"Food & Dining") && names.contains(&"Home"));
    assert!(!names.contains(&"Gone") && !names.contains(&"BobCat"));
}

#[tokio::test]
async fn create_refuses_a_duplicate() {
    let api = Api::new().await;
    let made = api.post("/categories", json!({ "name": "Garden" })).await;
    assert_eq!((made.status, &made.body["type"]), (201, &json!("custom")));
    assert!(is_colour(&made.body["colorCode"]), "{}", made.body);
    assert_eq!(api.post("/categories", json!({ "name": "Garden" })).await.status, 400);
}

#[tokio::test]
async fn update_rules() {
    let api = Api::new().await;
    assert_eq!(api.put(&format!("/categories/{UNKNOWN}"), json!({ "name": "x" })).await.status, 404);
    assert_eq!(api.put(&format!("/categories/{FOOD}"), json!({ "name": "x" })).await.status, 403);
    assert_eq!(api.put(&format!("/categories/{HOME}"), json!({ "name": "Pets" })).await.status, 400);
    assert_eq!(api.put(&format!("/categories/{HOME}"), json!({ "name": "House" })).await.body["name"], "House");
}

#[tokio::test]
async fn remove_rules() {
    let api = Api::new().await;
    assert_eq!(api.delete(&format!("/categories/{UNKNOWN}")).await.status, 404);
    assert_eq!(api.delete(&format!("/categories/{FOOD}")).await.status, 403);
    let new = api.post("/categories", json!({ "name": "Garden" })).await.body["id"].as_str().unwrap().to_owned();
    assert!(api.delete(&format!("/categories/{new}")).await.status < 300);
    assert_ne!(api.value(&format!("SELECT deleted_at FROM categories WHERE id = '{new}'")).await, "null");
}

#[tokio::test]
async fn subcategory_create_and_find() {
    let api = Api::new().await;
    assert_eq!(api.post("/subcategories", json!({ "name": "T", "categoryId": UNKNOWN })).await.status, 400);
    let made = api.post("/subcategories", json!({ "name": "T", "categoryId": HOME })).await;
    assert!(is_colour(&made.body["colorCode"]), "{}", made.body);
    assert_eq!((made.status, &made.body["categoryId"]), (201, &json!(HOME)));
    assert_eq!(api.get(&format!("/subcategories/{REPAIRS}")).await.body["name"], "Repairs");
    assert_eq!(api.get(&format!("/subcategories/{UNKNOWN}")).await.status, 404);
}

#[tokio::test]
async fn subcategory_update_rules() {
    let api = Api::new().await;
    let path = format!("/subcategories/{REPAIRS}");
    assert_eq!(api.patch(&path, json!({ "categoryId": UNKNOWN })).await.status, 400);
    assert_eq!(api.patch(&path, json!({ "name": "furniture" })).await.status, 409);
    assert_eq!(api.patch(&path, json!({ "name": "Fixes" })).await.body["name"], "Fixes");
}

#[tokio::test]
async fn subcategory_remove_refuses_one_in_use() {
    let api = Api::new().await;
    let answer = api.delete(&format!("/subcategories/{REPAIRS}")).await;
    assert!(answer.status >= 400 && answer.message().contains("6 expenses"), "{}", answer.body);
    let new = api.post("/subcategories", json!({ "name": "T", "categoryId": HOME })).await;
    let new = new.body["id"].as_str().unwrap();
    let gone = api.delete(&format!("/subcategories/{new}")).await;
    assert_eq!(gone.body["affectedExpenses"], 0);
    assert_eq!(api.get(&format!("/subcategories/{new}")).await.status, 404);
}

#[tokio::test]
async fn names_are_matched_without_wildcards() {
    let api = Api::new().await;
    // With ILIKE, "H%" and "Ho_e" would both count as duplicates of "Home".
    assert_eq!(api.post("/categories", json!({ "name": "H%" })).await.status, 201);
    assert_eq!(api.post("/categories", json!({ "name": "Ho_e" })).await.status, 201);
    assert_eq!(api.post("/categories", json!({ "name": "home" })).await.status, 400);
}

#[tokio::test]
async fn subcategory_changes_need_an_owned_or_shared_parent() {
    let alice = Api::new().await;
    let bob = Api::with(|c| c.bypass_email = Some("bob@example.com".into())).await;
    let bobs_sub = "50000000-0000-4000-8000-000000000006";
    let bobs_cat = "c1000000-0000-4000-8000-000000000004";
    // Alice may not touch Bob's subcategory, under Bob's category.
    assert_eq!(alice.patch(&format!("/subcategories/{bobs_sub}"), json!({ "name": "x" })).await.status, 403);
    assert_eq!(alice.delete(&format!("/subcategories/{bobs_sub}")).await.status, 403);
    // Bob may not add to, edit or delete a subcategory of Alice's category.
    assert_eq!(bob.post("/subcategories", json!({ "name": "T", "categoryId": HOME })).await.status, 403);
    assert_eq!(bob.patch(&format!("/subcategories/{REPAIRS}"), json!({ "name": "x" })).await.status, 403);
    assert_eq!(bob.delete(&format!("/subcategories/{REPAIRS}")).await.status, 403);
    // Alice may not move her subcategory into Bob's category.
    let new = alice.post("/subcategories", json!({ "name": "T", "categoryId": HOME })).await;
    let new = new.body["id"].as_str().unwrap();
    assert_eq!(alice.patch(&format!("/subcategories/{new}"), json!({ "categoryId": bobs_cat })).await.status, 403);
    assert_eq!(alice.patch(&format!("/subcategories/{new}"), json!({ "categoryId": PETS })).await.status, 200);
}

#[tokio::test]
async fn subcategories_of_a_predefined_category_stay_manageable() {
    let api = Api::new().await;
    let new = api.post("/subcategories", json!({ "name": "Snacks", "categoryId": FOOD })).await;
    let path = format!("/subcategories/{}", new.body["id"].as_str().unwrap());
    assert_eq!(api.patch(&path, json!({ "name": "Treats" })).await.status, 200);
    assert!(api.delete(&path).await.status < 300);
}

#[tokio::test]
async fn subcategory_in_use_cannot_move_but_can_be_renamed() {
    let api = Api::new().await;
    let path = format!("/subcategories/{REPAIRS}");
    let answer = api.patch(&path, json!({ "categoryId": PETS })).await;
    assert!(answer.status == 400 && answer.message().contains("used by"), "{}", answer.body);
    assert_eq!(api.patch(&path, json!({ "categoryId": HOME })).await.status, 200);
    assert_eq!(api.patch(&path, json!({ "name": "Fixes" })).await.body["name"], "Fixes");
    // A subcategory used only by a line item is in use too.
    let new = api.post("/subcategories", json!({ "name": "T", "categoryId": HOME })).await;
    let new = new.body["id"].as_str().unwrap().to_owned();
    api.sql(&format!(
        "INSERT INTO expense_items (expense_id, name, amount, subcategory_id) VALUES ('{}', 'Item', 5, '{new}')",
        expense(1)
    ))
    .await;
    let answer = api.patch(&format!("/subcategories/{new}"), json!({ "categoryId": PETS })).await;
    assert_eq!(answer.status, 400, "{}", answer.body);
    assert_eq!(api.value(&format!("SELECT category_id::text FROM subcategories WHERE id = '{new}'")).await, HOME);
}

fn is_colour(v: &serde_json::Value) -> bool {
    v.as_str().is_some_and(|c| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|d| d.is_ascii_hexdigit()))
}
