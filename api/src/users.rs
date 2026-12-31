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
use crate::error::{ApiError, ApiJson, ErrorBody, RowError};

/// Contact data of a user (docs/010-user-contacts): one row of `pii_contact`
/// (migration 0006), 1:0..1 with `app_user`. All fields optional; whitespace-only
/// normalizes to NULL. The wire shape is shared by `GET /api/me`, `UserRow.contact`,
/// `PUT /api/me` and the CSV import (docs/008).
///
/// serde always serializes every key (null = NULL), so all fields are marked
/// `required` in the schema — generated client types then match the wire shape
/// (required-nullable, like `client/src/app/core/pure.ts::ContactInfo`).
#[derive(Clone, Debug, Default, Deserialize, Serialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct ContactInfo {
    #[schema(required)]
    pub title_before: Option<String>,
    #[schema(required)]
    pub first_name: Option<String>,
    #[schema(required)]
    pub middle_name: Option<String>,
    #[schema(required)]
    pub last_name: Option<String>,
    #[schema(required)]
    pub title_after: Option<String>,
    #[schema(required)]
    pub email: Option<String>,
    #[schema(required)]
    pub phone: Option<String>,
}

/// Trim every field; empty/whitespace-only becomes None (NULL in the DB).
pub(crate) fn normalize_contact(c: &ContactInfo) -> ContactInfo {
    let n = |v: &Option<String>| -> Option<String> {
        v.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
    };
    ContactInfo {
        title_before: n(&c.title_before),
        first_name: n(&c.first_name),
        middle_name: n(&c.middle_name),
        last_name: n(&c.last_name),
        title_after: n(&c.title_after),
        email: n(&c.email),
        phone: n(&c.phone),
    }
}

/// A contact with every field empty is treated as "no contact" (the row is deleted).
pub(crate) fn contact_is_empty(c: &ContactInfo) -> bool {
    c.title_before.is_none()
        && c.first_name.is_none()
        && c.middle_name.is_none()
        && c.last_name.is_none()
        && c.title_after.is_none()
        && c.email.is_none()
        && c.phone.is_none()
}

/// Approximates `^[^\s@]+@[^\s@]+\.[^\s@]+$` without a regex dependency.
fn is_valid_email(email: &str) -> bool {
    let Some((local, domain)) = email.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.contains('@') || email.chars().any(char::is_whitespace) {
        return false;
    }
    let Some((label, rest)) = domain.split_once('.') else {
        return false;
    };
    !label.is_empty() && !rest.is_empty() && !rest.starts_with('.')
}

/// First invalid field of a NORMALIZED contact as `(field, message)`; `contact.<field>`
/// names are reused as the `field` of per-row 422 `errors` on bulk endpoints (docs/010).
pub(crate) fn validate_contact(c: &ContactInfo) -> Option<(&'static str, &'static str)> {
    fn too_long(v: &Option<String>, max: usize) -> bool {
        v.as_deref().is_some_and(|s| s.chars().count() > max)
    }
    if too_long(&c.title_before, 32) {
        return Some(("contact.title_before", "too long (max 32 chars)"));
    }
    if too_long(&c.first_name, 64) {
        return Some(("contact.first_name", "too long (max 64 chars)"));
    }
    if too_long(&c.middle_name, 64) {
        return Some(("contact.middle_name", "too long (max 64 chars)"));
    }
    if too_long(&c.last_name, 64) {
        return Some(("contact.last_name", "too long (max 64 chars)"));
    }
    if too_long(&c.title_after, 32) {
        return Some(("contact.title_after", "too long (max 32 chars)"));
    }
    if too_long(&c.phone, 32) {
        return Some(("contact.phone", "too long (max 32 chars)"));
    }
    if let Some(email) = &c.email {
        if email.len() > 254 || !is_valid_email(email) {
            return Some(("contact.email", "invalid email"));
        }
    }
    None
}

