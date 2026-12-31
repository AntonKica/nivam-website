use axum::{
    extract::{Path, State},
    response::Json,
};
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};

use crate::app::AppState;
use crate::auth::AppUser;
use crate::error::{ApiError, ApiJson, ErrorBody};
use crate::terminovnik::Submission;
use crate::util::{fmt_date, fmt_ts};

/// POST body of the round-info update: dates are ISO `YYYY-MM-DD` (parsed as
/// `NaiveDate`); `distributed_on` null clears the field.
#[derive(Deserialize, utoipa::ToSchema)]
pub struct RoundInfoUpdate {
    #[schema(example = "2027-01-15")]
    received_on: NaiveDate,
    /// Marked required in the schema: the client contract always sends the key
    /// (null clears the field), even though serde would accept a missing key.
    #[schema(required, example = "2027-02-01")]
    distributed_on: Option<NaiveDate>,
}

/// One submission-info row; `received_on`/`distributed_on` are `D.M.YYYY` strings
/// (`util::fmt_date`), `updated_on` a formatted timestamp (`util::fmt_ts`).
#[derive(Serialize, utoipa::ToSchema)]
pub struct RoundInfoResponse {
    pos_code: String,
    round_code: String,
    category_code: String,
    received_on: String,
    #[schema(required)]
    distributed_on: Option<String>,
    updated_on: String,
}

/// Round-info list row; date fields are `D.M.YYYY` (`fmt_date`) except `updated_on`
/// (`fmt_ts`); submission fields are null when no submission-info row exists.
#[derive(Serialize, utoipa::ToSchema)]
pub struct RoundInfoRow {
    round_code: String,
    category_code: String,
    starts_on: String,
    #[schema(required)]
    ends_on: Option<String>,
    #[schema(required)]
    received_on: Option<String>,
    #[schema(required)]
    distributed_on: Option<String>,
    #[schema(required)]
    updated_on: Option<String>,
}

#[utoipa::path(
    get,
    path = "/api/round-info/{pos_category}/{round_code}/{category_code}",
    params(
        ("pos_category" = String, Path, description = "POS code, e.g. mo"),
        ("round_code" = String, Path, description = "Round code, e.g. dk"),
        ("category_code" = String, Path, description = "Category code, e.g. A")
    ),
    responses(
        (status = 200, description = "Submission info row", body = RoundInfoResponse),
        (status = 404, description = "No row", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn round_info_get(
    State(state): State<AppState>,
    Path((pos_category, round_code, category_code)): Path<(String, String, String)>,
) -> Result<Json<RoundInfoResponse>, ApiError> {
    let row = sqlx::query_as!(
        Submission,
        "select received_on, distributed_on, updated_on from round_category_submission_info \
         where pos_code = $1 and round_code = $2 and category_code = $3",
        &pos_category,
        &round_code,
        &category_code
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("no round info row"))?;
    Ok(Json(RoundInfoResponse {
        pos_code: pos_category,
        round_code,
        category_code,
        received_on: fmt_date(&row.received_on),
        distributed_on: row.distributed_on.as_ref().map(fmt_date),
        updated_on: fmt_ts(&row.updated_on),
    }))
}

#[utoipa::path(
    post,
    path = "/api/round-info/{pos_category}/{round_code}/{category_code}",
    params(
        ("pos_category" = String, Path, description = "POS code, e.g. mo"),
        ("round_code" = String, Path, description = "Round code, e.g. dk"),
        ("category_code" = String, Path, description = "Category code, e.g. A")
    ),
    request_body = RoundInfoUpdate,
    responses(
        (status = 200, description = "Created/updated row", body = RoundInfoResponse),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Not an administrator", body = ErrorBody),
        (status = 404, description = "No pos_round_category entry", body = ErrorBody),
        (status = 422, description = "Invalid payload", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn round_info_update(
    State(state): State<AppState>,
    auth: AppUser,
    Path((pos_category, round_code, category_code)): Path<(String, String, String)>,
    ApiJson(payload): ApiJson<RoundInfoUpdate>,
) -> Result<Json<RoundInfoResponse>, ApiError> {
    // received_on is set automatically on document submit; overriding round-info
    // (incl. distributed_on) is admin-only (ADR-004)
    if !auth.is_admin() {
        return Err(ApiError::forbidden(
            "only administrator may update round info",
        ));
    }
    let row = sqlx::query_as!(
        Submission,
        "insert into round_category_submission_info \
         (pos_code, round_code, category_code, received_on, distributed_on, updated_on) \
         values ($1, $2, $3, $4, $5, now() at time zone 'UTC') \
         on conflict (pos_code, round_code, category_code) do update \
         set received_on = excluded.received_on, distributed_on = excluded.distributed_on, updated_on = now() at time zone 'UTC' \
         returning received_on, distributed_on, updated_on",
        &pos_category,
        &round_code,
        &category_code,
        payload.received_on,
        payload.distributed_on
    )
    .fetch_one(&state.pool)
    .await
    .map_err(|e| {
        if e.as_database_error()
            .map(|d| d.is_foreign_key_violation())
            .unwrap_or(false)
        {
            ApiError::not_found("no pos_round_category entry")
        } else {
            ApiError::from(e)
        }
    })?;
    Ok(Json(RoundInfoResponse {
        pos_code: pos_category,
        round_code,
        category_code,
        received_on: fmt_date(&row.received_on),
        distributed_on: row.distributed_on.as_ref().map(fmt_date),
        updated_on: fmt_ts(&row.updated_on),
    }))
}

#[utoipa::path(
    get,
    path = "/api/round-info/{pos_category}",
    responses(
        (status = 200, description = "Round info for all rounds and categories of the pos", body = Vec<RoundInfoRow>),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn round_info_list(
    State(state): State<AppState>,
    Path(pos_category): Path<String>,
) -> Result<Json<Vec<RoundInfoRow>>, ApiError> {
    let rows = sqlx::query!(
        "select r.round_code, r.category_code, r.starts_on, r.ends_on, \
                s.received_on as \"received_on?\", s.distributed_on as \"distributed_on?\", s.updated_on as \"updated_on?\" \
         from pos_round_category r \
         left join round_category_submission_info s \
           on s.pos_code = r.pos_code and s.round_code = r.round_code and s.category_code = r.category_code \
         where r.pos_code = $1 \
         order by r.round_code, r.category_code",
        &pos_category
    )
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(
        rows.into_iter()
            .map(|r| RoundInfoRow {
                round_code: r.round_code,
                category_code: r.category_code,
                starts_on: fmt_date(&r.starts_on),
                ends_on: r.ends_on.map(|d| fmt_date(&d)),
                received_on: r.received_on.map(|d| fmt_date(&d)),
                distributed_on: r.distributed_on.map(|d| fmt_date(&d)),
                updated_on: r.updated_on.map(|t| fmt_ts(&t)),
            })
            .collect(),
    ))
}
