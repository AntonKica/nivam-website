use axum::{
    extract::{DefaultBodyLimit, FromRef, State},
    http::StatusCode,
    response::Json,
    routing::{get, post},
    Router,
};
use axum_extra::extract::cookie::Key;
use serde::Serialize;
use sqlx::postgres::PgPool;
use tower_http::cors::CorsLayer;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::auth::{login, logout, me};
use crate::documents::{document_delete, document_list, document_submit};
use crate::enums::enum_lookup;
use crate::podklady::podklady;
use crate::round_info::{round_info_get, round_info_list, round_info_update};
use crate::terminovnik::terminovnik;
use crate::timeline::timeline;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub document_dir: std::path::PathBuf,
    pub cookie_key: Key,
}

impl FromRef<AppState> for Key {
    fn from_ref(state: &AppState) -> Self {
        state.cookie_key.clone()
    }
}

#[derive(Serialize, utoipa::ToSchema)]
pub struct HealthResponse {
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
pub async fn health(State(state): State<AppState>) -> Result<Json<HealthResponse>, StatusCode> {
    match sqlx::query_scalar::<_, i64>("select 1::bigint")
        .fetch_one(&state.pool)
        .await
    {
        Ok(_) => Ok(Json(HealthResponse { status: "ok" })),
        Err(_) => Err(StatusCode::SERVICE_UNAVAILABLE),
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        health,
        crate::auth::login,
        crate::auth::logout,
        crate::auth::me,
        crate::terminovnik::terminovnik,
        crate::podklady::podklady,
        crate::enums::enum_lookup,
        crate::documents::document_list,
        crate::documents::document_submit,
        crate::documents::document_delete,
        crate::round_info::round_info_get,
        crate::round_info::round_info_update,
        crate::round_info::round_info_list,
        crate::timeline::timeline
    ),
    components(schemas(
        HealthResponse,
        crate::auth::LoginRequest,
        crate::auth::LoginResponse,
        crate::auth::MeResponse,
        crate::terminovnik::TerminovnikResponse,
        crate::terminovnik::PosGroup,
        crate::terminovnik::CategoryRow,
        crate::terminovnik::Cell,
        crate::podklady::PodkladyResponse,
        crate::documents::DocumentRow,
        crate::documents::SubmitResponse,
        crate::documents::DocumentDelete,
        crate::round_info::RoundInfoResponse,
        crate::round_info::RoundInfoUpdate,
        crate::round_info::RoundInfoRow,
        crate::timeline::TimelineEntry
    ))
)]
pub struct ApiDoc;

pub fn build_app(state: AppState) -> Router {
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