/// Load the contact row of a user (docs/010): `None` when the user has no contact.
pub(crate) async fn load_contact(
    pool: &PgPool,
    user_id: i32,
) -> Result<Option<ContactInfo>, ApiError> {
    let r = sqlx::query!(
        "select title_before, first_name, middle_name, last_name, title_after, email, phone \
         from pii_contact where user_id = $1",
        user_id
    )
    .fetch_optional(pool)
    .await?;
    Ok(r.map(|r| ContactInfo {
        title_before: r.title_before,
        first_name: r.first_name,
        middle_name: r.middle_name,
        last_name: r.last_name,
        title_after: r.title_after,
        email: r.email,
        phone: r.phone,
    }))
}

/// One item of the `POST /api/users` list body (docs/008-csv-import, extended by
/// docs/010-user-contacts with the optional `contact`): every created user is
/// `type = 'competition_official'` (`admin` is seed-only, manual SQL) in state
/// `pending_activation` with a fresh activation token; pos roles are assigned separately
/// via PUT /api/role-mapping. `deny_unknown_fields`: the old single-create `type`
/// field is rejected (422), not silently ignored.
#[derive(Deserialize, utoipa::ToSchema)]
#[serde(deny_unknown_fields)]
pub struct CreateUserRequest {
    username: String,
    /// Optional contact data, inserted into `pii_contact` in the same transaction.
    #[serde(default)]
    contact: Option<ContactInfo>,
}

