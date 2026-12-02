use axum::{
    body::Bytes,
    extract::{Multipart, Path, State},
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use chrono::{Datelike, Local, NaiveDate, NaiveDateTime, Utc};
use serde::{Deserialize, Serialize};
use sqlx::error::BoxDynError;
use sqlx::sqlite::{SqlitePool, SqliteTypeInfo, SqliteValueRef};
use sqlx::{Column, Decode, Row, Type, TypeInfo};
use tower_http::cors::CorsLayer;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

/// Date stored in sqlite as "D.M.YYYY" text (date column affinity).
#[derive(Debug, Clone)]
struct Date(NaiveDate);

impl Date {
    fn fmt(&self) -> String {
        self.0.format("%-d.%-m.%Y").to_string()
    }
}

impl<'r> Decode<'r, sqlx::Sqlite> for Date {
    fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
        let s = <&str as Decode<sqlx::Sqlite>>::decode(value)?;
        Ok(Date(NaiveDate::parse_from_str(s, "%d.%m.%Y")?))
    }
}

impl Type<sqlx::Sqlite> for Date {
    fn type_info() -> SqliteTypeInfo {
        <String as Type<sqlx::Sqlite>>::type_info()
    }
}

/// Timestamp stored in sqlite as text; rendered localized (sk-SK).
#[derive(Debug, Clone)]
struct Timestamp(NaiveDateTime);

impl Timestamp {
    fn fmt(&self) -> String {
        use chrono::format::Locale;
        self.0.and_utc().format_localized("%c", Locale::sk_SK).to_string()
    }
}

impl<'r> Decode<'r, sqlx::Sqlite> for Timestamp {
    fn decode(value: SqliteValueRef<'r>) -> Result<Self, BoxDynError> {
        let s = <&str as Decode<sqlx::Sqlite>>::decode(value)?;
        let dt = NaiveDateTime::parse_from_str(s, "%d.%m.%Y %H:%M:%S")
            .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%d %H:%M:%S"))
            .or_else(|_| NaiveDateTime::parse_from_str(s, "%Y-%m-%dT%H:%M:%S"))
            .or_else(|_| {
                NaiveDate::parse_from_str(s, "%d.%m.%Y")
                    .map(|d| d.and_hms_opt(0, 0, 0).unwrap())
            })
            .or_else(|_| {
                NaiveDate::parse_from_str(s, "%Y-%m-%d")
                    .map(|d| d.and_hms_opt(0, 0, 0).unwrap())
            })?;
        Ok(Timestamp(dt))
    }
}

impl Type<sqlx::Sqlite> for Timestamp {
    fn type_info() -> SqliteTypeInfo {
        <String as Type<sqlx::Sqlite>>::type_info()
    }
}

#[derive(sqlx::FromRow)]
struct Pos {
    #[allow(dead_code)]
    code: String,
    name: String,
    volume: i64,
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
    starts_on: Date,
    ends_on: Option<Date>,
    is_do: i64,
}

#[derive(sqlx::FromRow)]
struct Submission {
    received_on: Date,
    distributed_on: Option<Date>,
    updated_on: Timestamp,
}

#[derive(Serialize, utoipa::ToSchema)]
struct Cell {
    round_code: String,
    text: String,
    href: String,
    done: bool,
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
    submitted: String,
    distributed: String,
    updated: String,
}

#[derive(Deserialize)]
struct SubmitMeta {
    file_index: usize,
    document_part: Option<String>,
    document_type: String,
    document_ext: String,
    translation_code: Option<String>,
}

#[derive(Serialize, utoipa::ToSchema, sqlx::FromRow)]
struct DocumentRow {
    pos_code: String,
    round_code: String,
    category_code: String,
    document_part: String,
    document_type: String,
    document_ext: String,
    translation_code: String,
    original_name: String,
    updated_on: String,
}

#[derive(Serialize, utoipa::ToSchema)]
struct SubmitResponse {
    saved: Vec<String>,
}

#[derive(Clone)]
struct AppState {
    pool: SqlitePool,
    document_dir: std::path::PathBuf,
}

