use axum::{extract::State, response::Json};
use chrono::NaiveDate;
use serde::Serialize;

use crate::app::AppState;
use crate::error::{ApiError, ErrorBody};
use crate::util::capitalize;

/// One pos_round_category row with ISO `YYYY-MM-DD` dates; bucketing is done client-side.
#[derive(Serialize, utoipa::ToSchema)]
pub struct TimelineEntry {
    pos_code: String,
    human_code: String,
    round_code: String,
    round_label: String,
    category_code: String,
    starts_on: String,
    #[schema(required)]
    ends_on: Option<String>,
    is_do: bool,
    #[schema(required)]
    received_on: Option<String>,
    #[schema(required)]
    distributed_on: Option<String>,
}

#[derive(sqlx::FromRow)]
struct TimelineRow {
    pos_code: String,
    human_code: String,
    round_code: String,
    round_label: String,
    category_code: String,
    starts_on: NaiveDate,
    ends_on: Option<NaiveDate>,
    is_do: bool,
    received_on: Option<NaiveDate>,
    distributed_on: Option<NaiveDate>,
}

#[utoipa::path(
    get,
    path = "/api/timeline",
    responses(
        (status = 200, description = "All pos_round_category rows with ISO dates; bucketing is done client-side", body = Vec<TimelineEntry>),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn timeline(State(state): State<AppState>) -> Result<Json<Vec<TimelineEntry>>, ApiError> {
    let rows = sqlx::query_as!(
        TimelineRow,
        "select p.code as pos_code, p.human_code, r.code as round_code, r.name as round_label, \
               prc.category_code, prc.starts_on, prc.ends_on, prc.is_do, \
               s.received_on as \"received_on?\", s.distributed_on as \"distributed_on?\" \
         from pos_round_category prc \
         join pos p on p.code = prc.pos_code \
         join round r on r.code = prc.round_code \
         left join round_category_submission_info s \
           on s.pos_code = prc.pos_code and s.round_code = prc.round_code and s.category_code = prc.category_code \
         order by prc.starts_on, p.volume desc, \
           case r.code when 'dk' then 0 when 'sk' then 1 when 'ok' then 2 when 'kk' then 3 when 'ck' then 4 else 5 end, \
           prc.category_code"
    )
    .fetch_all(&state.pool)
    .await?;
    let iso = |d: &NaiveDate| d.format("%Y-%m-%d").to_string();
    Ok(Json(
        rows.into_iter()
            .map(|r| TimelineEntry {
                pos_code: r.pos_code,
                human_code: r.human_code,
                round_code: r.round_code,
                round_label: capitalize(&r.round_label),
                category_code: r.category_code,
                starts_on: iso(&r.starts_on),
                ends_on: r.ends_on.as_ref().map(iso),
                is_do: r.is_do,
                received_on: r.received_on.as_ref().map(iso),
                distributed_on: r.distributed_on.as_ref().map(iso),
            })
            .collect(),
    ))
}
