//! HTTP API: authentication, errors and routing.

pub mod routes;

use std::sync::Arc;

use axum::extract::{Request, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use axum::Json;
use serde_json::json;

use crate::app::AppState;
use crate::config::AuthConfig;

pub use routes::router;

/// Ordered: `Action` includes everything `Read` can do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Scope {
    Read,
    Action,
}

/// Compare without an early exit on the first differing byte.
fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    let value = headers.get(header::AUTHORIZATION)?.to_str().ok()?;
    let (scheme, token) = value.split_once(' ')?;
    let token = token.trim();
    (scheme.eq_ignore_ascii_case("bearer") && !token.is_empty()).then_some(token)
}

/// The scope granted by the request's token, if it is valid.
pub fn scope_of(auth: &AuthConfig, headers: &HeaderMap) -> Option<Scope> {
    let token = bearer_token(headers)?.as_bytes();
    let action = constant_time_eq(token, auth.action_token.as_bytes());
    let read = constant_time_eq(token, auth.read_token.as_bytes());
    if action {
        Some(Scope::Action)
    } else if read {
        Some(Scope::Read)
    } else {
        None
    }
}

/// A JSON error: `{"ok":false,"error":"..."}`.
pub fn error_response(status: StatusCode, message: impl Into<String>) -> Response {
    let body = json!({ "ok": false, "error": message.into() });
    (status, Json(body)).into_response()
}

async fn require(state: &AppState, needed: Scope, request: Request, next: Next) -> Response {
    let granted = scope_of(&state.config.auth, request.headers());
    match granted {
        None => {
            let mut response =
                error_response(StatusCode::UNAUTHORIZED, "missing or invalid bearer token");
            response.headers_mut().insert(
                header::WWW_AUTHENTICATE,
                header::HeaderValue::from_static("Bearer"),
            );
            response
        }
        Some(scope) if scope < needed => {
            error_response(StatusCode::FORBIDDEN, "this token cannot perform actions")
        }
        Some(_) => next.run(request).await,
    }
}

pub async fn require_read(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    require(&state, Scope::Read, request, next).await
}

pub async fn require_action(
    State(state): State<Arc<AppState>>,
    request: Request,
    next: Next,
) -> Response {
    require(&state, Scope::Action, request, next).await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn headers(value: &str) -> HeaderMap {
        let mut headers = HeaderMap::new();
        headers.insert(header::AUTHORIZATION, value.parse().unwrap());
        headers
    }

    #[test]
    fn scopes_follow_tokens() {
        let auth = AuthConfig {
            read_token: "r".to_string(),
            action_token: "a".to_string(),
        };
        assert_eq!(scope_of(&auth, &headers("Bearer r")), Some(Scope::Read));
        assert_eq!(scope_of(&auth, &headers("bearer a")), Some(Scope::Action));
        assert_eq!(scope_of(&auth, &headers("Bearer x")), None);
        assert_eq!(scope_of(&auth, &headers("Basic r")), None);
        assert_eq!(scope_of(&AuthConfig::default(), &headers("Bearer ")), None);
    }
}
