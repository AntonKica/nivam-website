use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::{
    body::Bytes,
    extract::{DefaultBodyLimit, FromRef, FromRequestParts, Multipart, Path, State},
    http::{request::Parts, StatusCode},
    response::Json,
    routing::{get, post},
    Router,
};
use axum_extra::extract::cookie::{Cookie, Key, SameSite, SignedCookieJar};
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::postgres::{PgColumn, PgPool, PgRow};
use sqlx::{Column, Row, Type};
use tower_http::cors::CorsLayer;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

/// Display format for date columns: "D.M.YYYY".
fn fmt_date(d: &NaiveDate) -> String {
    d.format("%-d.%-m.%Y").to_string()
}

/// Display format for timestamp columns, localized (sk-SK).
/// Stored timestamps are UTC; displayed in Europe/Bratislava (CET/CEST).
fn fmt_ts(dt: &NaiveDateTime) -> String {
    use chrono::format::Locale;
    dt.and_utc()
        .with_timezone(&chrono_tz::Europe::Bratislava)
        .format_localized("%c", Locale::sk_SK)
        .to_string()
}

#[derive(sqlx::FromRow)]
struct Pos {
    #[allow(dead_code)]
    code: String,
    name: String,
    volume: i16,
}

#[derive(Serialize)]
struct RoundHead {
    code: String,
    label: String,
}

#[derive(sqlx::FromRow)]
struct Prc {
    pos_code: String,
    round_code: String,
    category_code: String,
    starts_on: NaiveDate,
    ends_on: Option<NaiveDate>,
    is_do: bool,
}

#[derive(sqlx::FromRow)]
struct Submission {
    received_on: NaiveDate,
    distributed_on: Option<NaiveDate>,
    updated_on: NaiveDateTime,
}

#[derive(Deserialize, utoipa::ToSchema)]
struct RoundInfoUpdate {
    #[schema(value_type = String, example = "2027-01-15")]
    received_on: NaiveDate,
    #[schema(value_type = String, example = "2027-02-01")]
    distributed_on: Option<NaiveDate>,
}

#[derive(Serialize, utoipa::ToSchema)]
struct RoundInfoResponse {
    pos_code: String,
    round_code: String,
    category_code: String,
    received_on: String,
    distributed_on: Option<String>,
    updated_on: String,
}

#[derive(Serialize, utoipa::ToSchema)]
struct Cell {
    round_code: String,
    text: String,
    href: String,
    received_on: Option<String>,
    distributed_on: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema)]
struct CategoryRow {
    category_code: String,
    cells: Vec<Cell>,
}

#[derive(Serialize, utoipa::ToSchema)]
struct PosGroup {
    pos_code: String,
    categories: Vec<CategoryRow>,
}

#[derive(Serialize, utoipa::ToSchema)]
struct TerminovnikResponse {
    groups: Vec<PosGroup>,
}

