use serde_json::json;

use crate::support::*;

#[tokio::test]
async fn find_all_returns_own_tags_by_name() {
    let api = Api::new().await;
    let answer = api.get("/tags").await;
    let names: Vec<&str> = answer.body.as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["Costco", "Unused", "weekly"]);
    api.sql("DELETE FROM expenses; DELETE FROM tags").await;
    assert_eq!(api.get("/tags").await.body, json!([]));
}

#[tokio::test]
async fn find_one() {
    let api = Api::new().await;
    assert_eq!(api.get(&format!("/tags/{COSTCO}")).await.body["colorCode"], "#FF5733");
    assert_eq!(api.get(&format!("/tags/{UNKNOWN}")).await.status, 404);
}

#[tokio::test]
async fn create() {
    let api = Api::new().await;
    let made = api.post("/tags", json!({ "name": "  Trip  ", "colorCode": "#112233" })).await;
    assert_eq!((made.status, &made.body["name"], &made.body["colorCode"]), (201, &json!("Trip"), &json!("#112233")));
    let plain = api.post("/tags", json!({ "name": "Plain" })).await;
    assert_eq!(plain.status, 201);
    let colour = plain.body["colorCode"].as_str().expect("a tag made without a colour gets one");
    assert!(
        colour.len() == 7 && colour.starts_with('#') && colour[1..].chars().all(|c| c.is_ascii_hexdigit()),
        "{colour}"
    );
    assert_eq!(api.post("/tags", json!({ "name": "COSTCO" })).await.status, 409);
}

#[tokio::test]
async fn names_are_matched_without_wildcards() {
    let api = Api::new().await;
    // With ILIKE, "Cost_o" and "Co%" would both count as duplicates of "Costco".
    assert_eq!(api.post("/tags", json!({ "name": "Cost_o" })).await.status, 201);
    assert_eq!(api.post("/tags", json!({ "name": "Co%" })).await.status, 201);
    assert_eq!(api.post("/tags", json!({ "name": "costco" })).await.status, 409);
}

#[tokio::test]
async fn update() {
    let api = Api::new().await;
    let path = format!("/tags/{COSTCO}");
    assert_eq!(api.patch(&path, json!({ "name": "Shop" })).await.body["name"], "Shop");
    assert_eq!(api.patch(&path, json!({ "colorCode": "#000000" })).await.body["colorCode"], "#000000");
    // The same name in another case is not a duplicate of itself.
    assert_eq!(api.patch(&path, json!({ "name": "SHOP" })).await.body["name"], "SHOP");
    assert_eq!(api.patch(&path, json!({ "name": "Weekly" })).await.status, 409);
    assert_eq!(api.patch(&format!("/tags/{UNKNOWN}"), json!({ "name": "x" })).await.status, 404);
}

#[tokio::test]
async fn delete() {
    let api = Api::new().await;
    assert!(api.delete(&format!("/tags/{UNUSED}")).await.status < 300);
    assert_eq!(api.delete(&format!("/tags/{UNUSED}")).await.status, 404);
}

#[tokio::test]
async fn delete_refuses_the_only_tag_of_an_expense() {
    let api = Api::new().await;
    let answer = api.delete(&format!("/tags/{WEEKLY}")).await;
    assert!(answer.status >= 400 && answer.message().contains("only tag on"), "{}", answer.body);
    assert_eq!(api.value(&format!("SELECT count(*) FROM tags WHERE id = '{WEEKLY}'")).await, "1");
}
