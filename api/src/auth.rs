use argon2::{
    password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
    Argon2, PasswordHash, PasswordVerifier,
};
use axum::{
    extract::{FromRef, FromRequestParts, State},
    http::{request::Parts, StatusCode},
    response::Json,
};
use axum_extra::extract::cookie::{Cookie, Key, SameSite, SignedCookieJar};
use chrono::{NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPool;

use crate::app::AppState;
use crate::error::{ApiError, ApiJson, ErrorBody};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct LoginRequest {
    username: String,
    /// Plaintext password sent by the client (field name kept for client compatibility).
    password_hash: String,
}

/// Logged-in username (POST /api/login).
#[derive(Serialize, utoipa::ToSchema)]
pub struct LoginResponse {
    username: String,
}

const SESSION_COOKIE: &str = "nivam_session";
const SESSION_TTL_SECS: i64 = 7 * 24 * 60 * 60;

/// Fingerprint of the current password hash, bound into the session cookie value
/// (docs/009): a password change instantly invalidates all existing sessions,
/// without a session table — sessions stay stateless signed cookies. Uses the
/// trailing 12 chars of the argon2-encoded hash (the hash itself) — the leading
/// chars are the constant `$argon2id$v=…` algorithm prefix shared by all hashes.
fn password_fingerprint(password_hash: &str) -> String {
    let len = password_hash.chars().count();
    password_hash.chars().skip(len.saturating_sub(12)).collect()
}

fn session_value(user_id: i32, password_hash: &str) -> String {
    format!(
        "{}:{}:{}",
        user_id,
        Utc::now().timestamp() + SESSION_TTL_SECS,
        password_fingerprint(password_hash)
    )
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
        "select id, password_hash as \"password_hash?\", state from app_user where username = $1",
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

    // Only 'active' users may log in (docs/007-user-mgmt); anything else is a plain
    // 401 so the state is not leaked. Users in 'initial' have no password_hash yet.
    if UserState::from_code(&row.state) != Some(UserState::Active) {
        tracing::warn!(username = %payload.username, state = %row.state, "login failed: user not active");
        return Err(ApiError::unauthorized());
    }
    let Some(hash) = row.password_hash else {
        tracing::warn!(username = %payload.username, "login failed: no password set");
        return Err(ApiError::unauthorized());
    };

    let parsed =
        PasswordHash::new(&hash).map_err(|_| ApiError::internal("invalid stored password hash"))?;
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
        Cookie::build((SESSION_COOKIE, session_value(row.id, &hash)))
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

/// Hardcoded role enum (ADR-004), stored as `role_code` text in `app_user_role`.
/// `role` is a reserved word in PostgreSQL, so there is no role lookup table —
/// the CHECK constraint in migration 0004 mirrors these values.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    Administrator,
    Chairman,
    AuthorLeader,
}

impl Role {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "administrator" => Some(Role::Administrator),
            "chairman" => Some(Role::Chairman),
            "author_leader" => Some(Role::AuthorLeader),
            _ => None,
        }
    }

    pub fn as_code(&self) -> &'static str {
        match self {
            Role::Administrator => "administrator",
            Role::Chairman => "chairman",
            Role::AuthorLeader => "author_leader",
        }
    }
}

/// User lifecycle state (docs/007-user-mgmt), stored as `state` text with CHECK in
/// `app_user` (migration 0005). Same pattern as `Role`: hardcoded enum, no PG enum type.
/// Only `Active` users may log in or hold a session.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UserState {
    Initial,
    PendingActivation,
    Active,
    Disabled,
    Removed,
}

impl UserState {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "initial" => Some(UserState::Initial),
            "pending_activation" => Some(UserState::PendingActivation),
            "active" => Some(UserState::Active),
            "disabled" => Some(UserState::Disabled),
            "removed" => Some(UserState::Removed),
            _ => None,
        }
    }

    pub fn as_code(&self) -> &'static str {
        match self {
            UserState::Initial => "initial",
            UserState::PendingActivation => "pending_activation",
            UserState::Active => "active",
            UserState::Disabled => "disabled",
            UserState::Removed => "removed",
        }
    }
}

/// Creation context of an `app_user` (docs/007-user-mgmt), stored as `type` text with CHECK in
/// `app_user` (migration 0005); wire field is `type`. `Admin` is seed-only (manual SQL) — the
/// API only ever creates `competition_official` users. Extensible (e.g. a future 'secretary').
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, utoipa::ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum UserType {
    Admin,
    CompetitionOfficial,
}

