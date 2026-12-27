use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::{
    extract::{FromRef, FromRequestParts, State},
    http::request::Parts,
    response::Json,
};
use axum_extra::extract::cookie::{Cookie, Key, SameSite, SignedCookieJar};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::app::AppState;
use crate::error::{ApiError, ApiJson, ErrorBody};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoginRequest {
    username: String,
    /// Plaintext password sent by the client (field name kept for client compatibility).
    password_hash: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct LoginResponse {
    username: String,
}

const SESSION_COOKIE: &str = "nivam_session";
const SESSION_TTL_SECS: i64 = 7 * 24 * 60 * 60;

fn session_value(user_id: i32) -> String {
    format!("{}:{}", user_id, Utc::now().timestamp() + SESSION_TTL_SECS)
}

#[utoipa::path(
    post,
    path = "/api/login",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Logged in; signed session cookie set", body = LoginResponse),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Invalid username or password", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn login(
    State(state): State<AppState>,
    jar: SignedCookieJar,
    ApiJson(payload): ApiJson<LoginRequest>,
) -> Result<(SignedCookieJar, Json<LoginResponse>), ApiError> {
    let row = sqlx::query!(
        "select id, password_hash from app_user where username = $1",
        &payload.username
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| {
        // attempted username is logged (tamper/brute-force detection); the
        // password is never logged
        tracing::warn!(username = %payload.username, "login failed: unknown user");
        ApiError::unauthorized()
    })?;

    let parsed = PasswordHash::new(&row.password_hash)
        .map_err(|_| ApiError::internal("invalid stored password hash"))?;
    if Argon2::default()
        .verify_password(payload.password_hash.as_bytes(), &parsed)
        .is_err()
    {
        tracing::warn!(username = %payload.username, "login failed: bad password");
        return Err(ApiError::unauthorized());
    }

    sqlx::query!(
        "update app_user set last_logged_in = $1 where id = $2",
        Utc::now().naive_utc(),
        row.id
    )
    .execute(&state.pool)
    .await?;

    let jar = jar.add(
        Cookie::build((SESSION_COOKIE, session_value(row.id)))
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .build(),
    );

    Ok((
        jar,
        Json(LoginResponse {
            username: payload.username,
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/api/logout",
    responses((status = 200, description = "Logged out; session cookie cleared"))
)]
pub async fn logout(jar: SignedCookieJar) -> SignedCookieJar {
    jar.remove(Cookie::build((SESSION_COOKIE, "")).path("/").build())
}

pub struct AuthUser {
    pub id: i32,
}

/// Parse the session cookie value `"<user_id>:<expiry_ts>"`; `None` if malformed
/// or expired.
fn parse_session_id(value: &str) -> Option<i32> {
    let (id, exp) = value.split_once(':')?;
    let id: i32 = id.parse().ok()?;
    let exp: i64 = exp.parse().ok()?;
    if exp < Utc::now().timestamp() {
        return None;
    }
    Some(id)
}

/// Non-failing session check used by the logging middleware (`crate::logging`):
/// the user id of a valid, unexpired session cookie, if present.
pub async fn user_id_from_parts<S>(parts: &mut Parts, state: &S) -> Option<i32>
where
    S: Send + Sync,
    Key: FromRef<S>,
{
    let jar = SignedCookieJar::<Key>::from_request_parts(parts, state)
        .await
        .ok()?;
    let cookie = jar.get(SESSION_COOKIE)?;
    parse_session_id(cookie.value())
}

impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
    Key: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let jar = SignedCookieJar::<Key>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::internal("cookie jar error"))?;
        let cookie = jar.get(SESSION_COOKIE).ok_or_else(ApiError::unauthorized)?;
        let id = parse_session_id(cookie.value()).ok_or_else(ApiError::unauthorized)?;
        Ok(AuthUser { id })
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct MeResponse {
    username: String,
}

#[utoipa::path(
    get,
    path = "/api/me",
    responses(
        (status = 200, description = "Currently logged-in user", body = MeResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn me(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<MeResponse>, ApiError> {
    let row = sqlx::query!("select username from app_user where id = $1", auth.id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(ApiError::unauthorized)?;
    Ok(Json(MeResponse {
        username: row.username,
    }))
}
