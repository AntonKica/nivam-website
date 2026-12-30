//! Administrator-managed user lifecycle (docs/007-user-mgmt/user-management.md):
//! create users, issue single-use activation tokens, disable/reactivate/reset/remove.
//! All `/api/users*` routes are admin-only (`require_admin`); `/api/activation/{token}`
//! is anonymous. Errors follow ADR-003 (`{code, message}` via `ApiError`).

use std::collections::HashMap;

use argon2::{
    password_hash::{rand_core::OsRng, PasswordHasher, SaltString},
    Argon2,
};
use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use sqlx::PgPool;
use uuid::Uuid;

use crate::app::AppState;
use crate::auth::{require_admin, AppUser, Role, UserState, UserType};
use crate::error::{ApiError, ApiJson, ErrorBody};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct CreateUserRequest {
    username: String,
    /// Creation context. `admin` is seed-only (manual SQL) and rejected with 403 here;
    /// role/pos assignment happens separately via PUT /api/pos/{pos}/role-mapping.
    #[serde(rename = "type")]
    user_type: UserType,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RoleAssignmentResponse {
    role: Role,
    pos_code: String,
    /// Author-leader categories (empty for other roles).
    categories: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct UserRow {
    id: i32,
    username: String,
    state: UserState,
    /// Creation context (`admin` / `competition_official`); wire field is `type`.
    #[serde(rename = "type")]
    user_type: UserType,
    /// Username of the creating administrator (null for the seeded admin).
    created_by: Option<String>,
    roles: Vec<RoleAssignmentResponse>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ActivationTokenResponse {
    /// Single-use activation token; handed to the user out-of-band (no email yet).
    #[schema(value_type = String, example = "6adc4ee9-1871-42b7-818b-72fe593b0efc")]
    activation_token: Uuid,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ActivationInfo {
    username: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ActivateRequest {
    /// Plaintext password; the API hashes it (argon2) on activation.
    password: String,
}

fn validate_username(username: &str) -> Result<(), ApiError> {
    let ok = (3..=64).contains(&username.len())
        && username
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '.' | '_' | '-'));
    if ok {
        Ok(())
    } else {
        Err(ApiError::validation_failed(
            "username must be 3-64 chars of [a-z0-9._-]",
        ))
    }
}

fn validate_password(password: &str) -> Result<(), ApiError> {
    if (8..=128).contains(&password.len()) {
        Ok(())
    } else {
        Err(ApiError::validation_failed("password must be 8-128 chars"))
    }
}

/// Load one user with role assignments; 404 only if the row does not exist.
/// (`removed` users are still loadable here — the state is part of the response;
/// listings hide them in SQL, the action routes 404 them explicitly.)
async fn load_user_row(pool: &PgPool, id: i32) -> Result<UserRow, ApiError> {
    let u = sqlx::query!(
        "select u.username, u.state, u.type as user_type, cr.username as \"created_by?\" \
         from app_user u left join app_user cr on cr.id = u.created_by \
         where u.id = $1",
        id
    )
    .fetch_optional(pool)
    .await?
    .ok_or_else(|| ApiError::not_found("unknown user"))?;
    let state = UserState::from_code(&u.state)
        .ok_or_else(|| ApiError::internal("unknown state in app_user"))?;
    let user_type = UserType::from_code(&u.user_type)
        .ok_or_else(|| ApiError::internal("unknown type in app_user"))?;
    Ok(UserRow {
        id,
        username: u.username,
        state,
        user_type,
        created_by: u.created_by,
        roles: load_role_rows(pool, id).await?,
    })
}

async fn load_role_rows(
    pool: &PgPool,
    user_id: i32,
) -> Result<Vec<RoleAssignmentResponse>, ApiError> {
    let roles = sqlx::query!(
        "select role_code, pos_code from app_user_role where user_id = $1 order by role_code, pos_code",
        user_id
    )
    .fetch_all(pool)
    .await?;
    let cats = sqlx::query!(
        "select pos_code, category_code from app_user_role_category where user_id = $1 order by pos_code, category_code",
        user_id
    )
    .fetch_all(pool)
    .await?;
    let mut by_pos: HashMap<String, Vec<String>> = HashMap::new();
    for c in cats {
        by_pos.entry(c.pos_code).or_default().push(c.category_code);
    }
    let mut out = Vec::with_capacity(roles.len());
    for r in roles {
        let role = Role::from_code(&r.role_code)
            .ok_or_else(|| ApiError::internal("unknown role_code in app_user_role"))?;
        out.push(RoleAssignmentResponse {
            role,
            categories: by_pos.remove(&r.pos_code).unwrap_or_default(),
            pos_code: r.pos_code,
        });
    }
    Ok(out)
}

async fn user_state(pool: &PgPool, id: i32) -> Result<UserState, ApiError> {
    let s = sqlx::query_scalar!("select state from app_user where id = $1", id)
        .fetch_optional(pool)
        .await?
        .ok_or_else(|| ApiError::not_found("unknown user"))?;
    UserState::from_code(&s).ok_or_else(|| ApiError::internal("unknown state in app_user"))
}

#[utoipa::path(
    get,
    path = "/api/users",
    responses(
        (status = 200, description = "Users with state != removed, with role assignments", body = Vec<UserRow>),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn list_users(
    State(state): State<AppState>,
    auth: AppUser,
) -> Result<Json<Vec<UserRow>>, ApiError> {
    require_admin(&auth)?;
    let rows = sqlx::query!(
        "select u.id, u.username, u.state, u.type as user_type, cr.username as \"created_by?\" \
         from app_user u left join app_user cr on cr.id = u.created_by \
         where u.state <> 'removed' \
         order by u.username"
    )
    .fetch_all(&state.pool)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let user_state = UserState::from_code(&r.state)
            .ok_or_else(|| ApiError::internal("unknown state in app_user"))?;
        let user_type = UserType::from_code(&r.user_type)
            .ok_or_else(|| ApiError::internal("unknown type in app_user"))?;
        out.push(UserRow {
            id: r.id,
            username: r.username,
            state: user_state,
            user_type,
            created_by: r.created_by,
            roles: load_role_rows(&state.pool, r.id).await?,
        });
    }
    Ok(Json(out))
}

#[utoipa::path(
    post,
    path = "/api/users",
    request_body = CreateUserRequest,
    responses(
        (status = 201, description = "User created in state 'initial' (no password, no roles yet; roles via PUT /api/pos/{pos}/role-mapping)", body = UserRow),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator (or type='admin' attempted — admin is seed-only)", body = ErrorBody),
        (status = 409, description = "Duplicate username", body = ErrorBody),
        (status = 422, description = "Invalid payload", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn create_user(
    State(state): State<AppState>,
    auth: AppUser,
    ApiJson(payload): ApiJson<CreateUserRequest>,
) -> Result<(StatusCode, Json<UserRow>), ApiError> {
    require_admin(&auth)?;
    validate_username(&payload.username)?;
    if payload.user_type == UserType::Admin {
        return Err(ApiError::forbidden(
            "administrator is seed-only and cannot be created via the API",
        ));
    }
    let dup = sqlx::query_scalar!(
        "select count(*) from app_user where username = $1",
        &payload.username
    )
    .fetch_one(&state.pool)
    .await?
    .unwrap_or(0);
    if dup > 0 {
        return Err(ApiError::conflict("username already taken"));
    }
    let id = sqlx::query_scalar!(
        "insert into app_user (username, state, created_by, type) values ($1, 'initial', $2, $3) returning id",
        &payload.username,
        auth.id,
        payload.user_type.as_code()
    )
    .fetch_one(&state.pool)
    .await?;
    let row = load_user_row(&state.pool, id).await?;
    Ok((StatusCode::CREATED, Json(row)))
}

/// One author-leader entry of a pos role mapping.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct LeaderEntryRequest {
    user_id: i32,
    categories: Vec<String>,
}

/// Body of `PUT /api/pos/{pos}/role-mapping`: the COMPLETE desired mapping of the pos
/// (RFC 9110 PUT replace semantics on the mapping resource — omitting a user removes
/// their pos-scoped role). Applied in a single transaction.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct PosRoleMappingRequest {
    /// User id of the pos chairman, or null for none.
    chairman: Option<i32>,
    leaders: Vec<LeaderEntryRequest>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct UserRef {
    id: i32,
    username: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct LeaderEntryResponse {
    user_id: i32,
    username: String,
    categories: Vec<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct PosRoleMappingResponse {
    pos_code: String,
    chairman: Option<UserRef>,
    leaders: Vec<LeaderEntryResponse>,
}

/// 404 unless the user exists and is not `removed`; 403 if the user has `type = 'admin'` —
/// only `competition_official` users can hold pos-scoped roles (admin is seed-only).
async fn ensure_assignable(pool: &PgPool, id: i32) -> Result<(), ApiError> {
    let row = sqlx::query!(
        "select state, type as user_type from app_user where id = $1",
        id
    )
    .fetch_optional(pool)
    .await?;
    match row {
        None => Err(ApiError::not_found("unknown user")),
        Some(r) if r.state == "removed" => Err(ApiError::not_found("unknown user")),
        Some(r) if r.user_type == "admin" => Err(ApiError::forbidden(
            "admin users cannot hold pos-scoped roles",
        )),
        Some(_) => Ok(()),
    }
}

/// 409 if the user already holds `role` in a DIFFERENT pos (one pos per role per user).
async fn ensure_role_free_for_pos(
    pool: &PgPool,
    user_id: i32,
    role: Role,
    pos: &str,
) -> Result<(), ApiError> {
    let other: Option<String> = sqlx::query_scalar!(
        "select pos_code from app_user_role where user_id = $1 and role_code = $2 and pos_code <> $3",
        user_id,
        role.as_code(),
        pos
    )
    .fetch_optional(pool)
    .await?;
    if other.is_some() {
        return Err(ApiError::conflict(format!(
            "user already holds role '{}' in another pos",
            role.as_code()
        )));
    }
    Ok(())
}

#[utoipa::path(
    put,
    path = "/api/pos/{pos}/role-mapping",
    params(("pos" = String, Path, description = "Pos code")),
    request_body = PosRoleMappingRequest,
    responses(
        (status = 200, description = "Pos role mapping replaced atomically (single tx); one chairman per pos (DB unique index)", body = PosRoleMappingResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator, or an admin-type user referenced (only competition_official users hold pos roles)", body = ErrorBody),
        (status = 404, description = "Unknown pos, or unknown/removed user id", body = ErrorBody),
        (status = 409, description = "Category overlap, duplicate leader, or role held in another pos", body = ErrorBody),
        (status = 422, description = "Unknown category_code for this pos", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn update_pos_role_mapping(
    State(state): State<AppState>,
    auth: AppUser,
    Path(pos): Path<String>,
    ApiJson(payload): ApiJson<PosRoleMappingRequest>,
) -> Result<Json<PosRoleMappingResponse>, ApiError> {
    require_admin(&auth)?;
    let pos_exists = sqlx::query_scalar!("select count(*) from pos where code = $1", &pos)
        .fetch_one(&state.pool)
        .await?
        .unwrap_or(0);
    if pos_exists == 0 {
        return Err(ApiError::not_found("unknown pos"));
    }
    if let Some(cid) = payload.chairman {
        ensure_assignable(&state.pool, cid).await?;
        ensure_role_free_for_pos(&state.pool, cid, Role::Chairman, &pos).await?;
    }
    let known_cats = sqlx::query_scalar!(
        "select category_code from pos_category where pos_code = $1",
        &pos
    )
    .fetch_all(&state.pool)
    .await?;
    let mut seen_leaders: Vec<i32> = Vec::new();
    let mut seen_cats: Vec<&str> = Vec::new();
    for l in &payload.leaders {
        ensure_assignable(&state.pool, l.user_id).await?;
        ensure_role_free_for_pos(&state.pool, l.user_id, Role::AuthorLeader, &pos).await?;
        if seen_leaders.contains(&l.user_id) {
            return Err(ApiError::validation_failed("duplicate leader user_id"));
        }
        seen_leaders.push(l.user_id);
        for c in &l.categories {
            if !known_cats.contains(c) {
                return Err(ApiError::validation_failed(format!(
                    "unknown category_code '{c}' for pos '{pos}'"
                )));
            }
            if seen_cats.contains(&c.as_str()) {
                return Err(ApiError::conflict(
                    "category led by more than one author_leader in this pos",
                ));
            }
            seen_cats.push(c);
        }
    }
    // replace the whole mapping of this pos in one transaction; other-pos rows stay
    let mut tx = state.pool.begin().await?;
    sqlx::query!(
        "delete from app_user_role where pos_code = $1 and role_code in ('chairman', 'author_leader')",
        &pos
    )
    .execute(&mut *tx)
    .await?;
    if let Some(cid) = payload.chairman {
        sqlx::query!(
            "insert into app_user_role (user_id, role_code, pos_code) values ($1, 'chairman', $2)",
            cid,
            &pos
        )
        .execute(&mut *tx)
        .await?;
    }
    for l in &payload.leaders {
        sqlx::query!(
            "insert into app_user_role (user_id, role_code, pos_code) values ($1, 'author_leader', $2)",
            l.user_id,
            &pos
        )
        .execute(&mut *tx)
        .await?;
        for c in &l.categories {
            sqlx::query!(
                "insert into app_user_role_category (user_id, role_code, pos_code, category_code) values ($1, 'author_leader', $2, $3)",
                l.user_id,
                &pos,
                c
            )
            .execute(&mut *tx)
            .await?;
        }
    }
    tx.commit().await?;
    // response: resolve usernames
    let mut ids: Vec<i32> = payload.leaders.iter().map(|l| l.user_id).collect();
    if let Some(cid) = payload.chairman {
        ids.push(cid);
    }
    let names = sqlx::query!(
        "select id, username from app_user where id = any($1)",
        ids.as_slice()
    )
    .fetch_all(&state.pool)
    .await?;
    let name_of = |id: i32| {
        names
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.username.clone())
    };
    let chairman = payload
        .chairman
        .and_then(|cid| name_of(cid).map(|username| UserRef { id: cid, username }));
    let leaders = payload
        .leaders
        .iter()
        .map(|l| LeaderEntryResponse {
            user_id: l.user_id,
            username: name_of(l.user_id).unwrap_or_default(),
            categories: l.categories.clone(),
        })
        .collect();
    Ok(Json(PosRoleMappingResponse {
        pos_code: pos,
        chairman,
        leaders,
    }))
}

#[utoipa::path(
    post,
    path = "/api/users/{id}/activation-token",
    params(("id" = i32, Path, description = "User id")),
    responses(
        (status = 200, description = "New single-use activation token (user becomes 'pending_activation')", body = ActivationTokenResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator", body = ErrorBody),
        (status = 404, description = "Unknown or removed user", body = ErrorBody),
        (status = 409, description = "User already active", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn activation_token(
    State(state): State<AppState>,
    auth: AppUser,
    Path(id): Path<i32>,
) -> Result<Json<ActivationTokenResponse>, ApiError> {
    require_admin(&auth)?;
    match user_state(&state.pool, id).await? {
        UserState::Removed => return Err(ApiError::not_found("unknown user")),
        UserState::Active => return Err(ApiError::conflict("user is already active")),
        _ => {}
    }
    let mut tx = state.pool.begin().await?;
    // upsert: refresh token, expiry (created_on + 30 days) and reset `activated`
    let token = sqlx::query_scalar!(
        "insert into app_user_activation (user_id, expires_on) \
         values ($1, now() at time zone 'UTC' + interval '30 days') \
         on conflict (user_id) do update set \
            activation_token = gen_random_uuid(), \
            created_on = now() at time zone 'UTC', \
            expires_on = excluded.expires_on, \
            activated = false \
         returning activation_token",
        id
    )
    .fetch_one(&mut *tx)
    .await?;
    sqlx::query!(
        "update app_user set state = 'pending_activation' where id = $1",
        id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(Json(ActivationTokenResponse {
        activation_token: token,
    }))
}

/// Specification of one simple state transition (disable/reactivate/reset/remove).
struct Transition {
    /// Source states the transition is allowed from (anything else, except `removed` → 404, is a 409).
    allowed: &'static [UserState],
    new_state: UserState,
    strip_roles: bool,
    delete_activation: bool,
    conflict_msg: &'static str,
}

/// Shared body of the simple state transitions. `removed` users are 404 (hidden everywhere).
async fn transition(
    state: &AppState,
    auth: &AppUser,
    id: i32,
    spec: Transition,
) -> Result<Json<UserRow>, ApiError> {
    require_admin(auth)?;
    match user_state(&state.pool, id).await? {
        UserState::Removed => return Err(ApiError::not_found("unknown user")),
        s if !spec.allowed.contains(&s) => return Err(ApiError::conflict(spec.conflict_msg)),
        _ => {}
    }
    let mut tx = state.pool.begin().await?;
    sqlx::query!(
        "update app_user set state = $1 where id = $2",
        spec.new_state.as_code(),
        id
    )
    .execute(&mut *tx)
    .await?;
    if spec.strip_roles {
        sqlx::query!("delete from app_user_role where user_id = $1", id)
            .execute(&mut *tx)
            .await?;
    }
    if spec.delete_activation {
        sqlx::query!("delete from app_user_activation where user_id = $1", id)
            .execute(&mut *tx)
            .await?;
    }
    tx.commit().await?;
    Ok(Json(load_user_row(&state.pool, id).await?))
}

#[utoipa::path(
    post,
    path = "/api/users/{id}/disable",
    params(("id" = i32, Path, description = "User id")),
    responses(
        (status = 200, description = "User disabled (sessions die on next request)", body = UserRow),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator", body = ErrorBody),
        (status = 404, description = "Unknown or removed user", body = ErrorBody),
        (status = 409, description = "Invalid state transition", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn disable_user(
    State(state): State<AppState>,
    auth: AppUser,
    Path(id): Path<i32>,
) -> Result<Json<UserRow>, ApiError> {
    transition(
        &state,
        &auth,
        id,
        Transition {
            allowed: &[
                UserState::Active,
                UserState::PendingActivation,
                UserState::Initial,
            ],
            new_state: UserState::Disabled,
            strip_roles: false,
            delete_activation: false,
            conflict_msg: "user is already disabled",
        },
    )
    .await
}

#[utoipa::path(
    post,
    path = "/api/users/{id}/reactivate",
    params(("id" = i32, Path, description = "User id")),
    responses(
        (status = 200, description = "Disabled user reactivated", body = UserRow),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator", body = ErrorBody),
        (status = 404, description = "Unknown or removed user", body = ErrorBody),
        (status = 409, description = "Invalid state transition", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn reactivate_user(
    State(state): State<AppState>,
    auth: AppUser,
    Path(id): Path<i32>,
) -> Result<Json<UserRow>, ApiError> {
    transition(
        &state,
        &auth,
        id,
        Transition {
            allowed: &[UserState::Disabled],
            new_state: UserState::Active,
            strip_roles: false,
            delete_activation: false,
            conflict_msg: "only a disabled user can be reactivated",
        },
    )
    .await
}

#[utoipa::path(
    post,
    path = "/api/users/{id}/reset",
    params(("id" = i32, Path, description = "User id")),
    responses(
        (status = 200, description = "User reset: stays 'disabled', all role assignments removed; re-entry via a fresh activation token", body = UserRow),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator", body = ErrorBody),
        (status = 404, description = "Unknown or removed user", body = ErrorBody),
        (status = 409, description = "Invalid state transition", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn reset_user(
    State(state): State<AppState>,
    auth: AppUser,
    Path(id): Path<i32>,
) -> Result<Json<UserRow>, ApiError> {
    transition(
        &state,
        &auth,
        id,
        Transition {
            allowed: &[UserState::Disabled],
            new_state: UserState::Disabled,
            strip_roles: true,
            delete_activation: false,
            conflict_msg: "only a disabled user can be reset",
        },
    )
    .await
}

#[utoipa::path(
    post,
    path = "/api/users/{id}/remove",
    params(("id" = i32, Path, description = "User id")),
    responses(
        (status = 200, description = "User soft-removed: state 'removed', roles and activation row deleted; row kept for audit, hidden from listings", body = UserRow),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator", body = ErrorBody),
        (status = 404, description = "Unknown or removed user", body = ErrorBody),
        (status = 409, description = "Invalid state transition", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn remove_user(
    State(state): State<AppState>,
    auth: AppUser,
    Path(id): Path<i32>,
) -> Result<Json<UserRow>, ApiError> {
    transition(
        &state,
        &auth,
        id,
        Transition {
            allowed: &[UserState::Disabled],
            new_state: UserState::Removed,
            strip_roles: true,
            delete_activation: true,
            conflict_msg: "only a disabled user can be removed",
        },
    )
    .await
}

#[utoipa::path(
    get,
    path = "/api/activation/{token}",
    params(("token" = String, Path, description = "Activation token (uuid)")),
    responses(
        (status = 200, description = "Token valid; username of the user to activate", body = ActivationInfo),
        (status = 404, description = "Unknown, expired or already used token", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn activation_get(
    State(state): State<AppState>,
    Path(token): Path<Uuid>,
) -> Result<Json<ActivationInfo>, ApiError> {
    // unknown, expired and already-used tokens are indistinguishable (404, no state leak)
    let row = sqlx::query!(
        "select u.username from app_user_activation a \
         join app_user u on u.id = a.user_id \
         where a.activation_token = $1 and not a.activated \
           and a.expires_on > now() at time zone 'UTC'",
        token
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("unknown or expired activation token"))?;
    Ok(Json(ActivationInfo {
        username: row.username,
    }))
}

#[utoipa::path(
    post,
    path = "/api/activation/{token}",
    params(("token" = String, Path, description = "Activation token (uuid)")),
    request_body = ActivateRequest,
    responses(
        (status = 201, description = "Activated: password set, state 'active', token consumed", body = ActivationInfo),
        (status = 404, description = "Unknown or expired token", body = ErrorBody),
        (status = 409, description = "Token already used", body = ErrorBody),
        (status = 422, description = "Invalid password", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn activation_post(
    State(state): State<AppState>,
    Path(token): Path<Uuid>,
    ApiJson(payload): ApiJson<ActivateRequest>,
) -> Result<(StatusCode, Json<ActivationInfo>), ApiError> {
    validate_password(&payload.password)?;
    let row = sqlx::query!(
        "select a.user_id, u.username, a.activated, a.expires_on from app_user_activation a \
         join app_user u on u.id = a.user_id \
         where a.activation_token = $1",
        token
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("unknown or expired activation token"))?;
    if row.expires_on <= Utc::now().naive_utc() {
        return Err(ApiError::not_found("unknown or expired activation token"));
    }
    if row.activated {
        return Err(ApiError::conflict("activation token already used"));
    }
    let salt = SaltString::generate(&mut OsRng);
    let hash = Argon2::default()
        .hash_password(payload.password.as_bytes(), &salt)
        .map_err(|_| ApiError::internal("password hashing failed"))?
        .to_string();
    let mut tx = state.pool.begin().await?;
    sqlx::query!(
        "update app_user set password_hash = $1, state = 'active' where id = $2",
        hash,
        row.user_id
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "update app_user_activation set activated = true where user_id = $1",
        row.user_id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        Json(ActivationInfo {
            username: row.username,
        }),
    ))
}
