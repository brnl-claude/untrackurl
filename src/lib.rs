//! UntrackURL: remove tracking from links in e-mails.

pub mod engine;
pub mod resolve;

use std::{net::SocketAddr, sync::Arc, time::Duration};

use axum::{
    Json, Router,
    extract::{ConnectInfo, Query, State},
    http::{HeaderMap, HeaderValue, Method, StatusCode, header},
    response::{Html, IntoResponse, Response},
    routing::get,
};
use serde::Deserialize;
use serde_json::json;
use tower_http::{
    cors::{Any, CorsLayer},
    set_header::SetResponseHeaderLayer,
};

use crate::{
    engine::Cleaner,
    resolve::{RateLimiter, Resolver},
};

/// Application version, taken from `Cargo.toml` (managed by release-please).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
const CHANGELOG: &str = include_str!("../CHANGELOG.md");
const MAX_URL_LEN: usize = 8192;

/// Runtime settings, read from environment variables.
#[derive(Debug, Clone)]
pub struct Config {
    /// `RESOLVE_ENABLED`: allow the server-side redirect check (default `true`).
    pub resolve_enabled: bool,
    /// `RESOLVE_RATE_PER_MINUTE`: redirect checks per client IP per minute (default 10).
    pub resolve_rate_per_minute: u32,
    /// `RESOLVE_TIMEOUT_SECS`: timeout per request of a redirect check (default 10).
    pub resolve_timeout: Duration,
    /// `RESOLVE_MAX_HOPS`: maximum redirects followed (default 10).
    pub resolve_max_hops: usize,
    /// `TRUST_FORWARDED_FOR`: take the client IP from the last `X-Forwarded-For` entry, as set by
    /// the reverse proxy (default `false`).
    pub trust_forwarded_for: bool,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            resolve_enabled: true,
            resolve_rate_per_minute: 10,
            resolve_timeout: Duration::from_secs(10),
            resolve_max_hops: 10,
            trust_forwarded_for: false,
        }
    }
}

impl Config {
    pub fn from_env() -> Self {
        fn var<T: std::str::FromStr>(name: &str, default: T) -> T {
            std::env::var(name)
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(default)
        }
        let d = Self::default();
        Self {
            resolve_enabled: var("RESOLVE_ENABLED", d.resolve_enabled),
            resolve_rate_per_minute: var("RESOLVE_RATE_PER_MINUTE", d.resolve_rate_per_minute),
            resolve_timeout: Duration::from_secs(var("RESOLVE_TIMEOUT_SECS", 10)),
            resolve_max_hops: var("RESOLVE_MAX_HOPS", d.resolve_max_hops),
            trust_forwarded_for: var("TRUST_FORWARDED_FOR", d.trust_forwarded_for),
        }
    }
}

struct AppState {
    cleaner: Cleaner,
    resolver: Option<Resolver>,
    limiter: RateLimiter,
    trust_forwarded_for: bool,
}

/// Build the HTTP router.
///
/// # Panics
/// Panics when the bundled rules are invalid or the HTTP client cannot be built.
pub fn app(config: &Config) -> Router {
    // Use ring for TLS (keeps the static musl build free of C/CMake toolchains); ignore the error
    // when a provider is already installed.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let state = Arc::new(AppState {
        cleaner: Cleaner::new().expect("bundled rules are valid"),
        resolver: config.resolve_enabled.then(|| {
            Resolver::new(config.resolve_timeout, config.resolve_max_hops)
                .expect("HTTP client can be built")
        }),
        limiter: RateLimiter::new(config.resolve_rate_per_minute),
        trust_forwarded_for: config.trust_forwarded_for,
    });

    let api = Router::new()
        .route("/version", get(version))
        .route("/clean", get(clean_get).post(clean_post))
        .route("/resolve", axum::routing::post(resolve))
        .route("/openapi.yaml", get(openapi))
        .layer(
            CorsLayer::new()
                .allow_origin(Any)
                .allow_methods([Method::GET, Method::POST])
                .allow_headers([header::CONTENT_TYPE]),
        );

    Router::new()
        .route(
            "/",
            get(|| {
                static_file(
                    "text/html; charset=utf-8",
                    include_str!("../static/index.html"),
                )
            }),
        )
        .route(
            "/static/app.js",
            get(|| {
                static_file(
                    "text/javascript; charset=utf-8",
                    include_str!("../static/app.js"),
                )
            }),
        )
        .route(
            "/static/style.css",
            get(|| {
                static_file(
                    "text/css; charset=utf-8",
                    include_str!("../static/style.css"),
                )
            }),
        )
        .route("/changelog", get(changelog))
        .route("/healthz", get(|| async { "ok" }))
        .nest("/api/v1", api)
        .with_state(state)
        .layer(header_layer(
            header::CONTENT_SECURITY_POLICY,
            "default-src 'self'; style-src 'self'; script-src 'self'; img-src 'self' data:; \
             frame-ancestors 'none'; base-uri 'none'; form-action 'self'",
        ))
        .layer(header_layer(header::X_CONTENT_TYPE_OPTIONS, "nosniff"))
        .layer(header_layer(header::REFERRER_POLICY, "no-referrer"))
}

