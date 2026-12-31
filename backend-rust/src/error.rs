//! Error responses in the default NestJS shape.

use axum::{
    http::{StatusCode, header},
    response::{IntoResponse, Response},
};
use serde_json::{Value, json};

pub type ApiResult<T = Response> = Result<T, ApiError>;

#[derive(Debug)]
pub enum ApiError {
    /// An `HttpException`: `{"message", "error", "statusCode"}`.
    Http(StatusCode, Value),
    /// Anything else. The cause is logged and never sent to the caller.
    Internal(String),
}

impl ApiError {
    pub fn bad_request(m: impl Into<Value>) -> Self {
        Self::Http(StatusCode::BAD_REQUEST, m.into())
    }
    pub fn unauthorized(m: impl Into<Value>) -> Self {
        Self::Http(StatusCode::UNAUTHORIZED, m.into())
    }
    pub fn forbidden(m: impl Into<Value>) -> Self {
        Self::Http(StatusCode::FORBIDDEN, m.into())
    }
    pub fn not_found(m: impl Into<Value>) -> Self {
        Self::Http(StatusCode::NOT_FOUND, m.into())
    }
    pub fn conflict(m: impl Into<Value>) -> Self {
        Self::Http(StatusCode::CONFLICT, m.into())
    }
    pub fn internal(m: impl ToString) -> Self {
        Self::Internal(m.to_string())
    }
    pub fn status(&self) -> StatusCode {
        match self {
            Self::Http(s, _) => *s,
            Self::Internal(_) => StatusCode::INTERNAL_SERVER_ERROR,
        }
    }
    /// The message for logs and for places where the TypeScript code reads `error.message`.
    pub fn message(&self) -> String {
        match self {
            Self::Http(_, Value::String(s)) | Self::Internal(s) => s.clone(),
            Self::Http(_, v) => v.to_string(),
        }
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        if e.as_database_error().and_then(|d| d.constraint()) == Some("idx_expenses_user_date_amount_desc_unique") {
            return Self::conflict("An expense with the same date, amount and description already exists");
        }
        Self::Internal(e.to_string())
    }
}

/// Carries the error text to the request log.
#[derive(Clone)]
pub struct LoggedError(pub String);

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = self.status();
        let logged = LoggedError(self.message());
        let body = match self {
            Self::Http(_, message) => json!({
                "message": message,
                "error": status.canonical_reason().unwrap_or("Error"),
                "statusCode": status.as_u16(),
            }),
            Self::Internal(_) => json!({ "statusCode": 500, "message": "Internal server error" }),
        };
        let mut res = reply(status, &body);
        res.extensions_mut().insert(logged);
        res
    }
}

/// A JSON response with the content type Express sends.
pub fn reply(status: StatusCode, body: &Value) -> Response {
    (status, [(header::CONTENT_TYPE, "application/json; charset=utf-8")], body.to_string()).into_response()
}

pub fn ok(body: Value) -> ApiResult {
    Ok(reply(StatusCode::OK, &body))
}

pub fn created(body: Value) -> ApiResult {
    Ok(reply(StatusCode::CREATED, &body))
}
