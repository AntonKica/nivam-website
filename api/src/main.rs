use axum_extra::extract::cookie::Key;
use nivam_api::app::{build_app, AppState};
use sqlx::postgres::PgPool;

#[tokio::main]
async fn main() {
    nivam_api::logging::init_subscriber();
    let database_url = std::env::var("DATABASE_URL").unwrap_or_else(|_| {
        "postgres://nivam_website_user@localhost/nivam_website_local".to_string()
    });
    let document_dir = std::path::PathBuf::from(
        std::env::var("DOCUMENT_DIR").unwrap_or_else(|_| "../data/pos-documents".to_string()),
    );
    let bind = std::env::var("API_BIND").unwrap_or_else(|_| "127.0.0.1:3000".to_string());
    let session_secret = std::env::var("SESSION_SECRET").unwrap_or_else(|_| {
        tracing::warn!("SESSION_SECRET not set, using insecure dev default");
        "dev-only-insecure-session-secret-0123456789abcdef0123456789abcdef".to_string()
    });
    let cookie_key = Key::from(session_secret.as_bytes());
    let pool = PgPool::connect(&database_url).await.unwrap();
    // comma-separated origins allowed for cross-origin requests; empty = none
    // (the client is same-origin via the dev proxy / nginx)
    let cors_origins: Vec<axum::http::HeaderValue> = std::env::var("CORS_ALLOWED_ORIGINS")
        .unwrap_or_default()
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .filter_map(|s| match s.parse() {
            Ok(v) if s != "*" => Some(v),
            _ => {
                // a wildcard would defeat the restriction; refuse it explicitly
                tracing::warn!(origin = %s, "ignoring invalid/wildcard CORS_ALLOWED_ORIGINS entry");
                None
            }
        })
        .collect();

    let app = build_app(AppState {
        pool,
        document_dir,
        cookie_key,
        cors_origins,
    });

    let listener = tokio::net::TcpListener::bind(&bind).await.unwrap();
    tracing::info!("listening on http://{bind}/api/terminovnik");
    axum::serve(listener, app).await.unwrap();
}