impl UserType {
    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "admin" => Some(UserType::Admin),
            "competition_official" => Some(UserType::CompetitionOfficial),
            _ => None,
        }
    }

    pub fn as_code(&self) -> &'static str {
        match self {
            UserType::Admin => "admin",
            UserType::CompetitionOfficial => "competition_official",
        }
    }
}

/// One row of `app_user_role`: a role with its pos scope (`''` = global, administrator).
#[derive(Clone, Debug, Serialize, utoipa::ToSchema)]
pub struct RoleAssignment {
    pub role: Role,
    /// `''` = global scope (administrator); otherwise a pos code.
    pub pos_code: String,
    /// Categories the user leads under this role (author_leader only; `[]` otherwise).
    /// Serialized in `GET /api/me` for the auth-bar display (docs/009).
    pub categories: Vec<String>,
}

/// Authenticated user with roles resolved from the DB on every request (ADR-004):
/// grants/revocations apply immediately, roles are not stored in the session cookie.
/// `password_hash` never leaves this module.
pub struct AppUser {
    pub id: i32,
    pub username: String,
    /// Creation context (`admin` / `competition_official`); seed-only for admin.
    pub user_type: UserType,
    pub last_logged_in: Option<NaiveDateTime>,
    pub roles: Vec<RoleAssignment>,
    /// `(pos_code, category_code)` pairs the user leads (rows of `app_user_role_category`);
    /// an author-leader with an empty list leads no category.
    pub leader_categories: Vec<(String, String)>,
}

impl AppUser {
    pub fn is_admin(&self) -> bool {
        self.roles.iter().any(|r| r.role == Role::Administrator)
    }

    /// Admin or chairman of this pos.
    pub fn can_chair(&self, pos_code: &str) -> bool {
        self.is_admin()
            || self
                .roles
                .iter()
                .any(|r| r.role == Role::Chairman && r.pos_code == pos_code)
    }

    /// Author-leader of this exact category (explicit list; empty = none).
    pub fn can_lead(&self, pos_code: &str, category_code: &str) -> bool {
        self.leader_categories
            .iter()
            .any(|(p, c)| p == pos_code && c == category_code)
    }

    /// May submit/delete documents of this pos/category:
    /// admin, chairman of the pos, or author-leader of the category.
    pub fn can_manage_documents(&self, pos_code: &str, category_code: &str) -> bool {
        self.can_chair(pos_code) || self.can_lead(pos_code, category_code)
    }
}

/// Guard for admin-only routes (ADR-004): 403 unless the user has the administrator role.
pub fn require_admin(auth: &AppUser) -> Result<(), ApiError> {
    if auth.is_admin() {
        Ok(())
    } else {
        Err(ApiError::forbidden(
            "only administrator may access this resource",
        ))
    }
}

