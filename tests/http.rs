use axum::{
    body::Body,
    http::{Request, header},
};
use http_body_util::BodyExt;
use tower::ServiceExt;
use untrackurl::{Config, app};

async fn send(req: Request<Body>) -> (u16, String, axum::http::HeaderMap) {
    let res = app(&Config::default()).oneshot(req).await.unwrap();
    let status = res.status().as_u16();
    let headers = res.headers().clone();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap(), headers)
}

async fn get(path: &str) -> (u16, String) {
    let (s, b, _) = send(Request::get(path).body(Body::empty()).unwrap()).await;
    (s, b)
}

async fn post(path: &str, json: &str) -> (u16, String) {
    let req = Request::post(path)
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json.to_string()))
        .unwrap();
    let (s, b, _) = send(req).await;
    (s, b)
}

#[tokio::test]
async fn healthz_is_ok() {
    assert_eq!(get("/healthz").await, (200, "ok".to_string()));
}

#[tokio::test]
async fn version_endpoint_reports_crate_version() {
    let (status, body) = get("/api/v1/version").await;
    assert_eq!(status, 200);
    assert!(body.contains(untrackurl::VERSION), "{body}");
    assert!(body.contains("\"resolve_enabled\":true"), "{body}");
}

#[tokio::test]
async fn index_and_assets_are_served_with_csp() {
    let (status, body, headers) = send(Request::get("/").body(Body::empty()).unwrap()).await;
    assert_eq!(status, 200);
    assert!(body.contains("/static/app.js"));
    assert!(
        headers[header::CONTENT_SECURITY_POLICY]
            .to_str()
            .unwrap()
            .contains("default-src 'self'")
    );
    assert_eq!(get("/static/app.js").await.0, 200);
    assert_eq!(get("/static/style.css").await.0, 200);
}

#[tokio::test]
async fn changelog_page_shows_version() {
    let (status, body) = get("/changelog").await;
    assert_eq!(status, 200);
    assert!(body.contains(&format!("v{}", untrackurl::VERSION)));
    assert!(body.contains("<h1>Changelog</h1>"), "{body}");
}

#[tokio::test]
async fn openapi_is_served() {
    let (status, body) = get("/api/v1/openapi.yaml").await;
    assert_eq!(status, 200);
    assert!(body.contains(&format!("version: \"{}\"", untrackurl::VERSION)));
}

#[tokio::test]
async fn clean_post_and_get() {
    let (status, body) = post(
        "/api/v1/clean",
        r#"{"url":"https://example.com/?utm_source=x&a=1"}"#,
    )
    .await;
    assert_eq!(status, 200);
    assert!(
        body.contains(r#""url":"https://example.com/?a=1""#),
        "{body}"
    );

    let (status, body) =
        get("/api/v1/clean?url=https%3A%2F%2Fexample.com%2F%3Futm_medium%3Dmail").await;
    assert_eq!(status, 200);
    assert!(body.contains(r#""url":"https://example.com/""#), "{body}");
}

#[tokio::test]
async fn clean_rejects_bad_input() {
    let (status, body) = post("/api/v1/clean", r#"{"url":"javascript:alert(1)"}"#).await;
    assert_eq!(status, 400);
    assert!(body.contains("error"));
}

#[tokio::test]
async fn resolve_refuses_internal_targets() {
    let (status, _) = post("/api/v1/resolve", r#"{"url":"http://127.0.0.1/"}"#).await;
    assert_eq!(status, 403);
}

#[tokio::test]
async fn cors_allows_extensions() {
    let req = Request::get("/api/v1/version")
        .header(header::ORIGIN, "chrome-extension://abc")
        .body(Body::empty())
        .unwrap();
    let (_, _, headers) = send(req).await;
    assert_eq!(headers[header::ACCESS_CONTROL_ALLOW_ORIGIN], "*");
}
