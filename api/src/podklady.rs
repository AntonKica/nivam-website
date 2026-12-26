use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
};
use serde::Serialize;

use crate::app::AppState;
use crate::terminovnik::{Pos, Prc};
use crate::util::{capitalize, fmt_date};

#[derive(Serialize, utoipa::ToSchema)]
pub struct PodkladyResponse {
    title: String,
    round_label: String,
    category_code: String,
    termin: String,
}

#[utoipa::path(
    get,
    path = "/api/podklady/{pos_code}/{pos_round}/{pos_category}",
    params(
        ("pos_code" = String, Path, description = "POS code, e.g. mo"),
        ("pos_round" = String, Path, description = "Round code, e.g. dk"),
        ("pos_category" = String, Path, description = "Category code, e.g. A")
    ),
    responses(
        (status = 200, description = "Submission status", body = PodkladyResponse),
        (status = 404, description = "Unknown pos/round/category"),
        (status = 500, description = "Database error")
    )
)]
pub async fn podklady(
    State(state): State<AppState>,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
) -> Result<Json<PodkladyResponse>, StatusCode> {
    let pos = sqlx::query_as!(
        Pos,
        "select code, name, volume from pos where code = $1",
        &pos_code
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::NOT_FOUND)?;
    let round = sqlx::query!("select code, name from round where code = $1", &pos_round)
        .fetch_optional(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::NOT_FOUND)?;
    let prc = sqlx::query_as!(
        Prc,
        "select pos_code, round_code, category_code, starts_on, ends_on, is_do \
         from pos_round_category \
         where pos_code = $1 and round_code = $2 and category_code = $3",
        &pos_code,
        &pos_round,
        &pos_category
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let termin = match &prc {
        Some(p) => match &p.ends_on {
            Some(e) => format!("{} - {}", fmt_date(&p.starts_on), fmt_date(e)),
            None => fmt_date(&p.starts_on),
        },
        None => String::new(),
    };

    let title = format!("{} – {}. ročník", pos.name, pos.volume);
    Ok(Json(PodkladyResponse {
        title,
        round_label: capitalize(&round.name),
        category_code: pos_category,
        termin,
    }))
}
