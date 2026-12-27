//! Logging setup and request-level error logging (backlog item 2).
//!
//! - `init_subscriber` installs a `tracing` fmt subscriber; `RUST_LOG` controls the
//!   level (default `info`). systemd captures stdout/stderr into the journal.
//! - `log_errors` middleware logs every 4xx/5xx response with method, path, status,
//!   the logged-in user id (if any — tamper detection) and the ADR-003 error body.
//!   2xx responses are not logged; raise `RUST_LOG` to `trace`/`debug` when debugging.

use axum::{
    body::Body,
    extract::{Request, State},
    middleware::Next,
    response::Response,
};
use tracing_subscriber::EnvFilter;

use crate::app::AppState;

pub fn init_subscriber() {
    tracing_subscriber::fmt()
        .with_env_filter(EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into()))
        .init();
}

/// Log failed requests (4xx `warn!`, 5xx `error!`) with the authenticated user id when
/// the session cookie is valid, so tampered/invalid requests are attributable.
pub async fn log_errors(State(state): State<AppState>, request: Request, next: Next) -> Response {
    let (mut parts, body) = request.into_parts();
    let user_id = crate::auth::user_id_from_parts(&mut parts, &state).await;
    let method = parts.method.clone();
    let path = parts.uri.path().to_string();
    let response = next.run(Request::from_parts(parts, body)).await;
    let status = response.status();
    if !status.is_client_error() && !status.is_server_error() {
        return response;
    }
    let (parts, body) = response.into_parts();
    let bytes = axum::body::to_bytes(body, 1024 * 1024)
        .await
        .unwrap_or_default();
    if status.is_server_error() {
        tracing::error!(
            method = %method,
            path = %path,
            status = status.as_u16(),
            user_id = ?user_id,
            body = %String::from_utf8_lossy(&bytes),
            "request failed"
        );
    } else {
        tracing::warn!(
            method = %method,
            path = %path,
            status = status.as_u16(),
            user_id = ?user_id,
            body = %String::from_utf8_lossy(&bytes),
            "request failed"
        );
    }
    Response::from_parts(parts, Body::from(bytes))
}
