//! End-to-end API tests against the mock agent, without opening a socket.

use std::sync::Arc;
use std::time::Duration;

use axum::body::Body;
use axum::http::{header, HeaderMap, Method, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use serde_json::Value;
use tower::ServiceExt;

use homepulse_agent::api::router;
use homepulse_agent::app::{build_state, AppState};
use homepulse_agent::config::{Config, MOCK_ACTION_TOKEN, MOCK_READ_TOKEN};

async fn app_with(config: Config) -> (Arc<AppState>, Router) {
    let state = build_state(config, true).await.expect("state");
    let app = router(Arc::clone(&state));
    (state, app)
}

async fn app() -> Router {
    app_with(Config::mock_default()).await.1
}

fn request(
    method: Method,
    uri: &str,
    token: Option<&str>,
    nonce: Option<&str>,
    body: &str,
) -> Request<Body> {
    let mut builder = Request::builder().method(method).uri(uri);
    if let Some(token) = token {
        builder = builder.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    if let Some(nonce) = nonce {
        builder = builder.header("X-Action-Nonce", nonce);
    }
    if !body.is_empty() {
        builder = builder.header(header::CONTENT_TYPE, "application/json");
    }
    builder.body(Body::from(body.to_string())).expect("request")
}

async fn send(app: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, Vec<u8>) {
    let response = app.clone().oneshot(request).await.expect("response");
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.expect("body");
    (status, headers, body.to_bytes().to_vec())
}

async fn get(app: &Router, uri: &str, token: Option<&str>) -> (StatusCode, Vec<u8>) {
    let (status, _, body) = send(app, request(Method::GET, uri, token, None, "")).await;
    (status, body)
}

async fn post(
    app: &Router,
    uri: &str,
    token: &str,
    nonce: Option<&str>,
    body: &str,
) -> (StatusCode, Value) {
    let request = request(Method::POST, uri, Some(token), nonce, body);
    let (status, _, body) = send(app, request).await;
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

fn json(body: &[u8]) -> Value {
    serde_json::from_slice(body).expect("JSON body")
}

#[tokio::test]
async fn health_is_public() {
    let app = app().await;
    let (status, body) = get(&app, "/api/v1/health", None).await;
    assert_eq!(status, StatusCode::OK);
    let body = json(&body);
    assert_eq!(body["status"], "ok");
    assert_eq!(body["version"], "0.1.0");
    assert_eq!(body["mock_mode"], true);
    assert!(body["uptime_secs"].is_u64());
}

#[tokio::test]
async fn snapshot_requires_a_token_and_is_compact() {
    let app = app().await;
    for token in [None, Some("wrong")] {
        let (status, _) = get(&app, "/api/v1/snapshot", token).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    for token in [MOCK_READ_TOKEN, MOCK_ACTION_TOKEN] {
        let (status, body) = get(&app, "/api/v1/snapshot", Some(token)).await;
        assert_eq!(status, StatusCode::OK);
        assert!(body.len() < 4096, "snapshot is {} bytes", body.len());
    }

    let (_, body) = get(&app, "/api/v1/snapshot", Some(MOCK_READ_TOKEN)).await;
    let snapshot = json(&body);
    assert_eq!(snapshot["schema_version"], 1);
    assert_eq!(snapshot["host_name"], "homelab-mock");
    assert_eq!(snapshot["overall_severity"], "warning");
    assert_eq!(snapshot["active_alerts"][0]["rule_id"], "container_stopped");
    assert!(snapshot["active_alerts"][0]["snoozed_until_epoch"].is_null());
    assert_eq!(snapshot["quick_actions"].as_array().map(Vec::len), Some(3));
    assert_eq!(snapshot["docker"]["running"], 8);
    assert_eq!(snapshot["docker"]["stopped"], 1);
    for key in ["host", "thermal", "storage", "docker", "probes"] {
        assert!(snapshot[key].is_object(), "{key}");
    }
}

#[tokio::test]
async fn history_windows() {
    let app = app().await;
    for window in ["1h", "24h", "7d"] {
        let uri = format!("/api/v1/history?window={window}");
        let (status, body) = get(&app, &uri, Some(MOCK_READ_TOKEN)).await;
        assert_eq!(status, StatusCode::OK, "{window}");
        let body = json(&body);
        assert_eq!(body["window"], window);
        let points = body["points"].as_array().expect("points");
        assert!(!points.is_empty());
        assert!(points.len() <= 288);
        assert!(points[0]["containers_up"].is_u64());
    }
    let (status, _) = get(&app, "/api/v1/history?window=1y", Some(MOCK_READ_TOKEN)).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn alerts_can_be_snoozed_with_the_action_token() {
    let app = app().await;
    let (status, body) = get(&app, "/api/v1/alerts", Some(MOCK_READ_TOKEN)).await;
    assert_eq!(status, StatusCode::OK);
    let alerts = json(&body);
    assert!(alerts["recent"].is_array());
    let id = alerts["active"][0]["id"].as_str().expect("id").to_string();
    let uri = format!("/api/v1/alerts/{id}/snooze");
    let body = r#"{"duration":"15m"}"#;

    let (status, _) = post(&app, &uri, MOCK_READ_TOKEN, None, body).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (status, reply) = post(&app, &uri, MOCK_ACTION_TOKEN, None, body).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(reply["ok"], true);
    assert_eq!(reply["alert_id"], id.as_str());
    assert!(reply["snoozed_until_epoch"].is_i64());

    let (_, body) = get(&app, "/api/v1/snapshot", Some(MOCK_READ_TOKEN)).await;
    let snapshot = json(&body);
    assert_eq!(snapshot["overall_severity"], "ok");
    assert_eq!(snapshot["active_alerts"][0]["state"], "snoozed");

    let bad = r#"{"duration":"2d"}"#;
    let (status, _) = post(&app, &uri, MOCK_ACTION_TOKEN, None, bad).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let missing = "/api/v1/alerts/alert-999/snooze";
    let ok = r#"{"duration":"1h"}"#;
    let (status, _) = post(&app, missing, MOCK_ACTION_TOKEN, None, ok).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn actions_enforce_scope_nonce_and_cooldown() {
    let (state, app) = app_with(Config::mock_default()).await;
    let (status, body) = get(&app, "/api/v1/actions", Some(MOCK_READ_TOKEN)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["actions"][0]["id"], "restart_media");

    let uri = "/api/v1/actions/restart_media";
    let source = r#"{"source":"web"}"#;

    let (status, _) = post(&app, uri, MOCK_READ_TOKEN, Some("n1"), source).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    for nonce in [None, Some("   ")] {
        let (status, _) = post(&app, uri, MOCK_ACTION_TOKEN, nonce, source).await;
        assert_eq!(status, StatusCode::BAD_REQUEST);
    }

    let (status, first) = post(&app, uri, MOCK_ACTION_TOKEN, Some("n1"), source).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(first["ok"], true);
    assert_eq!(first["status"], "succeeded");
    assert_eq!(first["nonce"], "n1");

    let (status, repeat) = post(&app, uri, MOCK_ACTION_TOKEN, Some("n1"), "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(repeat, first);

    let request = request(
        Method::POST,
        uri,
        Some(MOCK_ACTION_TOKEN),
        Some("n2"),
        source,
    );
    let (status, headers, _) = send(&app, request).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(headers.contains_key(header::RETRY_AFTER));

    let (status, _) = post(
        &app,
        "/api/v1/actions/nope",
        MOCK_ACTION_TOKEN,
        Some("n3"),
        "",
    )
    .await;
    assert_eq!(status, StatusCode::NOT_FOUND);

    let audit = state.store.audit_entries().expect("audit");
    let executed = audit.iter().filter(|r| r.status == "succeeded").count();
    assert_eq!(executed, 1);
    // Two missing nonces, success, replay, cooldown and unknown.
    assert_eq!(audit.len(), 6);
}

#[tokio::test]
async fn protected_containers_cannot_be_restarted() {
    let mut config = Config::mock_default();
    config.actions[0].target = "caddy".to_string();
    let (_, app) = app_with(config).await;
    let uri = "/api/v1/actions/restart_media";
    let (status, body) = post(&app, uri, MOCK_ACTION_TOKEN, Some("p1"), "").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert!(body["error"].as_str().unwrap_or("").contains("protected"));
}

#[tokio::test]
async fn stream_starts_with_a_snapshot() {
    let app = app().await;
    let request = request(
        Method::GET,
        "/api/v1/stream",
        Some(MOCK_READ_TOKEN),
        None,
        "",
    );
    let response = app.oneshot(request).await.expect("response");
    assert_eq!(response.status(), StatusCode::OK);
    let mut body = response.into_body();
    let frame = tokio::time::timeout(Duration::from_secs(5), body.frame())
        .await
        .expect("frame in time")
        .expect("a frame")
        .expect("no error");
    let data = frame.into_data().expect("data frame");
    let text = String::from_utf8_lossy(&data);
    assert!(text.contains("event: snapshot"), "{text}");

    // Nothing else is due, so an open stream stays pending.
    let next = tokio::time::timeout(Duration::from_millis(200), body.frame()).await;
    assert!(next.is_err(), "stream ended or sent an unexpected frame");
}

#[tokio::test]
async fn stream_ends_on_shutdown() {
    let (state, app) = app_with(Config::mock_default()).await;
    let request = request(
        Method::GET,
        "/api/v1/stream",
        Some(MOCK_READ_TOKEN),
        None,
        "",
    );
    let response = app.oneshot(request).await.expect("response");
    let mut body = response.into_body();
    let first = tokio::time::timeout(Duration::from_secs(5), body.frame())
        .await
        .expect("frame in time");
    assert!(first.is_some());

    state.trigger_shutdown();
    let end = tokio::time::timeout(Duration::from_secs(5), body.frame())
        .await
        .expect("end in time");
    assert!(end.is_none());
}

#[tokio::test]
async fn serves_the_embedded_web_ui() {
    let app = app().await;
    let (status, headers, body) = send(&app, request(Method::GET, "/", None, None, "")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(headers[header::CONTENT_TYPE], "text/html");
    assert!(String::from_utf8_lossy(&body).contains("HomePulse"));

    for asset in ["/app.js", "/styles.css"] {
        let (status, _) = get(&app, asset, None).await;
        assert_eq!(status, StatusCode::OK, "{asset}");
    }
    let (status, _) = get(&app, "/missing.png", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, body) = get(&app, "/api/v1/nope", None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(json(&body)["ok"], false);
}