/// Load the user row + role assignments; 401 if the user no longer exists or is not
/// `active` (docs/007-user-mgmt: disable/remove kills existing sessions on the next request).
async fn resolve_app_user(id: i32, fingerprint: &str, pool: &PgPool) -> Result<AppUser, ApiError> {
    let user = sqlx::query!(
        "select username, last_logged_in, state, type as user_type, password_hash as \"password_hash?\" from app_user where id = $1",
        id
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(ApiError::unauthorized)?;
    if UserState::from_code(&user.state) != Some(UserState::Active) {
        return Err(ApiError::unauthorized());
    }
    // docs/009: the cookie carries the password-hash fingerprint from login time;
    // a password change therefore invalidates all existing sessions.
    let Some(hash) = &user.password_hash else {
        return Err(ApiError::unauthorized());
    };
    if password_fingerprint(hash) != fingerprint {
        return Err(ApiError::unauthorized());
    }
    let user_type = UserType::from_code(&user.user_type)
        .ok_or_else(|| ApiError::internal("unknown type in app_user"))?;
    let cat_rows = sqlx::query!(
        "select pos_code, category_code from app_user_role_category where user_id = $1 order by pos_code, category_code",
        id
    )
    .fetch_all(pool)
    .await?;
    let leader_categories: Vec<(String, String)> = cat_rows
        .into_iter()
        .map(|r| (r.pos_code, r.category_code))
        .collect();
    let role_rows = sqlx::query!(
        "select role_code, pos_code from app_user_role where user_id = $1 order by role_code, pos_code",
        id
    )
    .fetch_all(pool)
    .await?;
    let mut roles = Vec::with_capacity(role_rows.len());
    for r in role_rows {
        let role = Role::from_code(&r.role_code)
            .ok_or_else(|| ApiError::internal("unknown role_code in app_user_role"))?;
        // docs/009: /api/me carries the led categories per role assignment
        let categories = leader_categories
            .iter()
            .filter(|(p, _)| *p == r.pos_code)
            .map(|(_, c)| c.clone())
            .collect();
        roles.push(RoleAssignment {
            role,
            pos_code: r.pos_code,
            categories,
        });
    }
    Ok(AppUser {
        id,
        username: user.username,
        user_type,
        last_logged_in: user.last_logged_in,
        roles,
        leader_categories,
    })
}

/// Parse the session cookie value `"<user_id>:<expiry_ts>:<password_fingerprint>"`;
/// `None` if malformed or expired (docs/009: 3-part format — old 2-part cookies are
/// rejected, those sessions simply log in again).
fn parse_session(value: &str) -> Option<(i32, String)> {
    let (rest, fingerprint) = value.rsplit_once(':')?;
    let (id, exp) = rest.split_once(':')?;
    let id: i32 = id.parse().ok()?;
    let exp: i64 = exp.parse().ok()?;
    if exp < Utc::now().timestamp() {
        return None;
    }
    Some((id, fingerprint.to_string()))
}

fn parse_session_id(value: &str) -> Option<i32> {
    parse_session(value).map(|(id, _)| id)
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

impl<S> FromRequestParts<S> for AppUser
where
    S: Send + Sync,
    Key: FromRef<S>,
    AppState: FromRef<S>,
{
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let jar = SignedCookieJar::<Key>::from_request_parts(parts, state)
            .await
            .map_err(|_| ApiError::internal("cookie jar error"))?;
        let cookie = jar.get(SESSION_COOKIE).ok_or_else(ApiError::unauthorized)?;
        let (id, fingerprint) = parse_session(cookie.value()).ok_or_else(ApiError::unauthorized)?;
        let pool = &AppState::from_ref(state).pool;
        resolve_app_user(id, &fingerprint, pool).await
    }
}

/// Currently logged-in user (GET /api/me; docs/009 auth bar, docs/010 contact).
#[derive(Serialize, utoipa::ToSchema)]
pub struct MeResponse {
    id: i32,
    username: String,
    /// Creation context of the user; client route guards check `admin`.
    #[serde(rename = "type")]
    user_type: UserType,
    /// Role assignments of the logged-in user (client route guards check `administrator`).
    roles: Vec<RoleAssignment>,
    /// Contact data (pii_contact, migration 0006, docs/010); null when the user has none.
    #[schema(required)]
    contact: Option<crate::users::ContactInfo>,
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
    auth: AppUser,
) -> Result<Json<MeResponse>, ApiError> {
    // docs/010: the contact is loaded only in this handler, not in `resolve_app_user` —
    // AppUser stays lean on every other authenticated request.
    let contact = crate::users::load_contact(&state.pool, auth.id).await?;
    Ok(Json(MeResponse {
        id: auth.id,
        username: auth.username,
        user_type: auth.user_type,
        roles: auth.roles,
        contact,
    }))
}

#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct UpdateMeRequest {
    username: String,
    /// New contact data; `null` (or all fields empty) deletes the pii_contact row (docs/010).
    #[serde(default)]
    contact: Option<crate::users::ContactInfo>,
}

