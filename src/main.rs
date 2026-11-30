use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Html,
    routing::get,
    Router,
};
use serde::Serialize;
use sqlx::sqlite::SqlitePool;
use tera::{Context, Tera};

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
    starts_on: String,
    ends_on: Option<String>,
    is_do: i64,
}

#[derive(Serialize)]
struct Cell {
    text: String,
    href: String,
}

#[derive(Serialize)]
struct CategoryRow {
    label: String,
    cells: Vec<Cell>,
}

#[derive(Serialize)]
struct PosGroup {
    title: String,
    categories: Vec<CategoryRow>,
}

#[derive(Clone)]
struct AppState {
    pool: SqlitePool,
    tera: Tera,
}

fn cell_text(p: &Prc) -> String {
    let end = p.ends_on.as_deref().unwrap_or("");
    if p.is_do == 1 {
        if end.is_empty() {
            format!("do {}", p.starts_on)
        } else {
            format!("do {}/{}", p.starts_on, end)
        }
    } else if !end.is_empty() {
        format!("{}–{}", p.starts_on, end)
    } else {
        p.starts_on.clone()
    }
}

fn capitalize(s: &str) -> String {
    let mut c = s.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => s.to_string(),
    }
}

async fn terminovnik(State(state): State<AppState>) -> Html<String> {
    let AppState { pool, tera } = state;

    let poses = sqlx::query_as::<_, Pos>("select code, name, volume from pos order by volume desc")
        .fetch_all(&pool)
        .await
        .unwrap();

    let rounds = sqlx::query_as::<_, (String, String)>(
        "select code, name from round \
         order by case code when 'dk' then 0 when 'sk' then 1 when 'ok' then 2 \
                          when 'kk' then 3 when 'ck' then 4 else 5 end",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    let prcs = sqlx::query_as::<_, Prc>(
        "select pos_code, round_code, category_code, starts_on, ends_on, is_do \
         from pos_round_category",
    )
    .fetch_all(&pool)
    .await
    .unwrap();

    let round_heads: Vec<RoundHead> = rounds
        .into_iter()
        .map(|(code, name)| RoundHead {
            label: capitalize(&name),
            code,
        })
        .collect();

    let mut groups = Vec::new();
    for pos in poses {
        let title = format!("{} – {}. ročník", pos.name, pos.volume);
        let mut cats: Vec<&Prc> = prcs.iter().filter(|p| p.pos_code == pos.code).collect();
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
                        x.pos_code == pos.code
                            && x.round_code == r.code
                            && x.category_code == p.category_code
                    }) {
                        Some(x) => Cell {
                            text: cell_text(x),
                            href: format!(
                                "/podklady/{}/{}/{}",
                                pos.code, r.code, p.category_code
                            ),
                        },
                        None => Cell {
                            text: String::new(),
                            href: String::new(),
                        },
                    }
                })
                .collect();
            let label = if p.category_code.chars().count() > 1 {
                format!("Kategórie {}", p.category_code)
            } else {
                format!("Kategória {}", p.category_code)
            };
            categories.push(CategoryRow { label, cells });
        }
        groups.push(PosGroup { title, categories });
    }

    let mut ctx = Context::new();
    ctx.insert("rounds", &round_heads);
    ctx.insert("ncol", &(round_heads.len() + 1));
    ctx.insert("groups", &groups);
    let html = tera.render("termínovnik.html", &ctx).unwrap();
    Html(html)
}

async fn podklady(
    State(state): State<AppState>,
    Path((pos_code, pos_round, pos_category)): Path<(String, String, String)>,
) -> Result<Html<String>, StatusCode> {
    let pos = sqlx::query_as::<_, Pos>("select code, name, volume from pos where code = ?")
        .bind(&pos_code)
        .fetch_optional(&state.pool)
        .await
        .unwrap()
        .ok_or(StatusCode::NOT_FOUND)?;
    let round = sqlx::query_as::<_, (String,)>("select name from round where code = ?")
        .bind(&pos_round)
        .fetch_optional(&state.pool)
        .await
        .unwrap()
        .ok_or(StatusCode::NOT_FOUND)?;

    let title = format!("{} – {}. ročník", pos.name, pos.volume);
    let html = format!(
        "<!DOCTYPE html>\n<html lang=\"sk\">\n<head><meta charset=\"utf-8\"><title>{title}</title></head>\n<body>\n<h1>{title}</h1>\n<p>Kolo: {}</p>\n<p>Kategória: {}</p>\n</body>\n</html>\n",
        round.0, pos_category
    );
    Ok(Html(html))
}

#[tokio::main]
async fn main() {
    let pool = SqlitePool::connect("sqlite.db").await.unwrap();
    let tera = Tera::new("templates/**/*").unwrap();

    let app = Router::new()
        .route("/terminovnik", get(terminovnik))
        .route("/podklady/{pos_code}/{pos_round}/{pos_category}", get(podklady))
        .with_state(AppState { pool, tera });

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
    println!("listening on http://127.0.0.1:3000/terminovnik");
    axum::serve(listener, app).await.unwrap();
}