#[derive(Serialize, utoipa::ToSchema)]
struct PodkladyResponse {
    title: String,
    round_label: String,
    category_code: String,
    termin: String,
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
struct DocumentRow {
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
struct SubmitResponse {
    saved: Vec<String>,
}

#[derive(Deserialize, utoipa::ToSchema)]
struct DocumentDelete {
    document_part: String,
    document_type: String,
    document_ext: String,
    is_hungarian: bool,
}

#[derive(Clone)]
struct AppState {
    pool: PgPool,
    document_dir: std::path::PathBuf,
    cookie_key: Key,
}

impl FromRef<AppState> for Key {
    fn from_ref(state: &AppState) -> Self {
        state.cookie_key.clone()
    }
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

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s.to_string(),
    }
}

/// Two-digit school-year suffix: Sep–Dec belongs to the ending year, e.g. "27" for 2026/27.
fn school_year_yy() -> String {
    let now = Local::now();
    let ending = if now.month() >= 9 {
        now.year() + 1
    } else {
        now.year()
    };
    format!("{:02}", ending.rem_euclid(100))
}

/// `{abbrev}{volume}{round}{category}{part?}{type}{yy}{m?}.{ext}`
// Phase 2 refactor will collapse these into a struct; allow until then.
#[allow(clippy::too_many_arguments)]
fn document_name(
    abbrev: &str,
    volume: i16,
    round: &str,
    category: &str,
    part: Option<&str>,
    dtype: &str,
    yy: &str,
    is_hungarian: bool,
    ext: &str,
) -> String {
    format!(
        "{abbrev}{volume}{round}{category}{}{}{}{}.{ext}",
        part.unwrap_or(""),
        dtype,
        yy,
        if is_hungarian { "m" } else { "" }
    )
}

fn valid_ext(ext: &str) -> bool {
    !ext.is_empty() && ext.len() <= 16 && ext.chars().all(|c| c.is_ascii_alphanumeric())
}

async fn code_exists<'c, E>(ex: E, table: &str, code: &str) -> Result<bool, sqlx::Error>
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

async fn prc_exists(pool: &PgPool, pos: &str, round: &str, cat: &str) -> Result<bool, sqlx::Error> {
    let n = sqlx::query_scalar::<_, i64>(
        "select count(*) from pos_round_category where pos_code = $1 and round_code = $2 and category_code = $3",
    )
    .bind(pos)
    .bind(round)
    .bind(cat)
    .fetch_one(pool)
    .await?;
    Ok(n > 0)
}

#[utoipa::path(
    get,
    path = "/api/terminovnik",
    responses((status = 200, description = "Calendar grid with unresolved enum codes", body = TerminovnikResponse))
)]
async fn terminovnik(State(state): State<AppState>) -> Json<TerminovnikResponse> {
    let pool = &state.pool;

    let pos_codes = sqlx::query_as::<_, (String,)>("select code from pos order by volume desc")
        .fetch_all(pool)
        .await
        .unwrap();

    let rounds = sqlx::query_as::<_, (String, String)>(
        "select code, name from round \
         order by case code when 'dk' then 0 when 'sk' then 1 when 'ok' then 2 \
                          when 'kk' then 3 when 'ck' then 4 else 5 end",
    )
    .fetch_all(pool)
    .await
    .unwrap();

    let prcs = sqlx::query_as::<_, Prc>(
        "select pos_code, round_code, category_code, starts_on, ends_on, is_do \
         from pos_round_category",
    )
    .fetch_all(pool)
    .await
    .unwrap();

    let submissions: std::collections::HashMap<
        (String, String, String),
        (NaiveDate, Option<NaiveDate>),
    > = sqlx::query_as::<_, (String, String, String, NaiveDate, Option<NaiveDate>)>(
        "select pos_code, round_code, category_code, received_on, distributed_on \
             from round_category_submission_info",
    )
    .fetch_all(pool)
    .await
    .unwrap()
    .into_iter()
    .map(|(p, r, c, received, distributed)| ((p, r, c), (received, distributed)))
    .collect();

    let round_heads: Vec<RoundHead> = rounds
        .into_iter()
        .map(|(code, name)| RoundHead {
            label: capitalize(&name),
            code,
        })
        .collect();

    let mut groups = Vec::new();
    for (pos_code,) in pos_codes {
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

    Json(TerminovnikResponse { groups })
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
        (status = 404, description = "Unknown pos/round/category")
    )
)]
async fn podklady(
    State(state): State<AppState>,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
) -> Result<Json<PodkladyResponse>, StatusCode> {
    let pos = sqlx::query_as::<_, Pos>("select code, name, volume from pos where code = $1")
        .bind(&pos_code)
        .fetch_optional(&state.pool)
        .await
        .unwrap()
        .ok_or(StatusCode::NOT_FOUND)?;
    let round =
        sqlx::query_as::<_, (String, String)>("select code, name from round where code = $1")
            .bind(&pos_round)
            .fetch_optional(&state.pool)
            .await
            .unwrap()
            .ok_or(StatusCode::NOT_FOUND)?;
    let prc = sqlx::query_as::<_, Prc>(
        "select pos_code, round_code, category_code, starts_on, ends_on, is_do \
         from pos_round_category \
         where pos_code = $1 and round_code = $2 and category_code = $3",
    )
    .bind(&pos_code)
    .bind(&pos_round)
    .bind(&pos_category)
    .fetch_optional(&state.pool)
    .await
    .unwrap();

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
        round_label: capitalize(&round.1),
        category_code: pos_category,
        termin,
    }))
}

