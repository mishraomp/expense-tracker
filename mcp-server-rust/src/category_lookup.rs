//! Finds categories, subcategories and tags by name, ignoring case.

use std::sync::Mutex;

use reqwest::Method;
use serde_json::Value;

use crate::api_client::ApiClient;

/// Categories rarely change, so they are read once per process.
#[derive(Default)]
pub struct CategoryCache(Mutex<Option<Vec<Value>>>);

fn name(row: &Value) -> &str {
    row["name"].as_str().unwrap_or_default()
}

pub fn names(rows: &[Value]) -> String {
    rows.iter().map(name).collect::<Vec<_>>().join(", ")
}

fn find<'a>(rows: &'a [Value], wanted: &str) -> Option<&'a Value> {
    let wanted = wanted.to_lowercase();
    rows.iter().find(|row| name(row).to_lowercase() == wanted)
}

fn id(row: &Value) -> String {
    row["id"].as_str().unwrap_or_default().to_string()
}

fn available(rows: &[Value]) -> String {
    Some(names(rows)).filter(|s| !s.is_empty()).unwrap_or_else(|| "(none yet)".into())
}

async fn list(api: &ApiClient, path: &str, query: Vec<(String, String)>) -> Result<Vec<Value>, String> {
    match api.request(Method::GET, path, query, None).await? {
        Some(Value::Array(rows)) => Ok(rows),
        _ => Err(format!("Unexpected answer from {path}: expected a list")),
    }
}

impl CategoryCache {
    pub async fn categories(&self, api: &ApiClient) -> Result<Vec<Value>, String> {
        if let Some(rows) = self.0.lock().expect("category cache").clone() {
            return Ok(rows);
        }
        let rows = list(api, "/categories", vec![]).await?;
        *self.0.lock().expect("category cache") = Some(rows.clone());
        Ok(rows)
    }

    pub async fn category_id(&self, api: &ApiClient, wanted: &str) -> Result<String, String> {
        let rows = self.categories(api).await?;
        find(&rows, wanted)
            .map(id)
            .ok_or_else(|| format!("No category named '{wanted}'. Available categories: {}", available(&rows)))
    }
}

pub async fn subcategories(api: &ApiClient, category_id: &str) -> Result<Vec<Value>, String> {
    list(api, "/subcategories", vec![("categoryId".into(), category_id.into())]).await
}

pub async fn subcategory_id(api: &ApiClient, category_id: &str, wanted: &str) -> Result<String, String> {
    let rows = subcategories(api, category_id).await?;
    find(&rows, wanted)
        .map(id)
        .ok_or_else(|| format!("No subcategory named '{wanted}' under that category. Available: {}", available(&rows)))
}

pub async fn tags(api: &ApiClient) -> Result<Vec<Value>, String> {
    list(api, "/tags", vec![]).await
}

pub async fn tag_ids(api: &ApiClient, wanted: &[Value]) -> Result<Vec<String>, String> {
    let rows = tags(api).await?;
    let one = |tag: &Value| {
        let tag = tag.as_str().unwrap_or_default();
        find(&rows, tag).map(id).ok_or_else(|| format!("No tag named '{tag}'."))
    };
    wanted.iter().map(one).collect()
}
