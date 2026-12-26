use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
};
use chrono::{NaiveDate, NaiveDateTime};
use serde::{Deserialize, Serialize};

use crate::app::AppState;
use crate::auth::AuthUser;
use crate::terminovnik::Submission;
use crate::util::{fmt_date, fmt_ts};

#[derive(Deserialize, utoipa::ToSchema)]
pub struct RoundInfoUpdate {
    #[schema(value_type = String, example = "2027-01-15")]
    received_on: NaiveDate,
    #[schema(value_type = String, example = "2027-02-01")]
    distributed_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RoundInfoResponse {
    pos_code: String,
    round_code: String,
    category_code: String,
    received_on: String,
    distributed_on: Option<String>,
    updated_on: String,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct RoundInfoRow {
    round_code: String,
    category_code: String,
    starts_on: String,
    ends_on: Option<String>,
    received_on: Option<String>,
    distributed_on: Option<String>,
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
        (status = 404, description = "No row")
    )
)]
pub async fn round_info_get(
    State(state): State<AppState>,
    Path((pos_category, round_code, category_code)): Path<(String, String, String)>,
) -> Result<Json<RoundInfoResponse>, StatusCode> {
    let row = sqlx::query_as::<_, Submission>(
        "select received_on, distributed_on, updated_on from round_category_submission_info \
         where pos_code = $1 and round_code = $2 and category_code = $3",
    )
    .bind(&pos_category)
    .bind(&round_code)
    .bind(&category_code)
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?;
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
    responses(
        (status = 200, description = "Created/updated row", body = RoundInfoResponse),
        (status = 404, description = "No pos_round_category entry"),
        (status = 422, description = "Invalid payload")
    )
)]
pub async fn round_info_update(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path((pos_category, round_code, category_code)): Path<(String, String, String)>,
    Json(payload): Json<RoundInfoUpdate>,
) -> Result<Json<RoundInfoResponse>, StatusCode> {
    let row = sqlx::query_as::<_, Submission>(
        "insert into round_category_submission_info \
         (pos_code, round_code, category_code, received_on, distributed_on, updated_on) \
         values ($1, $2, $3, $4, $5, now() at time zone 'UTC') \
         on conflict (pos_code, round_code, category_code) do update \
         set received_on = excluded.received_on, distributed_on = excluded.distributed_on, updated_on = now() at time zone 'UTC' \
         returning received_on, distributed_on, updated_on",
    )
    .bind(&pos_category)
    .bind(&round_code)
    .bind(&category_code)
    .bind(payload.received_on)
    .bind(payload.distributed_on)
    .fetch_one(&state.pool)
    .await
    .map_err(|e| {
        if e.as_database_error().map(|d| d.is_foreign_key_violation()).unwrap_or(false) {
            StatusCode::NOT_FOUND
        } else {
            StatusCode::INTERNAL_SERVER_ERROR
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
    responses((status = 200, description = "Round info for all rounds and categories of the pos", body = Vec<RoundInfoRow>))
)]
pub async fn round_info_list(
    State(state): State<AppState>,
    Path(pos_category): Path<String>,
) -> Result<Json<Vec<RoundInfoRow>>, StatusCode> {
    let rows = sqlx::query_as::<_, (String, String, NaiveDate, Option<NaiveDate>, Option<NaiveDate>, Option<NaiveDate>, Option<NaiveDateTime>)>(
        "select r.round_code, r.category_code, r.starts_on, r.ends_on, \
                s.received_on, s.distributed_on, s.updated_on \
         from pos_round_category r \
         left join round_category_submission_info s \
           on s.pos_code = r.pos_code and s.round_code = r.round_code and s.category_code = r.category_code \
         where r.pos_code = $1 \
         order by r.round_code, r.category_code",
    )
    .bind(&pos_category)
    .fetch_all(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(
        rows.into_iter()
            .map(
                |(
                    round_code,
                    category_code,
                    starts_on,
                    ends_on,
                    received_on,
                    distributed_on,
                    updated_on,
                )| RoundInfoRow {
                    round_code,
                    category_code,
                    starts_on: fmt_date(&starts_on),
                    ends_on: ends_on.map(|d| fmt_date(&d)),
                    received_on: received_on.map(|d| fmt_date(&d)),
                    distributed_on: distributed_on.map(|d| fmt_date(&d)),
                    updated_on: updated_on.map(|t| fmt_ts(&t)),
                },
            )
            .collect(),
    ))
}