#[utoipa::path(
    get,
    path = "/api/enum/{schema}",
    params(
        ("schema" = String, Path, description = "competition-document-part | competition-document-type | pos | pos-category | round")
    ),
    responses(
        (status = 200, description = "Enum rows", body = Vec<serde_json::Value>),
        (status = 404, description = "Unknown schema")
    )
)]
async fn enum_lookup(
    State(state): State<AppState>,
    Path(schema): Path<String>,
) -> Result<Json<Vec<serde_json::Value>>, StatusCode> {
    // Table names cannot be bind parameters; whitelist dash-form names only.
    let (table, order) = match schema.as_str() {
        "competition-document-part" => ("competition_document_part", "code"),
        "competition-document-type" => ("competition_document_type", "code"),
        "pos" => ("pos", "code"),
        "round" => ("round", "code"),
        "pos-category" => ("pos_category", "pos_code, category_code"),
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let sql = format!("select * from {table} order by {order}");
    let rows = sqlx::query(&sql)
        .fetch_all(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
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

fn col_to_json(row: &PgRow, i: usize, col: &PgColumn) -> serde_json::Value {
    let null = serde_json::Value::Null;
    let ti = col.type_info().clone();
    if ti == <bool as Type<sqlx::Postgres>>::type_info() {
        row.try_get::<Option<bool>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(null)
    } else if ti == <i16 as Type<sqlx::Postgres>>::type_info() {
        row.try_get::<Option<i16>, _>(i)
            .ok()
            .flatten()
            .map(|v| serde_json::Value::from(v as i64))
            .unwrap_or(null)
    } else if ti == <i32 as Type<sqlx::Postgres>>::type_info()
        || ti == <i64 as Type<sqlx::Postgres>>::type_info()
    {
        row.try_get::<Option<i64>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(null)
    } else if ti == <f32 as Type<sqlx::Postgres>>::type_info()
        || ti == <f64 as Type<sqlx::Postgres>>::type_info()
    {
        row.try_get::<Option<f64>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(null)
    } else if ti == <NaiveDate as Type<sqlx::Postgres>>::type_info() {
        row.try_get::<Option<NaiveDate>, _>(i)
            .ok()
            .flatten()
            .map(|d| serde_json::Value::from(d.format("%Y-%m-%d").to_string()))
            .unwrap_or(null)
    } else if ti == <NaiveDateTime as Type<sqlx::Postgres>>::type_info()
        || ti == <chrono::DateTime<Utc> as Type<sqlx::Postgres>>::type_info()
    {
        row.try_get::<Option<NaiveDateTime>, _>(i)
            .ok()
            .flatten()
            .map(|dt| serde_json::Value::from(dt.format("%Y-%m-%d %H:%M:%S").to_string()))
            .unwrap_or(null)
    } else {
        row.try_get::<Option<String>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(null)
    }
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
async fn document_list(
    State(state): State<AppState>,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
) -> Result<Json<Vec<DocumentRow>>, StatusCode> {
    if !prc_exists(&state.pool, &pos_code, &pos_round, &pos_category)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    {
        return Err(StatusCode::NOT_FOUND);
    }
    let rows = sqlx::query_as::<_, DocumentRowDb>(
        "select pos_code, round_code, category_code, document_part, document_type, \
               document_ext, is_hungarian, original_name, updated_on \
         from round_document_submission \
         where pos_code = $1 and round_code = $2 and category_code = $3 \
         order by document_part, document_type, is_hungarian, document_ext",
    )
    .bind(&pos_code)
    .bind(&pos_round)
    .bind(&pos_category)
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
async fn document_submit(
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
    let (abbrev, volume) =
        sqlx::query_as::<_, (String, i16)>("select abbrev, volume from pos where code = $1")
            .bind(&pos_code)
            .fetch_optional(&state.pool)
            .await
            .map_err(db_err)?
            .ok_or_else(|| err(StatusCode::NOT_FOUND, "unknown pos".into()))?;
    // Filename-safe category code (may be '' e.g. for ijso/ZaSŠ).
    let category_doc = sqlx::query_scalar::<_, String>(
        "select category_code_document from pos_category where pos_code = $1 and category_code = $2",
    )
    .bind(&pos_code)
    .bind(&pos_category)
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
        let res = sqlx::query(
            "insert into round_document_submission \
             (pos_code, round_code, category_code, document_part, document_type, document_ext, is_hungarian, original_name, updated_on) \
             values ($1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(&pos_code)
        .bind(&pos_round)
        .bind(&pos_category)
        .bind(&part)
        .bind(&m.document_type)
        .bind(&m.document_ext)
        .bind(m.is_hungarian)
        .bind(&files[m.file_index].0)
        .bind(now_ts)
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
    let res = sqlx::query(
        "update round_category_submission_info set updated_on = now() at time zone 'UTC' \
         where pos_code = $1 and round_code = $2 and category_code = $3",
    )
    .bind(&pos_code)
    .bind(&pos_round)
    .bind(&pos_category)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
    if res.rows_affected() == 0 {
        sqlx::query(
            "insert into round_category_submission_info \
             (pos_code, round_code, category_code, received_on, updated_on) \
             values ($1, $2, $3, (now() at time zone 'UTC')::date, now() at time zone 'UTC')",
        )
        .bind(&pos_code)
        .bind(&pos_round)
        .bind(&pos_category)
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
async fn document_delete(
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
    let res = sqlx::query(
        "delete from round_document_submission \
         where pos_code = $1 and round_code = $2 and category_code = $3 \
           and document_part = $4 and document_type = $5 and document_ext = $6 and is_hungarian = $7",
    )
    .bind(&pos_code)
    .bind(&pos_round)
    .bind(&pos_category)
    .bind(&payload.document_part)
    .bind(&payload.document_type)
    .bind(&payload.document_ext)
    .bind(payload.is_hungarian)
    .execute(&mut *tx)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if res.rows_affected() == 0 {
        return Err(StatusCode::NOT_FOUND);
    }
    let res = sqlx::query(
        "update round_category_submission_info set updated_on = now() at time zone 'UTC' \
         where pos_code = $1 and round_code = $2 and category_code = $3",
    )
    .bind(&pos_code)
    .bind(&pos_round)
    .bind(&pos_category)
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
async fn round_info_get(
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
async fn round_info_update(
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

#[derive(Serialize, utoipa::ToSchema)]
struct HealthResponse {
    status: &'static str,
}

#[utoipa::path(
    get,
    path = "/api/health",
    responses(
        (status = 200, description = "API and database reachable", body = HealthResponse),
        (status = 503, description = "Database unreachable")
    )
)]
async fn health(State(state): State<AppState>) -> Result<Json<HealthResponse>, StatusCode> {
    match sqlx::query_scalar::<_, i64>("select 1::bigint")
        .fetch_one(&state.pool)
        .await
    {
        Ok(_) => Ok(Json(HealthResponse { status: "ok" })),
        Err(_) => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

#[derive(Deserialize, utoipa::ToSchema)]
struct LoginRequest {
    username: String,
    /// Plaintext password sent by the client (field name kept for client compatibility).
    password_hash: String,
}

#[derive(Serialize, utoipa::ToSchema)]
struct LoginResponse {
    username: String,
}

const SESSION_COOKIE: &str = "nivam_session";
const SESSION_TTL_SECS: i64 = 7 * 24 * 60 * 60;

fn session_value(user_id: i64) -> String {
    format!("{}:{}", user_id, Utc::now().timestamp() + SESSION_TTL_SECS)
}

#[utoipa::path(
    post,
    path = "/api/login",
    request_body = LoginRequest,
    responses(
        (status = 200, description = "Logged in; signed session cookie set", body = LoginResponse),
        (status = 401, description = "Invalid username or password")
    )
)]
async fn login(
    State(state): State<AppState>,
    jar: SignedCookieJar,
    Json(payload): Json<LoginRequest>,
) -> Result<(SignedCookieJar, Json<LoginResponse>), StatusCode> {
    let row = sqlx::query_as::<_, (i64, String)>(
        "select id::bigint, password_hash from app_user where username = $1",
    )
    .bind(&payload.username)
    .fetch_optional(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
    .ok_or(StatusCode::UNAUTHORIZED)?;

    let parsed = PasswordHash::new(&row.1).map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    if Argon2::default()
        .verify_password(payload.password_hash.as_bytes(), &parsed)
        .is_err()
    {
        return Err(StatusCode::UNAUTHORIZED);
    }

    sqlx::query("update app_user set last_logged_in = $1 where id = $2")
        .bind(Utc::now().naive_utc())
        .bind(row.0)
        .execute(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;

    let jar = jar.add(
        Cookie::build((SESSION_COOKIE, session_value(row.0)))
            .path("/")
            .http_only(true)
            .same_site(SameSite::Lax)
            .build(),
    );

    Ok((
        jar,
        Json(LoginResponse {
            username: payload.username,
        }),
    ))
}

#[utoipa::path(
    post,
    path = "/api/logout",
    responses((status = 200, description = "Logged out; session cookie cleared"))
)]
async fn logout(jar: SignedCookieJar) -> SignedCookieJar {
    jar.remove(Cookie::build((SESSION_COOKIE, "")).path("/").build())
}

struct AuthUser {
    id: i64,
}

impl<S> FromRequestParts<S> for AuthUser
where
    S: Send + Sync,
    Key: FromRef<S>,
{
    type Rejection = StatusCode;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        let jar = SignedCookieJar::<Key>::from_request_parts(parts, state)
            .await
            .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
        let cookie = jar.get(SESSION_COOKIE).ok_or(StatusCode::UNAUTHORIZED)?;
        let (id, exp) = cookie
            .value()
            .split_once(':')
            .ok_or(StatusCode::UNAUTHORIZED)?;
        let id: i64 = id.parse().map_err(|_| StatusCode::UNAUTHORIZED)?;
        let exp: i64 = exp.parse().map_err(|_| StatusCode::UNAUTHORIZED)?;
        if exp < Utc::now().timestamp() {
            return Err(StatusCode::UNAUTHORIZED);
        }
        Ok(AuthUser { id })
    }
}

#[derive(Serialize, utoipa::ToSchema)]
struct MeResponse {
    username: String,
}

#[utoipa::path(
    get,
    path = "/api/me",
    responses(
        (status = 200, description = "Currently logged-in user", body = MeResponse),
        (status = 401, description = "Not logged in")
    )
)]
async fn me(State(state): State<AppState>, auth: AuthUser) -> Result<Json<MeResponse>, StatusCode> {
    let (username,) = sqlx::query_as::<_, (String,)>("select username from app_user where id = $1")
        .bind(auth.id)
        .fetch_optional(&state.pool)
        .await
        .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?
        .ok_or(StatusCode::UNAUTHORIZED)?;
    Ok(Json(MeResponse { username }))
}

#[derive(Serialize, utoipa::ToSchema)]
struct RoundInfoRow {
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
    path = "/api/round-info/{pos_category}",
    responses((status = 200, description = "Round info for all rounds and categories of the pos", body = Vec<RoundInfoRow>))
)]
async fn round_info_list(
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

#[derive(Serialize, utoipa::ToSchema)]
struct TimelineEntry {
    pos_code: String,
    human_code: String,
    round_code: String,
    round_label: String,
    category_code: String,
    starts_on: String,
    ends_on: Option<String>,
    is_do: bool,
    received_on: Option<String>,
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
    responses((status = 200, description = "All pos_round_category rows with ISO dates; bucketing is done client-side", body = Vec<TimelineEntry>))
)]
async fn timeline(State(state): State<AppState>) -> Json<Vec<TimelineEntry>> {
    let rows = sqlx::query_as::<_, TimelineRow>(
        "select p.code as pos_code, p.human_code, r.code as round_code, r.name as round_label, \
               prc.category_code, prc.starts_on, prc.ends_on, prc.is_do, \
               s.received_on, s.distributed_on \
         from pos_round_category prc \
         join pos p on p.code = prc.pos_code \
         join round r on r.code = prc.round_code \
         left join round_category_submission_info s \
           on s.pos_code = prc.pos_code and s.round_code = prc.round_code and s.category_code = prc.category_code \
         order by prc.starts_on, p.volume desc, \
           case r.code when 'dk' then 0 when 'sk' then 1 when 'ok' then 2 when 'kk' then 3 when 'ck' then 4 else 5 end, \
           prc.category_code",
    )
    .fetch_all(&state.pool)
    .await
    .unwrap();
    let iso = |d: &NaiveDate| d.format("%Y-%m-%d").to_string();
    Json(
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
    )
}

#[derive(OpenApi)]
#[openapi(
    paths(
        health,
        login,
        logout,
        me,
        terminovnik,
        podklady,
        enum_lookup,
        document_list,
        document_submit,
        document_delete,
        round_info_get,
        round_info_update,
        round_info_list,
        timeline
    ),
    components(schemas(
        HealthResponse,
        LoginRequest,
        LoginResponse,
        MeResponse,
        TerminovnikResponse,
        PosGroup,
        CategoryRow,
        Cell,
        PodkladyResponse,
        DocumentRow,
        SubmitResponse,
        DocumentDelete,
        RoundInfoResponse,
        RoundInfoUpdate,
        RoundInfoRow,
        TimelineEntry
    ))
)]
struct ApiDoc;

fn build_app(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/me", get(me))
        .route("/api/terminovnik", get(terminovnik))
        .route(
            "/api/podklady/{pos_code}/{pos_round}/{pos_category}",
            get(podklady),
        )
        .route("/api/enum/{schema}", get(enum_lookup))
        .route(
            "/api/document/{pos_code}/{pos_round}/{pos_category}/submit",
            post(document_submit).layer(DefaultBodyLimit::max(100 * 1024 * 1024)),
        )
        .route(
            "/api/document/{pos_code}/{pos_round}/{pos_category}",
            get(document_list).delete(document_delete),
        )
        .route("/api/round-info/{pos_category}", get(round_info_list))
        .route(
            "/api/round-info/{pos_category}/{round_code}/{category_code}",
            get(round_info_get),
        )
        .route(
            "/api/round-info/{pos_category}/{round_code}/{category_code}",
            post(round_info_update),
        )
        .route("/api/timeline", get(timeline))
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", ApiDoc::openapi()))
        .layer(CorsLayer::permissive())
        .with_state(state)
}

#[tokio::main]
async fn main() {
    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://nivam_website_user@localhost/nivam_website_local".to_string()
    });
    let document_dir = std::path::PathBuf::from(
        std::env::var("DOCUMENT_DIR").unwrap_or_else(|_| "../data/pos-documents".to_string()),
    );
    let bind = std::env::var("API_BIND").unwrap_or_else(|_| "127.0.0.1:3000".to_string());
    let session_secret = std::env::var("SESSION_SECRET").unwrap_or_else(|_| {
        eprintln!("warning: SESSION_SECRET not set, using insecure dev default");
        "dev-only-insecure-session-secret-0123456789abcdef0123456789abcdef".to_string()
    });
    let cookie_key = Key::from(session_secret.as_bytes());
    let pool = PgPool::connect(&database_url).await.unwrap();

    let app = build_app(AppState {
        pool,
        document_dir,
        cookie_key,
    });

    let listener = tokio::net::TcpListener::bind(&bind).await.unwrap();
    println!("listening on http://{bind}/api/terminovnik");
    axum::serve(listener, app).await.unwrap();
}

#[cfg(test)]
mod tests;
