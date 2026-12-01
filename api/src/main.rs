use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
    routing::get,
    Router,
};
use chrono::{NaiveDate, NaiveDateTime};
use serde::Serialize;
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

#[derive(Clone)]
struct AppState {
    pool: SqlitePool,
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
        ("schema" = String, Path, description = "competition-document-part | competition-document-type | pos | round")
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
    let table = match schema.as_str() {
        "competition-document-part" => "competition_document_part",
        "competition-document-type" => "competition_document_type",
        "pos" => "pos",
        "round" => "round",
        _ => return Err(StatusCode::NOT_FOUND),
    };
    let sql = format!("select * from {table} order by code");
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

#[derive(OpenApi)]
#[openapi(
    paths(terminovnik, podklady, enum_lookup),
    components(schemas(TerminovnikResponse, PosGroup, CategoryRow, Cell, PodkladyResponse))
)]
struct ApiDoc;

#[tokio::main]
async fn main() {
    let db_path = std::env::var("NIVAM_DB").unwrap_or_else(|_| "../sqlite.db".to_string());
    let pool = SqlitePool::connect(&db_path).await.unwrap();

    let app = Router::new()
        .route("/api/terminovnik", get(terminovnik))
        .route("/api/podklady/{pos_code}/{pos_round}/{pos_category}", get(podklady))
        .route("/api/enum/{schema}", get(enum_lookup))
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", ApiDoc::openapi()))
        .layer(CorsLayer::permissive())
        .with_state(AppState { pool });

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
    println!("listening on http://127.0.0.1:3000/api/terminovnik");
    axum::serve(listener, app).await.unwrap();
}