fn header_layer(
    name: header::HeaderName,
    value: &'static str,
) -> SetResponseHeaderLayer<HeaderValue> {
    SetResponseHeaderLayer::overriding(name, HeaderValue::from_static(value))
}

async fn static_file(content_type: &'static str, body: &'static str) -> Response {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
        .into_response()
}

async fn changelog() -> Html<String> {
    let mut body = String::new();
    pulldown_cmark::html::push_html(&mut body, pulldown_cmark::Parser::new(CHANGELOG));
    Html(format!(
        "<!DOCTYPE html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta name=\"color-scheme\" content=\"light dark\">\
         <title>Changelog · UntrackURL</title><link rel=\"stylesheet\" href=\"/static/style.css\"></head>\
         <body><main class=\"changelog\"><p><a href=\"/\">← UntrackURL</a> v{VERSION}</p>{body}</main></body></html>"
    ))
}

async fn openapi() -> Response {
    (
        [(header::CONTENT_TYPE, "application/yaml")],
        include_str!("../static/openapi.yaml").replace("{{VERSION}}", VERSION),
    )
        .into_response()
}

async fn version(State(s): State<Arc<AppState>>) -> Json<serde_json::Value> {
    Json(json!({
        "name": "untrackurl",
        "version": VERSION,
        "resolve_enabled": s.resolver.is_some(),
    }))
}

#[derive(Deserialize)]
struct UrlInput {
    url: String,
}

fn error(status: StatusCode, message: impl ToString) -> Response {
    (status, Json(json!({ "error": message.to_string() }))).into_response()
}

fn clean(s: &AppState, url: &str) -> Response {
    if url.len() > MAX_URL_LEN {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "URL is too long");
    }
    match s.cleaner.clean(url) {
        Ok(c) => Json(c).into_response(),
        Err(e) => error(StatusCode::BAD_REQUEST, e),
    }
}

async fn clean_get(State(s): State<Arc<AppState>>, Query(q): Query<UrlInput>) -> Response {
    clean(&s, &q.url)
}

async fn clean_post(State(s): State<Arc<AppState>>, Json(b): Json<UrlInput>) -> Response {
    clean(&s, &b.url)
}

async fn resolve(
    State(s): State<Arc<AppState>>,
    peer: Option<axum::Extension<ConnectInfo<SocketAddr>>>,
    headers: HeaderMap,
    Json(b): Json<UrlInput>,
) -> Response {
    let Some(resolver) = &s.resolver else {
        return error(StatusCode::NOT_FOUND, "the redirect check is disabled");
    };
    if b.url.len() > MAX_URL_LEN {
        return error(StatusCode::PAYLOAD_TOO_LARGE, "URL is too long");
    }
    let forwarded = s
        .trust_forwarded_for
        .then(|| {
            headers
                .get("x-forwarded-for")?
                .to_str()
                .ok()?
                .rsplit(',')
                .next()?
                .trim()
                .parse()
                .ok()
        })
        .flatten();
    let ip = forwarded.or(peer.map(|p| p.0.0.ip()));
    if let Some(ip) = ip {
        if !s.limiter.check(ip) {
            return error(
                StatusCode::TOO_MANY_REQUESTS,
                "too many requests, try again in a minute",
            );
        }
    }
    match resolver.resolve(&s.cleaner, &b.url).await {
        Ok(r) => Json(r).into_response(),
        Err(e @ resolve::Error::Invalid(_)) => error(StatusCode::BAD_REQUEST, e),
        Err(e @ resolve::Error::Forbidden) => error(StatusCode::FORBIDDEN, e),
        Err(e @ resolve::Error::Upstream) => error(StatusCode::BAD_GATEWAY, e),
    }
}