#[utoipa::path(
    put,
    path = "/api/me",
    request_body = UpdateMeRequest,
    responses(
        (status = 200, description = "Profile updated; returns the updated /api/me body. Sessions stay valid — the cookie carries user id + password fingerprint, not the username", body = MeResponse),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 409, description = "Username already taken by another user (nothing changed)", body = ErrorBody),
        (status = 422, description = "Invalid username or contact field", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
/// Update the logged-in user's own username and contact (docs/010, /account page): one tx —
/// username validation (422) + uniqueness against OTHER users (409), contact validation
/// (422), upsert into `pii_contact` (`contact: null` / all-empty deletes the row).
/// A username change does NOT invalidate sessions; the new username applies at next login.
pub async fn update_me(
    State(state): State<AppState>,
    auth: AppUser,
    ApiJson(payload): ApiJson<UpdateMeRequest>,
) -> Result<Json<MeResponse>, ApiError> {
    crate::users::validate_username(&payload.username)?;
    let contact = payload
        .contact
        .as_ref()
        .map(crate::users::normalize_contact)
        .filter(|c| !crate::users::contact_is_empty(c));
    if let Some(c) = &contact {
        if let Some((field, msg)) = crate::users::validate_contact(c) {
            return Err(ApiError::validation_failed(format!("{field}: {msg}")));
        }
    }
    let taken = sqlx::query_scalar!(
        "select exists(select 1 from app_user where username = $1 and id <> $2)",
        payload.username,
        auth.id
    )
    .fetch_one(&state.pool)
    .await?
    .unwrap_or(false);
    if taken {
        return Err(ApiError::conflict("username already taken"));
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query!(
        "update app_user set username = $1 where id = $2",
        payload.username,
        auth.id
    )
    .execute(&mut *tx)
    .await?;
    match &contact {
        Some(c) => {
            sqlx::query!(
                "insert into pii_contact \
                 (user_id, title_before, first_name, middle_name, last_name, title_after, email, phone) \
                 values ($1, $2, $3, $4, $5, $6, $7, $8) \
                 on conflict (user_id) do update set \
                    title_before = excluded.title_before, \
                    first_name = excluded.first_name, \
                    middle_name = excluded.middle_name, \
                    last_name = excluded.last_name, \
                    title_after = excluded.title_after, \
                    email = excluded.email, \
                    phone = excluded.phone",
                auth.id,
                c.title_before.clone(),
                c.first_name.clone(),
                c.middle_name.clone(),
                c.last_name.clone(),
                c.title_after.clone(),
                c.email.clone(),
                c.phone.clone()
            )
            .execute(&mut *tx)
            .await?;
        }
        None => {
            sqlx::query!("delete from pii_contact where user_id = $1", auth.id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(Json(MeResponse {
        id: auth.id,
        username: payload.username,
        user_type: auth.user_type,
        roles: auth.roles,
        contact: crate::users::load_contact(&state.pool, auth.id).await?,
    }))
}

/// POST /api/me/password body (docs/009): old password + new password + confirmation;
/// 204 invalidates all sessions via the cookie fingerprint.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct ChangePasswordRequest {
    old_password: String,
    new_password: String,
    confirm_new_password: String,
}

#[utoipa::path(
    post,
    path = "/api/me/password",
    request_body = ChangePasswordRequest,
    responses(
        (status = 204, description = "Password changed; all existing sessions invalidated", body = ()),
        (status = 400, description = "Malformed request body", body = ErrorBody),
        (status = 401, description = "Not logged in, or wrong old password", body = ErrorBody),
        (status = 422, description = "new_password empty/too weak, or != confirm_new_password", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
/// Change the logged-in user's password (docs/009, backlog (f)): requires the old
/// password and a confirmation. On success every existing session is invalidated via
/// the cookie fingerprint (see `password_fingerprint`), so the user is logged out.
pub async fn change_password(
    State(state): State<AppState>,
    auth: AppUser,
    ApiJson(payload): ApiJson<ChangePasswordRequest>,
) -> Result<StatusCode, ApiError> {
    if payload.new_password.is_empty() || payload.new_password != payload.confirm_new_password {
        return Err(ApiError::validation_failed(
            "new_password and confirm_new_password must match",
        ));
    }
    crate::users::validate_password(&payload.new_password)?;
    let row = sqlx::query!(
        "select password_hash as \"password_hash?\" from app_user where id = $1",
        auth.id
    )
    .fetch_one(&state.pool)
    .await?;
    let Some(old_hash) = row.password_hash else {
        return Err(ApiError::unauthorized());
    };
    let parsed = PasswordHash::new(&old_hash)
        .map_err(|_| ApiError::internal("invalid stored password hash"))?;
    if Argon2::default()
        .verify_password(payload.old_password.as_bytes(), &parsed)
        .is_err()
    {
        // attempted username is logged; the passwords are never logged
        tracing::warn!(username = %auth.username, "password change failed: bad old password");
        return Err(ApiError::unauthorized());
    }
    let salt = SaltString::generate(&mut OsRng);
    let new_hash = Argon2::default()
        .hash_password(payload.new_password.as_bytes(), &salt)
        .map_err(|_| ApiError::internal("password hashing failed"))?
        .to_string();
    sqlx::query!(
        "update app_user set password_hash = $1 where id = $2",
        new_hash,
        auth.id
    )
    .execute(&state.pool)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
