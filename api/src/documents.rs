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
use crate::auth::AppUser;
use crate::enums::code_exists;
use crate::error::{ApiError, ApiJson, ErrorBody};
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

/// One submitted document row; `updated_on` is a formatted timestamp (`fmt_ts`).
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

/// Names of the saved documents (POST submit, 201).
#[derive(Serialize, utoipa::ToSchema)]
pub struct SubmitResponse {
    saved: Vec<String>,
}

/// DELETE body identifying the document to remove (part/type/ext + is_hungarian).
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
        (status = 404, description = "No pos_round_category entry", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn document_list(
    State(state): State<AppState>,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
) -> Result<Json<Vec<DocumentRow>>, ApiError> {
    if !prc_exists(&state.pool, &pos_code, &pos_round, &pos_category).await? {
        return Err(ApiError::not_found("no pos_round_category entry"));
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
    .await?;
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
        (status = 201, description = "Saved document names", body = SubmitResponse),
        (status = 400, description = "Malformed multipart", body = ErrorBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 404, description = "No pos_round_category entry", body = ErrorBody),
        (status = 409, description = "Duplicate document (unique constraint)", body = ErrorBody),
        (status = 422, description = "Invalid metadata", body = ErrorBody),
        (status = 500, description = "Database or filesystem error", body = ErrorBody)
    )
)]
pub async fn document_submit(
    State(state): State<AppState>,
    auth: AppUser,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
    mut mp: Multipart,
) -> Result<(StatusCode, Json<SubmitResponse>), ApiError> {
    // role guard first: 403 even for a nonexistent prc (ADR-004)
    if !auth.can_manage_documents(&pos_code, &pos_category) {
        return Err(ApiError::forbidden(
            "role not allowed to manage documents of this pos/category",
        ));
    }
    if !prc_exists(&state.pool, &pos_code, &pos_round, &pos_category).await? {
        return Err(ApiError::not_found("no pos_round_category entry"));
    }
    let pos_row = sqlx::query!("select abbrev, volume from pos where code = $1", &pos_code)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(|| ApiError::not_found("unknown pos"))?;
    let abbrev = pos_row
        .abbrev
        .ok_or_else(|| ApiError::internal("null abbrev"))?;
    let volume = pos_row.volume;
    // Filename-safe category code (may be '' e.g. for ijso/ZaSŠ).
    let category_doc = sqlx::query_scalar!(
        "select category_code_document from pos_category where pos_code = $1 and category_code = $2",
        &pos_code,
        &pos_category
    )
    .fetch_optional(&state.pool)
    .await?
    .ok_or_else(|| ApiError::not_found("no pos_category entry"))?;

    let mut files: Vec<(String, Bytes)> = Vec::new();
    let mut metadata: Vec<SubmitMeta> = Vec::new();
    while let Some(field) = mp
        .next_field()
        .await
        .map_err(|e| ApiError::bad_request(e.to_string()))?
    {
        match field.name().unwrap_or("") {
            "files" => {
                let fname = field.file_name().unwrap_or("file").to_string();
                let data = field
                    .bytes()
                    .await
                    .map_err(|e| ApiError::bad_request(e.to_string()))?;
                files.push((fname, data));
            }
            "metadata" => {
                let text = field
                    .text()
                    .await
                    .map_err(|e| ApiError::bad_request(e.to_string()))?;
                metadata = serde_json::from_str(&text)
                    .map_err(|e| ApiError::validation_failed(e.to_string()))?;
            }
            _ => {}
        }
    }
    if files.is_empty() || metadata.is_empty() {
        return Err(ApiError::validation_failed("need both files and metadata"));
    }

    let yy = school_year_yy();
    let now_ts = Utc::now().naive_utc();

    let mut tx = state.pool.begin().await?;
    let mut saved: Vec<String> = Vec::new();
    for m in &metadata {
        if m.file_index >= files.len() {
            return Err(ApiError::validation_failed("file_index out of range"));
        }
        let part = m.document_part.clone().unwrap_or_default();
        if !part.is_empty() && !code_exists(&mut *tx, "competition_document_part", &part).await? {
            return Err(ApiError::validation_failed(format!(
                "unknown document_part: {part}"
            )));
        }
        if !code_exists(&mut *tx, "competition_document_type", &m.document_type).await? {
            return Err(ApiError::validation_failed(format!(
                "unknown document_type: {}",
                m.document_type
            )));
        }
        if !valid_ext(&m.document_ext) {
            return Err(ApiError::validation_failed(format!(
                "bad ext: {}",
                m.document_ext
            )));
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
            return Err(ApiError::conflict(format!("duplicate in batch: {name}")));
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
                    return Err(ApiError::conflict("document already submitted"));
                }
                return Err(ApiError::from(e));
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
    .await?;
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
        .await?;
    }
    // Write the files BEFORE committing (backlog item 3): a committed row must
    // always have its file on disk. The insert loop above already rejected duplicates
    // via the unique constraint (tx rolls back on drop, no files written yet), so a
    // 409 never overwrites an already-submitted file. If an fs write or the commit
    // fails, the tx rolls back and the files written so far are removed — disk and
    // DB stay consistent. A crash before commit leaves at most orphan files, which a
    // retry overwrites (the row was never committed).
    let dir = state
        .document_dir
        .join(&pos_code)
        .join(&pos_round)
        .join(&pos_category);
    tokio::fs::create_dir_all(&dir).await.map_err(|e| {
        tracing::error!(path = %dir.display(), error = %e, "failed to create document directory");
        ApiError::internal("internal error")
    })?;
    let mut written: Vec<std::path::PathBuf> = Vec::new();
    for (i, m) in metadata.iter().enumerate() {
        let path = dir.join(&saved[i]);
        match tokio::fs::write(&path, &files[m.file_index].1).await {
            Ok(_) => written.push(path),
            Err(e) => {
                tracing::error!(path = %path.display(), error = %e, "failed to write document file");
                remove_written(&written).await;
                return Err(ApiError::internal("internal error"));
            }
        }
    }
    if let Err(e) = tx.commit().await {
        remove_written(&written).await;
        return Err(ApiError::from(e));
    }
    Ok((StatusCode::CREATED, Json(SubmitResponse { saved })))
}

