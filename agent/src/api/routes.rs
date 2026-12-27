//! Route table and handlers.

use std::convert::Infallible;
use std::sync::Arc;
use std::time::Duration;

use axum::body::Bytes;
use axum::extract::rejection::JsonRejection;
use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, HeaderName, HeaderValue, Method, StatusCode, Uri};
use axum::middleware::from_fn_with_state;
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use futures_util::{stream, Stream, StreamExt};
use rust_embed::RustEmbed;
use serde::Deserialize;
use tokio_stream::wrappers::BroadcastStream;
use tower_http::cors::{AllowOrigin, CorsLayer};
use tower_http::limit::RequestBodyLimitLayer;
use tower_http::trace::TraceLayer;

use super::{error_response, require_action, require_read};
use crate::actions::ActionError;
use crate::app::{epoch_now, AppState, Event};
use crate::models::{
    ActionRequest, ActionsResponse, AlertsResponse, Health, HistoryResponse, SnoozeRequest,
    SnoozeResponse,
};
use crate::storage::HistoryWindow;

const NONCE_HEADER: &str = "x-action-nonce";
const MAX_BODY_BYTES: usize = 4096;
const RECENT_ALERTS: u32 = 50;
const CONTENT_SECURITY_POLICY: &str =
    "default-src 'self'; img-src 'self' data:; base-uri 'none'; frame-ancestors 'none'";

#[derive(RustEmbed)]
#[folder = "web/"]
struct WebAssets;

fn cors_layer(origins: &[String]) -> Option<CorsLayer> {
    let allowed: Vec<HeaderValue> = origins.iter().filter_map(|o| o.parse().ok()).collect();
    if allowed.is_empty() {
        return None;
    }
    Some(
        CorsLayer::new()
            .allow_origin(AllowOrigin::list(allowed))
            .allow_methods([Method::GET, Method::POST])
            .allow_headers([
                header::AUTHORIZATION,
                header::CONTENT_TYPE,
                HeaderName::from_static(NONCE_HEADER),
            ]),
    )
}

pub fn router(state: Arc<AppState>) -> Router {
    let read = Router::new()
        .route("/api/v1/snapshot", get(snapshot))
        .route("/api/v1/history", get(history))
        .route("/api/v1/alerts", get(alerts))
        .route("/api/v1/actions", get(actions))
        .route("/api/v1/stream", get(events))
        .route_layer(from_fn_with_state(Arc::clone(&state), require_read));
    let write = Router::new()
        .route("/api/v1/alerts/:id/snooze", post(snooze))
        .route("/api/v1/actions/:id", post(run_action))
        .route_layer(from_fn_with_state(Arc::clone(&state), require_action));

    let mut router = Router::new()
        .route("/api/v1/health", get(health))
        .merge(read)
        .merge(write)
        .fallback(static_asset)
        .layer(RequestBodyLimitLayer::new(MAX_BODY_BYTES))
        .layer(TraceLayer::new_for_http());
    if let Some(cors) = cors_layer(&state.config.server.cors_allowed_origins) {
        router = router.layer(cors);
    }
    router.with_state(state)
}

async fn health(State(state): State<Arc<AppState>>) -> Json<Health> {
    Json(Health {
        status: "ok".to_string(),
        version: env!("CARGO_PKG_VERSION").to_string(),
        mock_mode: state.mock,
        uptime_secs: state.uptime_secs(),
    })
}

async fn snapshot(State(state): State<Arc<AppState>>) -> Response {
    (
        [(header::CACHE_CONTROL, "no-store")],
        Json(state.snapshot()),
    )
        .into_response()
}

#[derive(Deserialize)]
struct HistoryQuery {
    window: Option<String>,
}

async fn history(
    State(state): State<Arc<AppState>>,
    Query(query): Query<HistoryQuery>,
) -> Response {
    let requested = query.window.as_deref().unwrap_or("1h");
    let Some(window) = HistoryWindow::parse(requested) else {
        return error_response(StatusCode::BAD_REQUEST, "window must be 1h, 24h or 7d");
    };
    match state.store.history(window, epoch_now()) {
        Ok(points) => Json(HistoryResponse {
            window: window.as_str().to_string(),
            points,
        })
        .into_response(),
        Err(err) => {
            tracing::error!(error = %err, "history query failed");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "history unavailable")
        }
    }
}

async fn alerts(State(state): State<Arc<AppState>>) -> Response {
    match state.store.recent_alerts(RECENT_ALERTS) {
        Ok(recent) => Json(AlertsResponse {
            active: state.active_alerts(),
            recent,
        })
        .into_response(),
        Err(err) => {
            tracing::error!(error = %err, "alert query failed");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "alerts unavailable")
        }
    }
}

async fn actions(State(state): State<Arc<AppState>>) -> Json<ActionsResponse> {
    Json(ActionsResponse {
        actions: state.runner.quick_actions(),
    })
}

