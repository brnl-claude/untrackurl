use axum::{body::Body, http::Request};
use http_body_util::BodyExt;
use tower::ServiceExt;

async fn get(path: &str) -> (u16, String) {
    let res = untrackurl::app()
        .oneshot(Request::get(path).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status().as_u16();
    let body = res.into_body().collect().await.unwrap().to_bytes();
    (status, String::from_utf8(body.to_vec()).unwrap())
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
}

#[tokio::test]
async fn index_shows_version() {
    let (status, body) = get("/").await;
    assert_eq!(status, 200);
    assert!(body.contains(&format!("v{}", untrackurl::VERSION)));
}