/// Best-effort removal of files written by a failed submit, so a rolled-back
/// transaction never leaves orphan files behind.
async fn remove_written(written: &[std::path::PathBuf]) {
    for p in written {
        if let Err(e) = tokio::fs::remove_file(p).await {
            tracing::warn!(path = %p.display(), error = %e, "failed to remove file after failed submit");
        }
    }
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
        (status = 400, description = "No submission info row to update", body = ErrorBody),
        (status = 401, description = "Not logged in", body = ErrorBody),
        (status = 403, description = "Logged in but role insufficient for this pos/category", body = ErrorBody),
        (status = 404, description = "No matching row", body = ErrorBody),
        (status = 422, description = "Invalid payload", body = ErrorBody),
        (status = 500, description = "Database error", body = ErrorBody)
    )
)]
pub async fn document_delete(
    State(state): State<AppState>,
    auth: AppUser,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
    ApiJson(payload): ApiJson<DocumentDelete>,
) -> Result<StatusCode, ApiError> {
    // role guard first: 403 even for a nonexistent row (ADR-004)
    if !auth.can_manage_documents(&pos_code, &pos_category) {
        return Err(ApiError::forbidden(
            "role not allowed to manage documents of this pos/category",
        ));
    }
    let mut tx = state.pool.begin().await?;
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
    .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::not_found("no matching row"));
    }
    let res = sqlx::query!(
        "update round_category_submission_info set updated_on = now() at time zone 'UTC' \
         where pos_code = $1 and round_code = $2 and category_code = $3",
        &pos_code,
        &pos_round,
        &pos_category
    )
    .execute(&mut *tx)
    .await?;
    if res.rows_affected() == 0 {
        return Err(ApiError::bad_request("no submission info row to update"));
    }
    tx.commit().await?;
    Ok(StatusCode::OK)
}