fn cell_text(p: &Prc) -> String {
    let start = p.starts_on.fmt();
    let end = p.ends_on.as_ref().map(|d| d.fmt()).unwrap_or_default();
    if p.is_do == 1 {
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
    let ending = if now.month() >= 9 { now.year() + 1 } else { now.year() };
    format!("{:02}", ending.rem_euclid(100))
}

/// `{abbrev}{volume}{round}{category}{part?}{type}{yy}{translation?}.{ext}`
fn document_name(
    abbrev: &str,
    volume: i64,
    round: &str,
    category: &str,
    part: Option<&str>,
    dtype: &str,
    yy: &str,
    translation: Option<&str>,
    ext: &str,
) -> String {
    format!(
        "{abbrev}{volume}{round}{category}{}{}{}{}.{ext}",
        part.unwrap_or(""),
        dtype,
        yy,
        translation.unwrap_or("")
    )
}

fn valid_ext(ext: &str) -> bool {
    !ext.is_empty() && ext.len() <= 16 && ext.chars().all(|c| c.is_ascii_alphanumeric())
}

fn valid_translation(tr: &str) -> bool {
    tr.len() == 2 && tr.chars().all(|c| c.is_ascii_lowercase())
}

async fn code_exists<'c, E>(ex: E, table: &str, code: &str) -> Result<bool, sqlx::Error>
where
    E: sqlx::Executor<'c, Database = sqlx::Sqlite>,
{
    let table = match table {
        "competition_document_part" | "competition_document_type" => table,
        _ => return Ok(false),
    };
    let n = sqlx::query_scalar::<_, i64>(&format!("select count(*) from {table} where code = ?"))
        .bind(code)
        .fetch_one(ex)
        .await?;
    Ok(n > 0)
}

async fn prc_exists(pool: &SqlitePool, pos: &str, round: &str, cat: &str) -> Result<bool, sqlx::Error> {
    let n = sqlx::query_scalar::<_, i64>(
        "select count(*) from pos_round_category where pos_code = ? and round_code = ? and category_code = ?",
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

    let pos_codes = sqlx::query_as::<_, (String,)>(
        "select code from pos order by volume desc",
    )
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

    let submissions: std::collections::HashSet<(String, String, String)> =
        sqlx::query_as::<_, (String, String, String)>(
            "select pos_code, round_code, category_code from round_category_submission_info",
        )
        .fetch_all(pool)
        .await
        .unwrap()
        .into_iter()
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
                        Some(x) => Cell {
                            round_code: r.code.clone(),
                            text: cell_text(x),
                            href: format!(
                                "/podklady/{}/{}/{}",
                                pos_code, r.code, p.category_code
                            ),
                            done: submissions
                                .contains(&(pos_code.clone(), r.code.clone(), p.category_code.clone())),
                        },
                        None => Cell {
                            round_code: r.code.clone(),
                            text: String::new(),
                            href: String::new(),
                            done: false,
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
    let pos = sqlx::query_as::<_, Pos>("select code, name, volume from pos where code = ?")
        .bind(&pos_code)
        .fetch_optional(&state.pool)
        .await
        .unwrap()
        .ok_or(StatusCode::NOT_FOUND)?;
    let round = sqlx::query_as::<_, (String, String)>("select code, name from round where code = ?")
        .bind(&pos_round)
        .fetch_optional(&state.pool)
        .await
        .unwrap()
        .ok_or(StatusCode::NOT_FOUND)?;
    let prc = sqlx::query_as::<_, Prc>(
        "select pos_code, round_code, category_code, starts_on, ends_on, is_do \
         from pos_round_category \
         where pos_code = ? and round_code = ? and category_code = ?",
    )
    .bind(&pos_code)
    .bind(&pos_round)
    .bind(&pos_category)
    .fetch_optional(&state.pool)
    .await
    .unwrap();

    let sub = sqlx::query_as::<_, Submission>(
        "select received_on, distributed_on, updated_on from round_category_submission_info \
         where pos_code = ? and round_code = ? and category_code = ?",
    )
    .bind(&pos_code)
    .bind(&pos_round)
    .bind(&pos_category)
    .fetch_optional(&state.pool)
    .await
    .unwrap();

    let dash = || "-".to_string();
    let (submitted, distributed, updated) = match &sub {
        Some(s) => (
            s.received_on.fmt(),
            s.distributed_on.as_ref().map(|d| d.fmt()).unwrap_or_else(dash),
            s.updated_on.fmt(),
        ),
        None => (dash(), dash(), dash()),
    };

    let termin = match &prc {
        Some(p) => match &p.ends_on {
            Some(e) => format!("{} - {}", p.starts_on.fmt(), e.fmt()),
            None => p.starts_on.fmt(),
        },
        None => String::new(),
    };

    let title = format!("{} – {}. ročník", pos.name, pos.volume);
    Ok(Json(PodkladyResponse {
        title,
        round_label: capitalize(&round.1),
        category_code: pos_category,
        termin,
        submitted,
        distributed,
        updated,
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

fn col_to_json(
    row: &sqlx::sqlite::SqliteRow,
    i: usize,
    col: &sqlx::sqlite::SqliteColumn,
) -> serde_json::Value {
    match col.type_info().name() {
        "INTEGER" => row
            .try_get::<Option<i64>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(serde_json::Value::Null),
        "REAL" => row
            .try_get::<Option<f64>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(serde_json::Value::Null),
        "TEXT" => row
            .try_get::<Option<String>, _>(i)
            .ok()
            .flatten()
            .map(serde_json::Value::from)
            .unwrap_or(serde_json::Value::Null),
        _ => serde_json::Value::Null,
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
    let rows = sqlx::query_as::<_, DocumentRow>(
        "select pos_code, round_code, category_code, document_part, document_type, \
               document_ext, translation_code, original_name, updated_on \
         from round_document_submission \
         where pos_code = ? and round_code = ? and category_code = ? \
         order by document_part, document_type, translation_code, document_ext",
    )
    .bind(&pos_code)
    .bind(&pos_round)
    .bind(&pos_category)
    .fetch_all(&state.pool)
    .await
    .map_err(|_| StatusCode::INTERNAL_SERVER_ERROR)?;
    Ok(Json(rows))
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
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
    mut mp: Multipart,
) -> Result<Json<SubmitResponse>, (StatusCode, String)> {
    let err = |s: StatusCode, m: String| (s, m);
    let db_err = |e: sqlx::Error| (StatusCode::INTERNAL_SERVER_ERROR, e.to_string());

    if !prc_exists(&state.pool, &pos_code, &pos_round, &pos_category).await.map_err(db_err)? {
        return Err(err(StatusCode::NOT_FOUND, "no pos_round_category entry".into()));
    }
    let (abbrev, volume) = sqlx::query_as::<_, (String, i64)>(
        "select abbrev, volume from pos where code = ?",
    )
    .bind(&pos_code)
    .fetch_optional(&state.pool)
    .await
    .map_err(db_err)?
    .ok_or_else(|| err(StatusCode::NOT_FOUND, "unknown pos".into()))?;
    // Filename-safe category code (may be '' e.g. for ijso/ZaSŠ).
    let category_doc = sqlx::query_scalar::<_, String>(
        "select category_code_document from pos_category where pos_code = ? and category_code = ?",
    )
    .bind(&pos_code)
    .bind(&pos_category)
    .fetch_optional(&state.pool)
    .await
    .map_err(db_err)?
    .ok_or_else(|| err(StatusCode::NOT_FOUND, "no pos_category entry".into()))?;

    let mut files: Vec<(String, Bytes)> = Vec::new();
    let mut metadata: Vec<SubmitMeta> = Vec::new();
    while let Some(field) = mp.next_field().await.map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))? {
        match field.name().unwrap_or("") {
            "files" => {
                let fname = field.file_name().unwrap_or("file").to_string();
                let data = field.bytes().await.map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?;
                files.push((fname, data));
            }
            "metadata" => {
                let text = field.text().await.map_err(|e| err(StatusCode::BAD_REQUEST, e.to_string()))?;
                metadata = serde_json::from_str(&text)
                    .map_err(|e| err(StatusCode::UNPROCESSABLE_ENTITY, e.to_string()))?;
            }
            _ => {}
        }
    }
    if files.is_empty() || metadata.is_empty() {
        return Err(err(StatusCode::UNPROCESSABLE_ENTITY, "need both files and metadata".into()));
    }

    let yy = school_year_yy();
    let now_ts = Utc::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let now_date = Local::now().format("%-d.%-m.%Y").to_string();

    let mut tx = state.pool.begin().await.map_err(db_err)?;
    let mut saved: Vec<String> = Vec::new();
    for m in &metadata {
        if m.file_index >= files.len() {
            return Err(err(StatusCode::UNPROCESSABLE_ENTITY, "file_index out of range".into()));
        }
        let part = m.document_part.clone().unwrap_or_default();
        let tr = m.translation_code.clone().unwrap_or_default();
        if !part.is_empty() && !code_exists(&mut *tx, "competition_document_part", &part).await.map_err(db_err)? {
            return Err(err(StatusCode::UNPROCESSABLE_ENTITY, format!("unknown document_part: {part}")));
        }
        if !code_exists(&mut *tx, "competition_document_type", &m.document_type).await.map_err(db_err)? {
            return Err(err(StatusCode::UNPROCESSABLE_ENTITY, format!("unknown document_type: {}", m.document_type)));
        }
        if !valid_ext(&m.document_ext) {
            return Err(err(StatusCode::UNPROCESSABLE_ENTITY, format!("bad ext: {}", m.document_ext)));
        }
        if !tr.is_empty() && !valid_translation(&tr) {
            return Err(err(StatusCode::UNPROCESSABLE_ENTITY, format!("bad translation: {tr}")));
        }
        let name = document_name(
            &abbrev, volume, &pos_round, &category_doc,
            if part.is_empty() { None } else { Some(&part) },
            &m.document_type, &yy,
            if tr.is_empty() { None } else { Some(&tr) },
            &m.document_ext,
        );
        if saved.contains(&name) {
            return Err(err(StatusCode::CONFLICT, format!("duplicate in batch: {name}")));
        }
        let res = sqlx::query(
            "insert into round_document_submission \
             (pos_code, round_code, category_code, document_part, document_type, document_ext, translation_code, original_name, updated_on) \
             values (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(&pos_code)
        .bind(&pos_round)
        .bind(&pos_category)
        .bind(&part)
        .bind(&m.document_type)
        .bind(&m.document_ext)
        .bind(&tr)
        .bind(&files[m.file_index].0)
        .bind(&now_ts)
        .execute(&mut *tx)
        .await;
        match res {
            Ok(_) => saved.push(name),
            Err(e) => {
                let is_unique = e
                    .as_database_error()
                    .map(|d| d.message().contains("UNIQUE"))
                    .unwrap_or(false);
                if is_unique {
                    return Err(err(StatusCode::CONFLICT, "document already submitted".into()));
                }
                return Err(db_err(e));
            }
        }
    }
    sqlx::query(
        "insert into round_category_submission_info (pos_code, round_code, category_code, received_on, updated_on) \
         values (?, ?, ?, ?, ?) \
         on conflict(pos_code, round_code, category_code) do update set updated_on = excluded.updated_on",
    )
    .bind(&pos_code)
    .bind(&pos_round)
    .bind(&pos_category)
    .bind(&now_date)
    .bind(&now_ts)
    .execute(&mut *tx)
    .await
    .map_err(db_err)?;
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

#[derive(OpenApi)]
#[openapi(
    paths(terminovnik, podklady, enum_lookup, document_list, document_submit),
    components(schemas(TerminovnikResponse, PosGroup, CategoryRow, Cell, PodkladyResponse, DocumentRow, SubmitResponse))
)]
struct ApiDoc;

#[tokio::main]
async fn main() {
    let db_path = std::env::var("NIVAM_DB").unwrap_or_else(|_| "../sqlite.db".to_string());
    let document_dir =
        std::path::PathBuf::from(std::env::var("DOCUMENT_DIR").unwrap_or_else(|_| "../data/pos-documents".to_string()));
    let pool = SqlitePool::connect(&db_path).await.unwrap();

    let app = Router::new()
        .route("/api/terminovnik", get(terminovnik))
        .route("/api/podklady/{pos_code}/{pos_round}/{pos_category}", get(podklady))
        .route("/api/enum/{schema}", get(enum_lookup))
        .route("/api/document/{pos_code}/{pos_round}/{pos_category}/submit/", post(document_submit))
        .route("/api/document/{pos_code}/{pos_round}/{pos_category}/submit", post(document_submit))
        .route("/api/document/{pos_code}/{pos_round}/{pos_category}/", get(document_list))
        .route("/api/document/{pos_code}/{pos_round}/{pos_category}", get(document_list))
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", ApiDoc::openapi()))
        .layer(CorsLayer::permissive())
        .with_state(AppState { pool, document_dir });

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
    println!("listening on http://127.0.0.1:3000/api/terminovnik");
    axum::serve(listener, app).await.unwrap();
}