/// One created user: the `UserRow` fields plus the fresh activation token.
#[derive(Serialize, utoipa::ToSchema)]
pub struct CreatedUserResponse {
    id: i32,
    username: String,
    state: UserState,
    #[serde(rename = "type")]
    user_type: UserType,
    #[schema(required)]
    created_by: Option<String>,
    roles: Vec<RoleAssignmentResponse>,
    /// Contact data (docs/010), null when the created user has none.
    #[schema(required)]
    contact: Option<ContactInfo>,
    /// Single-use activation token; handed to the user out-of-band (no email yet).
    #[schema(value_type = String, example = "6adc4ee9-1871-42b7-818b-72fe593b0efc")]
    activation_token: Uuid,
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
    #[schema(required)]
    created_by: Option<String>,
    roles: Vec<RoleAssignmentResponse>,
    /// Contact data (pii_contact, docs/010); read-only here — users edit it via /api/me.
    #[schema(required)]
    contact: Option<ContactInfo>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct ActivationTokenResponse {
    /// Single-use activation token; handed to the user out-of-band (no email yet).
    #[schema(value_type = String, example = "6adc4ee9-1871-42b7-818b-72fe593b0efc")]
    activation_token: Uuid,
}

/// Result of the anonymous activation-token check (GET/POST /api/activation/{token}).
#[derive(Serialize, utoipa::ToSchema)]
pub struct ActivationInfo {
    username: String,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct ActivateRequest {
    /// Plaintext password; the API hashes it (argon2) on activation.
    password: String,
}

pub(crate) fn validate_username(username: &str) -> Result<(), ApiError> {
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

pub(crate) fn validate_password(password: &str) -> Result<(), ApiError> {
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
        contact: load_contact(pool, id).await?,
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
    path = "/api/users/{id}",
    params(("id" = i32, Path, description = "User id")),
    responses(
        (status = 200, description = "User profile with contact (docs/010 /account/{id}): administrator or the user themself only", body = UserRow),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator and not this user", body = ErrorBody),
        (status = 404, description = "Unknown or removed user", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
/// Read-only profile for the `/account/{id}` page (docs/010): an administrator may read
/// any user; any other logged-in user only their own row (`auth.id == id`), else 403.
/// `removed` users are hidden (404), same convention as the other `/api/users/{id}/*`.
pub async fn get_user(
    State(state): State<AppState>,
    auth: AppUser,
    Path(id): Path<i32>,
) -> Result<Json<UserRow>, ApiError> {
    if !auth.is_admin() && auth.id != id {
        return Err(ApiError::forbidden(
            "only administrator or the user themself",
        ));
    }
    if user_state(&state.pool, id).await? == UserState::Removed {
        return Err(ApiError::not_found("unknown user"));
    }
    Ok(Json(load_user_row(&state.pool, id).await?))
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
            contact: load_contact(&state.pool, r.id).await?,
        });
    }
    Ok(Json(out))
}

#[utoipa::path(
    post,
    path = "/api/users",
    request_body = Vec<CreateUserRequest>,
    responses(
        (status = 201, description = "ALL users created in state 'pending_activation' (type 'competition_official'), one activation token each; single tx, all-or-nothing (roles via PUT /api/role-mapping)", body = Vec<CreatedUserResponse>),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator", body = ErrorBody),
        (status = 409, description = "A username is already taken (nothing created)", body = ErrorBody),
        (status = 422, description = "Per-row validation errors in `errors` (invalid username, duplicate username within the list, empty list) — nothing created", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn create_users(
    State(state): State<AppState>,
    auth: AppUser,
    ApiJson(payload): ApiJson<Vec<CreateUserRequest>>,
) -> Result<(StatusCode, Json<Vec<CreatedUserResponse>>), ApiError> {
    require_admin(&auth)?;
    if payload.is_empty() {
        return Err(ApiError::validation_failed("empty user list"));
    }
    // pure per-row validation first, collecting ALL errors (no DB involved)
    let mut errors: Vec<RowError> = Vec::new();
    let mut seen: Vec<&str> = Vec::with_capacity(payload.len());
    for (i, item) in payload.iter().enumerate() {
        let row = i + 1;
        if let Err(e) = validate_username(&item.username) {
            errors.push(RowError {
                row,
                field: "username".to_string(),
                message: e.message,
            });
        } else if seen.contains(&item.username.as_str()) {
            errors.push(RowError {
                row,
                field: "username".to_string(),
                message: "duplicate username within the request".to_string(),
            });
        } else {
            seen.push(item.username.as_str());
        }
        // docs/010: optional contact per row, validated on the normalized values
        if let Some(c) = &item.contact {
            let n = normalize_contact(c);
            if let Some((field, msg)) = validate_contact(&n) {
                errors.push(RowError {
                    row,
                    field: field.to_string(),
                    message: msg.to_string(),
                });
            }
        }
    }
    if !errors.is_empty() {
        return Err(ApiError::validation_failed_rows(
            "invalid user rows",
            errors,
        ));
    }
    let names: Vec<String> = payload.iter().map(|p| p.username.clone()).collect();
    let existing = sqlx::query_scalar!(
        "select username from app_user where username = any($1) order by username",
        names.as_slice()
    )
    .fetch_all(&state.pool)
    .await?;
    if !existing.is_empty() {
        return Err(ApiError::conflict(format!(
            "username already taken: {}",
            existing.join(", ")
        )));
    }
    // single transaction: all users + one activation token each, or nothing
    let mut tx = state.pool.begin().await?;
    let mut out = Vec::with_capacity(payload.len());
    for item in &payload {
        let id = sqlx::query_scalar!(
            "insert into app_user (username, state, created_by, type) \
             values ($1, 'pending_activation', $2, 'competition_official') returning id",
            item.username,
            auth.id
        )
        .fetch_one(&mut *tx)
        .await?;
        let token = sqlx::query_scalar!(
            "insert into app_user_activation (user_id, expires_on) \
             values ($1, now() at time zone 'UTC' + interval '30 days') \
             returning activation_token",
            id
        )
        .fetch_one(&mut *tx)
        .await?;
        // docs/010: a non-empty contact gets its pii_contact row in the same tx
        let contact = item
            .contact
            .as_ref()
            .map(normalize_contact)
            .filter(|c| !contact_is_empty(c));
        if let Some(c) = &contact {
            sqlx::query!(
                "insert into pii_contact \
                 (user_id, title_before, first_name, middle_name, last_name, title_after, email, phone) \
                 values ($1, $2, $3, $4, $5, $6, $7, $8)",
                id,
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
        out.push(CreatedUserResponse {
            id,
            username: item.username.clone(),
            state: UserState::PendingActivation,
            user_type: UserType::CompetitionOfficial,
            created_by: Some(auth.username.clone()),
            roles: Vec::new(),
            contact,
            activation_token: token,
        });
    }
    tx.commit().await?;
    Ok((StatusCode::CREATED, Json(out)))
}

/// One author-leader entry of a pos role mapping.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct LeaderEntryRequest {
    user_id: i32,
    categories: Vec<String>,
}

/// One pos entry of the whole-mapping body of `PUT /api/role-mapping`.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct RoleMappingEntryRequest {
    pos_code: String,
    /// User id of the pos chairman, or null for none. Marked required in the schema:
    /// the client contract always sends the key (null = none), even though serde
    /// would accept a missing key.
    #[schema(required)]
    chairman: Option<i32>,
    leaders: Vec<LeaderEntryRequest>,
}

/// Body of `PUT /api/role-mapping`: the COMPLETE desired mapping of ALL poses
/// (RFC 9110 PUT replace semantics on the collection — poses not listed are emptied).
/// Applied in a single transaction.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct RoleMappingRequest {
    poses: Vec<RoleMappingEntryRequest>,
}

/// Lightweight user reference (id + username) inside role-mapping responses.
#[derive(Serialize, utoipa::ToSchema)]
pub struct UserRef {
    id: i32,
    username: String,
}

/// One author-leader entry of a pos role-mapping response.
#[derive(Serialize, utoipa::ToSchema)]
pub struct LeaderEntryResponse {
    user_id: i32,
    username: String,
    categories: Vec<String>,
}

/// One pos entry of the role-mapping response.
#[derive(Serialize, utoipa::ToSchema)]
pub struct RoleMappingEntryResponse {
    pos_code: String,
    #[schema(required)]
    chairman: Option<UserRef>,
    leaders: Vec<LeaderEntryResponse>,
}

/// Complete role mapping of all poses (PUT /api/role-mapping response).
#[derive(Serialize, utoipa::ToSchema)]
pub struct RoleMappingResponse {
    poses: Vec<RoleMappingEntryResponse>,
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

/// Payload-level guard for the whole-mapping PUT: a user may hold pos-scoped roles in at
/// most ONE pos across the submitted mapping. No DB-level check is needed: the PUT
/// replaces ALL pos-scoped rows atomically, so pre-existing rows in other poses are
/// deleted by the same transaction (moving a user to another pos within one PUT works).
fn claim_pos<'a>(
    map: &mut HashMap<i32, &'a str>,
    user_id: i32,
    pos: &'a str,
) -> Result<(), ApiError> {
    match map.get(&user_id) {
        Some(&prev) if prev != pos => Err(ApiError::conflict(format!(
            "user id {user_id} already assigned in pos '{prev}'"
        ))),
        _ => {
            map.insert(user_id, pos);
            Ok(())
        }
    }
}

#[utoipa::path(
    put,
    path = "/api/role-mapping",
    request_body = RoleMappingRequest,
    responses(
        (status = 200, description = "Whole pos role mapping replaced atomically (single tx); poses not listed in the body are emptied; one chairman per pos (DB unique index)", body = RoleMappingResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator, or an admin-type user referenced (only competition_official users hold pos roles)", body = ErrorBody),
        (status = 404, description = "Unknown pos_code, or unknown/removed user id", body = ErrorBody),
        (status = 409, description = "Category overlap within a pos, or a user assigned in two different poses within the payload (pre-existing rows are replaced by the same tx, so moves between poses in one PUT are allowed)", body = ErrorBody),
        (status = 422, description = "Duplicate pos_code, duplicate leader user_id, or unknown category_code for a pos", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn update_role_mapping(
    State(state): State<AppState>,
    auth: AppUser,
    ApiJson(payload): ApiJson<RoleMappingRequest>,
) -> Result<Json<RoleMappingResponse>, ApiError> {
    require_admin(&auth)?;
    let mut seen_pos: Vec<&str> = Vec::with_capacity(payload.poses.len());
    for e in &payload.poses {
        if seen_pos.contains(&e.pos_code.as_str()) {
            return Err(ApiError::validation_failed(format!(
                "duplicate pos_code '{}' in request",
                e.pos_code
            )));
        }
        seen_pos.push(&e.pos_code);
    }
    let pos_codes: Vec<String> = payload.poses.iter().map(|e| e.pos_code.clone()).collect();
    let known_pos = sqlx::query_scalar!(
        "select code from pos where code = any($1)",
        pos_codes.as_slice()
    )
    .fetch_all(&state.pool)
    .await?;
    if known_pos.len() != pos_codes.len() {
        let missing: Vec<String> = pos_codes
            .iter()
            .filter(|p| !known_pos.contains(p))
            .cloned()
            .collect();
        return Err(ApiError::not_found(format!(
            "unknown pos: {}",
            missing.join(", ")
        )));
    }
    let cat_rows = sqlx::query!("select pos_code, category_code from pos_category")
        .fetch_all(&state.pool)
        .await?;
    let mut cats_by_pos: HashMap<String, Vec<String>> = HashMap::new();
    for r in cat_rows {
        cats_by_pos
            .entry(r.pos_code)
            .or_default()
            .push(r.category_code);
    }
    // validate everything before any write
    let mut user_pos: HashMap<i32, &str> = HashMap::new();
    for e in &payload.poses {
        if let Some(cid) = e.chairman {
            ensure_assignable(&state.pool, cid).await?;
            claim_pos(&mut user_pos, cid, &e.pos_code)?;
        }
        let known_cats = cats_by_pos.get(&e.pos_code).cloned().unwrap_or_default();
        let mut seen_leaders: Vec<i32> = Vec::new();
        let mut seen_cats: Vec<&str> = Vec::new();
        for l in &e.leaders {
            ensure_assignable(&state.pool, l.user_id).await?;
            claim_pos(&mut user_pos, l.user_id, &e.pos_code)?;
            if seen_leaders.contains(&l.user_id) {
                return Err(ApiError::validation_failed(format!(
                    "duplicate leader user_id {} in pos '{}'",
                    l.user_id, e.pos_code
                )));
            }
            seen_leaders.push(l.user_id);
            for c in &l.categories {
                if !known_cats.contains(c) {
                    return Err(ApiError::validation_failed(format!(
                        "unknown category_code '{c}' for pos '{}'",
                        e.pos_code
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
    }
    // replace the WHOLE mapping in one transaction (poses not listed are emptied)
    let mut tx = state.pool.begin().await?;
    sqlx::query!("delete from app_user_role where role_code in ('chairman', 'author_leader')")
        .execute(&mut *tx)
        .await?;
    for e in &payload.poses {
        if let Some(cid) = e.chairman {
            sqlx::query!(
                "insert into app_user_role (user_id, role_code, pos_code) values ($1, 'chairman', $2)",
                cid,
                e.pos_code
            )
            .execute(&mut *tx)
            .await?;
        }
        for l in &e.leaders {
            sqlx::query!(
                "insert into app_user_role (user_id, role_code, pos_code) values ($1, 'author_leader', $2)",
                l.user_id,
                e.pos_code
            )
            .execute(&mut *tx)
            .await?;
            for c in &l.categories {
                sqlx::query!(
                    "insert into app_user_role_category (user_id, role_code, pos_code, category_code) values ($1, 'author_leader', $2, $3)",
                    l.user_id,
                    e.pos_code,
                    c
                )
                .execute(&mut *tx)
                .await?;
            }
        }
    }
    tx.commit().await?;
    // response: resolve usernames
    let mut ids: Vec<i32> = Vec::new();
    for e in &payload.poses {
        if let Some(cid) = e.chairman {
            ids.push(cid);
        }
        ids.extend(e.leaders.iter().map(|l| l.user_id));
    }
    let names = if ids.is_empty() {
        Vec::new()
    } else {
        sqlx::query!(
            "select id, username from app_user where id = any($1)",
            ids.as_slice()
        )
        .fetch_all(&state.pool)
        .await?
    };
    let name_of = |id: i32| {
        names
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.username.clone())
    };
    let poses = payload
        .poses
        .iter()
        .map(|e| RoleMappingEntryResponse {
            pos_code: e.pos_code.clone(),
            chairman: e
                .chairman
                .and_then(|cid| name_of(cid).map(|username| UserRef { id: cid, username })),
            leaders: e
                .leaders
                .iter()
                .map(|l| LeaderEntryResponse {
                    user_id: l.user_id,
                    username: name_of(l.user_id).unwrap_or_default(),
                    categories: l.categories.clone(),
                })
                .collect(),
        })
        .collect();
    Ok(Json(RoleMappingResponse { poses }))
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
    /// docs/010: also delete the pii_contact row (PII must not linger on a removed user).
    delete_contact: bool,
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
    if spec.delete_contact {
        sqlx::query!("delete from pii_contact where user_id = $1", id)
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
            delete_contact: false,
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
            delete_contact: false,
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
            delete_contact: false,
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
            delete_contact: true,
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
