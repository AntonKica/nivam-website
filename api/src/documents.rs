use axum::{
    body::Bytes,
    extract::{Multipart, Path, State},
    http::StatusCode,
    response::Json,
};
use chrono::{NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::postgres::PgPool;

use crate::app::AppState;
use crate::auth::AuthUser;
use crate::enums::code_exists;
use crate::util::{document_name, fmt_ts, school_year_yy, valid_ext};

pub async fn prc_exists(
    pool: &PgPool,
    pos: &str,
    round: &str,
    cat: &str,
) -> Result<bool, sqlx::Error> {
    let n = sqlx::query_scalar!(
        "select count(*) from pos_round_category where pos_code = $1 and round_code = $2 and category_code = $3",
        pos,
        round,
        cat
    )
    .fetch_one(pool)
    .await?;
    Ok(n.unwrap_or(0) > 0)
}

#[derive(Deserialize)]
struct SubmitMeta {
    file_index: usize,
    document_part: Option<String>,
    document_type: String,
    document_ext: String,
    is_hungarian: bool,
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct DocumentRow {
    pos_code: String,
    round_code: String,
    category_code: String,
    document_part: String,
    document_type: String,
    document_ext: String,
    is_hungarian: bool,
    original_name: String,
    updated_on: String,
}

#[derive(sqlx::FromRow)]
struct DocumentRowDb {
    pos_code: String,
    round_code: String,
    category_code: String,
    document_part: String,
    document_type: String,
    document_ext: String,
    is_hungarian: bool,
    original_name: String,
    updated_on: NaiveDateTime,
}

impl From<DocumentRowDb> for DocumentRow {
    fn from(r: DocumentRowDb) -> Self {
        DocumentRow {
            pos_code: r.pos_code,
            round_code: r.round_code,
            category_code: r.category_code,
            document_part: r.document_part,
            document_type: r.document_type,
            document_ext: r.document_ext,
            is_hungarian: r.is_hungarian,
            original_name: r.original_name,
            updated_on: fmt_ts(&r.updated_on),
        }
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct SubmitResponse {
    saved: Vec<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
pub struct DocumentDelete {
    document_part: String,
    document_type: String,
    document_ext: String,
    is_hungarian: bool,
}

#[utoipa::path(
    get,
    path = "/api/document/{pos_code}/{pos_round}/{pos_category}/",
    params(
        ("pos_code" = String, Path, description = "POS code, e.g. mo"),
        ("pos_round" = String, Path, description = "Round code, e.g. dk"),
        ("pos_category" = String, Path, description = "Category code, e.g. A")
    ),
    responses(
        (status = 200, description = "Submitted documents", body = Vec<DocumentRow>),
        (status = 404, description = "No pos_round_category entry")
    )
)]
pub async fn document_list(
    State(state): State<AppState>,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
) -> Result<Json<Vec<DocumentRow>>, StatusCode> {
    if !prc_exists(&state.pool, &pos_code, &pos_round, &pos_category)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    {
        return Err(StatusCode::NOT_FOUND);
    }
    let rows = sqlx::query_as!(
        DocumentRowDb,
        "select pos_code, round_code, category_code, document_part, document_type, \
               document_ext, is_hungarian, original_name, updated_on \
         from round_document_submission \
         where pos_code = $1 and round_code = $2 and category_code = $3 \
         order by document_part, document_type, is_hungarian, document_ext",
        &pos_code,
        &pos_round,
        &pos_category
    )
    .fetch_all(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(
        rows.into_iter().map(DocumentRow::from).collect::<Vec<_>>(),
    ))
}

#[utoipa::path(
    post,
    path = "/api/document/{pos_code}/{pos_round}/{pos_category}/submit/",
    params(
        ("pos_code" = String, Path, description = "POS code, e.g. mo"),
        ("pos_round" = String, Path, description = "Round code, e.g. dk"),
        ("pos_category" = String, Path, description = "Category code, e.g. A")
    ),
    responses(
        (status = 200, description = "Saved document names", body = SubmitResponse),
        (status = 404, description = "No pos_round_category entry"),
        (status = 409, description = "Duplicate document (unique constraint)"),
        (status = 422, description = "Invalid metadata"),
        (status = 500, description = "Filesystem error")
    )
)]
pub async fn document_submit(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
    mut mp: Multipart,
) -> Result<Json<SubmitResponse>, (StatusCode, String)> {
    let err = |s: StatusCode, m: String| (s, m);
    let db_err = |e: sqlx::Error| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string());

    if !prc_exists(&state.pool, &pos_code, &pos_round, &pos_category)
        .await
        .map_err(db_err)?
    {
        return Err(err(
            StatusCode::NOT_FOUND,
            "no pos_round_category entry".into(),
        ));
    }
    let pos_row = sqlx::query!("select abbrev, volume from pos where code = $1", &pos_code)
        .fetch_optional(&state.pool)
        .await
        .map_err(db_err)?
        .ok_or_else(|| err(StatusCode::NOT_FOUND, "unknown pos".into()))?;
    let abbrev = pos_row
        .abbrev
        .ok_or_else(|| err(StatusCode::INTERNAL_SERVER_ERROR, "null abbrev".into()))?;
    let volume = pos_row.volume;
    // Filename-safe category code (may be '' e.g. for ijso/ZaSŠ).
    let category_doc = sqlx::query_scalar!(
        "select category_code_document from pos_category where pos_code = $1 and category_code = $2",
        &pos_code,
        &pos_category
    )
    .fetch_optional(&state.pool)
    .await
    .map_err(db_err)?
    .ok_or_else(|| err(StatusCode::NOT_FOUND, "no pos_category entry".into()))?;

    let mut files: Vec<(String, Bytes)> = Vec::new();
    let mut metadata: Vec<SubmitMeta> = Vec::new();
    while let Some(field) = mp
        .next_field()
        .await
        .map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?
    {
        match field.name().unwrap_or("") {
            "files" => {
                let fname = field.file_name().unwrap_or("file").to_string();
                let data = field
                    .bytes()
                    .await
                    .map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?;
                files.push((fname, data));
            }
            "metadata" => {
                let text = field
                    .text()
                    .await
                    .map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?;
                metadata = serde_json::from_str(&text)
                    .map_err(|e| err(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
            }
            _ => {}
        }
    }
    if files.is_empty() || metadata.is_empty() {
        return Err(err(
            StatusCode::UNPROCESSABLE_ENTITY,
            "need both files and metadata".into(),
        ));
    }

    let yy = school_year_yy();
    let now_ts = Utc::now().naive_utc();

    let mut tx = state.pool.begin().await.map_err(db_err)?;
    let mut saved: Vec<String> = Vec::new();
    for m in &metadata {
        if m.file_index >= files.len() {
            return Err(err(
                StatusCode::UNPROCESSABLE_ENTITY,
                "file_index out of range".into(),
            ));
        }
        let part = m.document_part.clone().unwrap_or_default();
        if !part.is_empty()
            && !code_exists(&mut *tx, "competition_document_part", &part)
                .await
                .map_err(db_err)?
        {
            return Err(err(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("unknown document_part: {part}"),
            ));
        }
        if !code_exists(&mut *tx, "competition_document_type", &m.document_type)
            .await
            .map_err(db_err)?
        {
            return Err(err(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("unknown document_type: {}", m.document_type),
            ));
        }
        if !valid_ext(&m.document_ext) {
            return Err(err(
                StatusCode::UNPROCESSABLE_ENTITY,
                format!("bad ext: {}", m.document_ext),
            ));
        }
        let name = document_name(
            &abbrev,
            volume,
            &pos_round,
            &category_doc,
            if part.is_empty() { None } else { Some(&part) },
            &m.document_type,
            &yy,
            m.is_hungarian,
            &m.document_ext,
        );
        if saved.contains(&name) {
            return Err(err(
                StatusCode::CONFLICT,
                format!("duplicate in batch: {name}"),
            ));
        }
        let res = sqlx::query!(
            "insert into round_document_submission \
             (pos_code, round_code, category_code, document_part, document_type, document_ext, is_hungarian, original_name, updated_on) \
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
            &pos_code,
            &pos_round,
            &pos_category,
            &part,
            &m.document_type,
            &m.document_ext,
            m.is_hungarian,
            &files[m.file_index].0,
            now_ts
        )
        .execute(&mut *tx)
        .await;
        match res {
            Ok(_) => saved.push(name),
            Err(e) => {
                let is_unique = e
                    .as_database_error()
                    .map(|d| d.is_unique_violation())
                    .unwrap_or(false);
                if is_unique {
                    return Err(err(
                        StatusCode::CONFLICT,
                        "document already submitted".into(),
                    ));
                }
                return Err(db_err(e));
            }
        }
    }
    let res = sqlx::query!(
        "update round_category_submission_info set updated_on = now() at time zone 'UTC' \
         where pos_code = $1 and round_code = $2 and category_code = $3",
        &pos_code,
        &pos_round,
        &pos_category
    )
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    if res.rows_affected() == 0 {
        sqlx::query!(
            "insert into round_category_submission_info \
             (pos_code, round_code, category_code, received_on, updated_on) \
             values ($1, $2, $3, (now() at time zone 'UTC')::date, now() at time zone 'UTC')",
            &pos_code,
            &pos_round,
            &pos_category
        )
        .execute(&mut *tx)
        .await
        .map_err(db_err)?;
    }
    tx.commit().await.map_err(db_err)?;

    let dir = state
        .document_dir
        .join(&pos_code)
        .join(&pos_round)
        .join(&pos_category);
    tokio::fs::create_dir_all(&dir)
        .await
        .map_err(|e| err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()))?;
    for (i, m) in metadata.iter().enumerate() {
        if let Err(e) = tokio::fs::write(dir.join(&saved[i]), &files[m.file_index].1).await {
            return Err(err(StatusCode::INTERNAL_SERVER_ERROR, e.to_string()));
        }
    }
    Ok(Json(SubmitResponse { saved }))
}

#[utoipa::path(
    delete,
    path = "/api/document/{pos_code}/{pos_round}/{pos_category}",
    params(
        ("pos_code" = String, Path, description = "POS code, e.g. mo"),
        ("pos_round" = String, Path, description = "Round code, e.g. dk"),
        ("pos_category" = String, Path, description = "Category code, e.g. A")
    ),
    request_body = DocumentDelete,
    responses(
        (status = 200, description = "Row deleted"),
        (status = 400, description = "No submission info row to update"),
        (status = 404, description = "No matching row"),
        (status = 422, description = "Invalid payload")
    )
)]
pub async fn document_delete(
    State(state): State<AppState>,
    _auth: AuthUser,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
    Json(payload): Json<DocumentDelete>,
) -> Result<StatusCode, StatusCode> {
    let mut tx = state
        .pool
        .begin()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    let res = sqlx::query!(
        "delete from round_document_submission \
         where pos_code = $1 and round_code = $2 and category_code = $3 \
           and document_part = $4 and document_type = $5 and document_ext = $6 and is_hungarian = $7",
        &pos_code,
        &pos_round,
        &pos_category,
        &payload.document_part,
        &payload.document_type,
        &payload.document_ext,
        payload.is_hungarian
    )
    .execute(&mut *tx)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if res.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }
    let res = sqlx::query!(
        "update round_category_submission_info set updated_on = now() at time zone 'UTC' \
         where pos_code = $1 and round_code = $2 and category_code = $3",
        &pos_code,
        &pos_round,
        &pos_category
    )
    .execute(&mut *tx)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if res.rows_affected() == 0 {
        return Err(StatusCode::BAD_REQUEST);
    }
    tx.commit()
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(StatusCode::OK)
}
