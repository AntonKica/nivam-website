use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::{
    extract::{FromRef, FromRequestParts, State},
    http::{request::Parts, StatusCode},
    response::Json,
};
use axum_extra::extract::cookie::{Cookie, Key, SameSite, SignedCookieJar};
use chrono::Utc;
use serde::{Deserialize, Serialize};

use crate::app::AppState;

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

fn session_value(user_id: i64) -> String {
    format!("{}:{}", user_id, Utc::now().timestamp() + SESSION_TTL_SECS)
}

#[utoipa::path(
    post,
    path = "/api/login",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Logged in; signed session cookie set", body = LoginResponse),
        (status = 401, description = "Invalid username or password")
    )
)]
pub async fn login(
    State(state): State<AppState>,
    jar: SignedCookieJar,
    Json(payload): Json<LoginRequest>,
) -> Result<(SignedCookieJar, Json<LoginResponse>), StatusCode> {
    let row = sqlx::query_as::<_, (i64, String)>(
        "select id::bigint, password_hash from app_user where username = $1",
    )
    .bind(&payload.username)
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::UNAUTHORIZED)?;

    let parsed = PasswordHash::new(&row.1).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if Argon2::default()
        .verify_password(payload.password_hash.as_bytes(), &parsed)
        .is_err()
    {
        return Err(StatusCode::UNAUTHORIZED);
    }

    sqlx::query("update app_user set last_logged_in = $1 where id = $2")
        .bind(Utc::now().naive_utc())
        .bind(row.0)
        .execute(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let jar = jar.add(
        Cookie::build((SESSION_COOKIE, session_value(row.0)))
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
    pub id: i64,
}

impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
    Key: FromRef<S>,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let jar = SignedCookieJar::<Key>::from_request_parts(parts, state)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let cookie = jar.get(SESSION_COOKIE).ok_or(StatusCode::UNAUTHORIZED)?;
        let (id, exp) = cookie
            .value()
            .split_once(':')
            .ok_or(StatusCode::UNAUTHORIZED)?;
        let id: i64 = id.parse().map_err(|_| StatusCode::UNAUTHORIZED)?;
        let exp: i64 = exp.parse().map_err(|_| StatusCode::UNAUTHORIZED)?;
        if exp < Utc::now().timestamp() {
            return Err(StatusCode::UNAUTHORIZED);
        }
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
        (status = 401, description = "Not logged in")
    )
)]
pub async fn me(
    State(state): State<AppState>,
    auth: AuthUser,
) -> Result<Json<MeResponse>, StatusCode> {
    let (username,) = sqlx::query_as::<_, (String,)>("select username from app_user where id = $1")
        .bind(auth.id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(Json(MeResponse { username }))
}