async fn snooze(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    body: Result<Json<SnoozeRequest>, JsonRejection>,
) -> Response {
    let Ok(Json(request)) = body else {
        return error_response(
            StatusCode::BAD_REQUEST,
            "body must be {\"duration\":\"15m\"|\"1h\"|\"8h\"}",
        );
    };
    match state.snooze(&id, request.duration, epoch_now()) {
        Some(until) => Json(SnoozeResponse {
            ok: true,
            alert_id: id,
            snoozed_until_epoch: until,
        })
        .into_response(),
        None => error_response(StatusCode::NOT_FOUND, "no active alert with that id"),
    }
}

async fn run_action(
    State(state): State<Arc<AppState>>,
    Path(id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let request = if body.is_empty() {
        ActionRequest::default()
    } else {
        match serde_json::from_slice(&body) {
            Ok(request) => request,
            Err(_) => {
                return error_response(
                    StatusCode::BAD_REQUEST,
                    "body must be {\"source\":\"web\"|\"mobile\"|\"wear\"}",
                )
            }
        }
    };
    // A non-ASCII header value is reported as an invalid nonce, not a missing one.
    let nonce = headers
        .get(NONCE_HEADER)
        .map(|value| value.to_str().unwrap_or("\u{fffd}").to_string());

    // A separate task keeps running if the client disconnects.
    let runner = Arc::clone(&state.runner);
    let task = tokio::spawn(async move {
        runner
            .execute(&id, nonce.as_deref(), request.source, epoch_now())
            .await
    });
    match task.await {
        // A dispatched action that failed is still 200, with `ok: false`.
        Ok(Ok(result)) => Json(result).into_response(),
        Ok(Err(error)) => action_error(error),
        Err(err) => {
            tracing::error!(error = %err, "action task failed");
            error_response(StatusCode::INTERNAL_SERVER_ERROR, "action failed")
        }
    }
}

fn action_error(error: ActionError) -> Response {
    let status = match &error {
        ActionError::UnknownAction => StatusCode::NOT_FOUND,
        ActionError::MissingNonce | ActionError::InvalidNonce => StatusCode::BAD_REQUEST,
        ActionError::NonceConflict => StatusCode::CONFLICT,
        ActionError::Protected(_) => StatusCode::FORBIDDEN,
        ActionError::Cooldown { .. } => StatusCode::TOO_MANY_REQUESTS,
        ActionError::Storage(_) => StatusCode::INTERNAL_SERVER_ERROR,
    };
    let message = match &error {
        ActionError::Storage(detail) => {
            tracing::error!(error = %detail, "action audit failed");
            "audit storage unavailable".to_string()
        }
        other => other.to_string(),
    };
    let mut response = error_response(status, message);
    if let ActionError::Cooldown { retry_after_secs } = error {
        response
            .headers_mut()
            .insert(header::RETRY_AFTER, HeaderValue::from(retry_after_secs));
    }
    response
}

fn sse_event(event: Event) -> SseEvent {
    let (name, data) = match event {
        Event::Snapshot(data) => ("snapshot", data),
        Event::Alert(data) => ("alert", data),
    };
    SseEvent::default().event(name).data(data.as_ref())
}

async fn events(
    State(state): State<Arc<AppState>>,
) -> Sse<impl Stream<Item = Result<SseEvent, Infallible>>> {
    // Subscribe before reading the current snapshot so nothing is missed.
    let receiver = state.subscribe();
    let initial = serde_json::to_string(&state.snapshot())
        .ok()
        .map(|json| Event::Snapshot(json.into()));
    let updates = BroadcastStream::new(receiver).filter_map(|item| std::future::ready(item.ok()));
    // The body can outlive the router, so the stream keeps the state alive.
    // Otherwise both channels close and it looks like a shutdown.
    let shutdown = async move { state.shutdown_requested().await };
    let stream = stream::iter(initial)
        .chain(updates)
        .map(|event| Ok(sse_event(event)))
        .take_until(shutdown);
    Sse::new(stream).keep_alive(KeepAlive::new().interval(Duration::from_secs(15)))
}

async fn static_asset(method: Method, uri: Uri) -> Response {
    let path = uri.path();
    if path == "/api" || path.starts_with("/api/") {
        return error_response(StatusCode::NOT_FOUND, "no such endpoint");
    }
    if method != Method::GET && method != Method::HEAD {
        return StatusCode::METHOD_NOT_ALLOWED.into_response();
    }
    let name = match path.trim_start_matches('/') {
        "" => "index.html",
        other => other,
    };
    let Some(file) = WebAssets::get(name) else {
        return (StatusCode::NOT_FOUND, "not found").into_response();
    };
    let mime = mime_guess::from_path(name).first_or_octet_stream();
    let headers = [
        (header::CONTENT_TYPE, mime.essence_str().to_string()),
        (header::CACHE_CONTROL, "no-cache".to_string()),
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
        (header::REFERRER_POLICY, "no-referrer".to_string()),
        (
            header::CONTENT_SECURITY_POLICY,
            CONTENT_SECURITY_POLICY.to_string(),
        ),
    ];
    (headers, file.data.into_owned()).into_response()
}
