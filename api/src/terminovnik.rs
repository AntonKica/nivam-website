use axum::{extract::State, response::Json};
use chrono::NaiveDate;
use serde::Serialize;
use std::collections::HashMap;

use crate::app::AppState;
use crate::error::{ApiError, ErrorBody};
use crate::util::{capitalize, fmt_date};

#[derive(sqlx::FromRow)]
pub struct Pos {
    #[allow(dead_code)]
    pub code: String,
    pub name: String,
    pub volume: i16,
}

#[derive(Serialize)]
pub struct RoundHead {
    pub code: String,
    pub label: String,
}

#[derive(sqlx::FromRow)]
pub struct Prc {
    pub pos_code: String,
    pub round_code: String,
    pub category_code: String,
    pub starts_on: NaiveDate,
    pub ends_on: Option<NaiveDate>,
    pub is_do: bool,
}

#[derive(sqlx::FromRow)]
pub struct Submission {
    pub received_on: NaiveDate,
    pub distributed_on: Option<NaiveDate>,
    pub updated_on: chrono::NaiveDateTime,
}

/// One round cell of the calendar grid; `received_on`/`distributed_on` are `D.M.YYYY`
/// (`fmt_date`) or null.
#[derive(Serialize, utoipa::ToSchema)]
pub struct Cell {
    round_code: String,
    text: String,
    href: String,
    #[schema(required)]
    received_on: Option<String>,
    #[schema(required)]
    distributed_on: Option<String>,
}

/// One category row of the grid: its cells per round.
#[derive(Serialize, utoipa::ToSchema)]
pub struct CategoryRow {
    category_code: String,
    cells: Vec<Cell>,
}

/// One pos group of the grid: its category rows.
#[derive(Serialize, utoipa::ToSchema)]
pub struct PosGroup {
    pos_code: String,
    categories: Vec<CategoryRow>,
}

/// Calendar grid with unresolved enum codes (GET /api/terminovnik).
#[derive(Serialize, utoipa::ToSchema)]
pub struct TerminovnikResponse {
    groups: Vec<PosGroup>,
}

fn cell_text(p: &Prc) -> String {
    let start = fmt_date(&p.starts_on);
    let end = p.ends_on.as_ref().map(fmt_date).unwrap_or_default();
    if p.is_do {
        if end.is_empty() {
            format!("do {start}")
        } else {
            format!("do {start}/{end}")
        }
    } else if !end.is_empty() {
        format!("{start}–{end}")
    } else {
        start
    }
}

#[utoipa::path(
    get,
    path = "/api/terminovnik",
    responses(
        (status = 200, description = "Calendar grid with unresolved enum codes", body = TerminovnikResponse),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn terminovnik(
    State(state): State<AppState>,
) -> Result<Json<TerminovnikResponse>, ApiError> {
    let pool = &state.pool;

    let pos_codes: Vec<String> = sqlx::query!("select code from pos order by volume desc")
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| r.code)
        .collect();

    let round_heads: Vec<RoundHead> = sqlx::query!(
        "select code, name from round \
         order by case code when 'dk' then 0 when 'sk' then 1 when 'ok' then 2 \
                          when 'kk' then 3 when 'ck' then 4 else 5 end"
    )
    .fetch_all(pool)
    .await?
    .into_iter()
    .map(|r| RoundHead {
        label: capitalize(&r.name),
        code: r.code,
    })
    .collect();

    let prcs = sqlx::query_as!(
        Prc,
        "select pos_code, round_code, category_code, starts_on, ends_on, is_do \
         from pos_round_category"
    )
    .fetch_all(pool)
    .await?;

    let submissions: HashMap<(String, String, String), (NaiveDate, Option<NaiveDate>)> =
        sqlx::query!(
            "select pos_code, round_code, category_code, received_on, distributed_on \
             from round_category_submission_info"
        )
        .fetch_all(pool)
        .await?
        .into_iter()
        .map(|r| {
            (
                (r.pos_code, r.round_code, r.category_code),
                (r.received_on, r.distributed_on),
            )
        })
        .collect();

    let mut groups = Vec::new();
    for pos_code in pos_codes {
        let mut cats: Vec<&Prc> = prcs.iter().filter(|p| p.pos_code == pos_code).collect();
        cats.sort_by(|a, b| a.category_code.cmp(&b.category_code));
        let mut categories = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for p in cats {
            if !seen.insert(p.category_code.clone()) {
                continue;
            }
            let cells = round_heads
                .iter()
                .map(|r| {
                    match prcs.iter().find(|x| {
                        x.pos_code == pos_code
                            && x.round_code == r.code
                            && x.category_code == p.category_code
                    }) {
                        Some(x) => {
                            let sub = submissions.get(&(
                                pos_code.clone(),
                                r.code.clone(),
                                p.category_code.clone(),
                            ));
                            Cell {
                                round_code: r.code.clone(),
                                text: cell_text(x),
                                href: format!(
                                    "/podklady/{}/{}/{}",
                                    pos_code, r.code, p.category_code
                                ),
                                received_on: sub.map(|(recv, _)| fmt_date(recv)),
                                distributed_on: sub
                                    .and_then(|(_, dist)| dist.as_ref().map(fmt_date)),
                            }
                        }
                        None => Cell {
                            round_code: r.code.clone(),
                            text: String::new(),
                            href: String::new(),
                            received_on: None,
                            distributed_on: None,
                        },
                    }
                })
                .collect();
            categories.push(CategoryRow {
                category_code: p.category_code.clone(),
                cells,
            });
        }
        groups.push(PosGroup {
            pos_code,
            categories,
        });
    }

    Ok(Json(TerminovnikResponse { groups }))
}
