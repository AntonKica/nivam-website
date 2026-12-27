use axum::{
    extract::{Path, State},
    response::Json,
};
use sqlx::{Column, Row};

use crate::app::AppState;
use crate::error::{ApiError, ErrorBody};
use crate::util::col_to_json;

/// Whitelisted dynamic table names (ADR-001): table names cannot be bind parameters.
pub async fn code_exists<'c, E>(ex: E, table: &str, code: &str) -> Result<bool, sqlx::Error>
where
    E: sqlx::Executor<'c, Database = sqlx::Postgres>,
{
    let table = match table {
        "competition_document_part" | "competition_document_type" => table,
        _ => return Ok(false),
    };
    let n = sqlx::query_scalar::<_, i64>(&format!("select count(*) from {table} where code = $1"))
        .bind(code)
        .fetch_one(ex)
        .await?;
    Ok(n > 0)
}

#[utoipa::path(
    get,
    path = "/api/enum/{schema}",
    params(
        ("schema" = String, Path, description = "competition-document-part | competition-document-type | pos | pos-category | round")
    ),
    responses(
        (status = 200, description = "Enum rows", body = Vec<serde_json::Value>),
        (status = 404, description = "Unknown schema", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn enum_lookup(
    State(state): State<AppState>,
    Path(schema): Path<String>,
) -> Result<Json<Vec<serde_json::Value>>, ApiError> {
    // Table names cannot be bind parameters; whitelist dash-form names only.
    let (table, order) = match schema.as_str() {
        "competition-document-part" => ("competition_document_part", "code"),
        "competition-document-type" => ("competition_document_type", "code"),
        "pos" => ("pos", "code"),
        "round" => ("round", "code"),
        "pos-category" => ("pos_category", "pos_code, category_code"),
        _ => return Err(ApiError::not_found("unknown enum schema")),
    };
    let sql = format!("select * from {table} order by {order}");
    let rows = sqlx::query(&sql).fetch_all(&state.pool).await?;
    let out: Vec<serde_json::Value> = rows
        .iter()
        .map(|row| {
            row.columns()
                .iter()
                .enumerate()
                .map(|(i, col)| (col.name().to_string(), col_to_json(row, i, col)))
                .collect::<serde_json::Map<String, serde_json::Value>>()
                .into()
        })
        .collect();
    Ok(Json(out))
}
