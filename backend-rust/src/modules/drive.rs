//! Google Drive files. Each user has one folder, which this app creates.

use std::{collections::HashMap, sync::Mutex};

use reqwest::header::CONTENT_TYPE;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::oauth::{access_token, google, google_json};
use crate::{App, error::ApiError};

/// The folder ID of each user.
#[derive(Default)]
pub struct FolderCache(Mutex<HashMap<Uuid, String>>);

const FOLDER: &str = "application/vnd.google-apps.folder";

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct File {
    id: String,
    name: String,
    mime_type: String,
    /// Google sends numbers of this size as text.
    size: String,
    web_view_link: String,
}

#[derive(Default, Deserialize)]
#[serde(default)]
struct FileList {
    files: Vec<File>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Uploaded {
    pub id: String,
    pub link: String,
    pub mime: String,
    pub size: i64,
    pub name: String,
}

async fn folder(app: &App, user: Uuid, token: &str) -> Result<String, ApiError> {
    let cached = app.drive.0.lock().ok().and_then(|c| c.get(&user).cloned());
    if let Some(id) = cached {
        return Ok(id);
    }
    let name = &app.cfg.google.root_folder;
    let url = format!("{}/drive/v3/files", app.cfg.google.api_base);
    let q = format!("name = '{name}' and mimeType = '{FOLDER}' and trashed = false");
    let list = app.http.get(&url).query(&[("q", q.as_str()), ("fields", "files(id,name)")]).bearer_auth(token);
    let found = google_json::<FileList>(list).await?.files.into_iter().next().map(|f| f.id).filter(|id| !id.is_empty());
    let id = match found {
        Some(id) => id,
        None => {
            let create = app.http.post(&url).query(&[("fields", "id")]).bearer_auth(token);
            let made: File = google_json(create.json(&json!({ "name": name, "mimeType": FOLDER }))).await?;
            if made.id.is_empty() {
                return Err(ApiError::bad_request("Failed to create Drive root folder"));
            }
            tracing::info!("Created Drive root folder for user {user} ({})", made.id);
            made.id
        }
    };
    if let Ok(mut cache) = app.drive.0.lock() {
        cache.insert(user, id.clone());
    }
    Ok(id)
}

pub async fn upload(app: &App, user: Uuid, name: &str, mime: &str, data: &[u8]) -> Result<Uploaded, ApiError> {
    let token = access_token(app, user).await?;
    let parent = folder(app, user, &token).await?;
    let boundary = Uuid::new_v4().simple().to_string();
    let about = json!({ "name": name, "parents": [parent] });
    let mut body = format!(
        "--{boundary}\r\nContent-Type: application/json; charset=UTF-8\r\n\r\n{about}\r\n--{boundary}\r\nContent-Type: {mime}\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--").as_bytes());
    let req = app
        .http
        .post(format!("{}/upload/drive/v3/files", app.cfg.google.api_base))
        .query(&[("uploadType", "multipart"), ("fields", "id,name,mimeType,size,webViewLink")])
        .bearer_auth(token)
        .header(CONTENT_TYPE, format!("multipart/related; boundary={boundary}"))
        .body(body);
    let file: File = google_json(req).await?;
    if file.id.is_empty() {
        return Err(ApiError::internal("Upload failed: no file id"));
    }
    let or = |given: String, other: &str| if given.is_empty() { other.to_owned() } else { given };
    Ok(Uploaded {
        link: or(file.web_view_link, &format!("https://drive.google.com/file/d/{}/view", file.id)),
        mime: or(file.mime_type, mime),
        size: file.size.parse().ok().filter(|n| *n > 0).unwrap_or(data.len() as i64),
        name: or(file.name, name),
        id: file.id,
    })
}

pub async fn delete(app: &App, user: Uuid, file: &str) -> Result<(), ApiError> {
    let token = access_token(app, user).await?;
    let url = format!("{}/drive/v3/files/{file}", app.cfg.google.api_base);
    google(app.http.delete(url).bearer_auth(token)).await.map(drop)
}
