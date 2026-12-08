//! UntrackURL: remove tracking from links in e-mails.

use axum::{Json, Router, response::Html, routing::get};
use serde::Serialize;

/// Application version, taken from `Cargo.toml` (managed by release-please).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Serialize)]
struct VersionInfo {
    name: &'static str,
    version: &'static str,
}

/// Build the HTTP router.
pub fn app() -> Router {
    Router::new()
        .route("/", get(index))
        .route("/healthz", get(|| async { "ok" }))
        .route("/api/v1/version", get(version))
}

async fn index() -> Html<String> {
    Html(format!(
        "<!doctype html><html lang=\"en\"><meta charset=\"utf-8\">\
         <title>UntrackURL</title><h1>UntrackURL</h1>\
         <p>Coming soon.</p><footer>v{VERSION}</footer></html>"
    ))
}

async fn version() -> Json<VersionInfo> {
    Json(VersionInfo {
        name: "untrackurl",
        version: VERSION,
    })
}

pub mod engine;
