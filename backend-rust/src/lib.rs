//! Expense Tracker API: written with axum and sqlx.

pub mod auth;
pub mod budgets;
pub mod config;
pub mod cron;
pub mod csv;
pub mod error;
pub mod http;
pub mod js;
pub mod modules;
pub mod multipart;
pub mod validate;

use std::sync::Arc;

use axum::{Router, extract::DefaultBodyLimit, middleware};
use sqlx::PgPool;
use utoipa_swagger_ui::{Config as SwaggerConfig, SwaggerUi};

pub struct AppState {
    pub db: PgPool,
    pub cfg: config::Config,
    pub http: reqwest::Client,
    pub sign_in: auth::SignIn,
    pub drive: modules::drive::FolderCache,
}

pub type App = Arc<AppState>;

pub fn app_state(db: PgPool, cfg: config::Config) -> App {
    Arc::new(AppState { db, cfg, http: reqwest::Client::new(), sign_in: Default::default(), drive: Default::default() })
}

pub fn router(app: App) -> Router {
    let api = Router::new()
        .merge(auth::routes())
        .merge(modules::expenses::routes())
        .merge(modules::expense_items::routes())
        .merge(modules::categories::routes())
        .merge(modules::subcategories::routes())
        .merge(modules::tags::routes())
        .merge(modules::incomes::routes())
        .merge(modules::reports::routes())
        .merge(modules::import::routes())
        .merge(modules::export::routes())
        .merge(modules::attachments::routes())
        .merge(modules::bulk::routes())
        .merge(modules::oauth::routes());
    let docs = SwaggerUi::new("/api/docs")
        .external_url_unchecked("/api/docs-json", http::OPENAPI.clone())
        .config(SwaggerConfig::new(["/api/docs-json"]));
    Router::new()
        .nest("/api/v1", api)
        .merge(docs)
        .fallback(http::not_found)
        .method_not_allowed_fallback(http::not_found)
        .layer(DefaultBodyLimit::disable())
        // The router matches the path that `pipeline` prepares, so `pipeline` must wrap it.
        .with_state(app.clone())
        .pipe(|inner: Router| {
            Router::new().fallback_service(inner).layer(middleware::from_fn_with_state(app, http::pipeline))
        })
}

trait Pipe: Sized {
    fn pipe<T>(self, f: impl FnOnce(Self) -> T) -> T {
        f(self)
    }
}
impl<T> Pipe for T {}
