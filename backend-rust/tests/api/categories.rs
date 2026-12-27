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

fn is_colour(v: &serde_json::Value) -> bool {
    v.as_str().is_some_and(|c| c.len() == 7 && c.starts_with('#') && c[1..].chars().all(|d| d.is_ascii_hexdigit()))
}
