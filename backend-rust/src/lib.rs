//! Expense Tracker API: written with axum and sqlx.

pub mod auth;
pub mod budgets;
pub mod config;
pub mod csv;
pub mod error;
pub mod http;
pub mod js;
pub mod modules;
pub mod validate;

use std::sync::Arc;

use axum::{Router, extract::DefaultBodyLimit, middleware, routing::get};
use sqlx::PgPool;

pub struct AppState {
    pub db: PgPool,
    pub cfg: config::Config,
    pub sign_in: auth::SignIn,
}

pub type App = Arc<AppState>;

pub fn app_state(db: PgPool, cfg: config::Config) -> App {
    Arc::new(AppState { db, cfg, sign_in: Default::default() })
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
        .merge(modules::taxes::routes());
    Router::new()
        .nest("/api/v1", api)
        .route("/api/docs-json", get(|| async { axum::Json(&*http::OPENAPI) }))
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
