use axum::{
    extract::{DefaultBodyLimit, FromRef, State},
    http::{header, HeaderValue, Method},
    response::Json,
    routing::{get, post, put},
    Router,
};
use axum_extra::extract::cookie::Key;
use serde::Serialize;
use sqlx::postgres::PgPool;
use tower_http::cors::CorsLayer;
use utoipa::OpenApi;
use utoipa_swagger_ui::SwaggerUi;

use crate::auth::{change_password, login, logout, me, update_me};
use crate::documents::{document_delete, document_list, document_submit};
use crate::enums::enum_lookup;
use crate::error::{ApiError, ErrorBody};
use crate::podklady::podklady;
use crate::round_info::{round_info_get, round_info_list, round_info_update};
use crate::terminovnik::terminovnik;
use crate::timeline::timeline;
use crate::users;

#[derive(Clone)]
pub struct AppState {
    pub pool: PgPool,
    pub document_dir: std::path::PathBuf,
    pub cookie_key: Key,
    /// Allowed CORS origins (from `CORS_ALLOWED_ORIGINS`, comma-separated).
    /// Empty = no cross-origin access; the client is same-origin via the dev proxy
    /// (`client/proxy.conf.json`) or nginx in prod/test. Backlog item 4.
    pub cors_origins: Vec<HeaderValue>,
}

/// CORS restricted to the configured origins (backlog item 4): only GET/POST/DELETE
/// with a `Content-Type` header, credentials allowed only for those explicit origins.
/// The whole list is passed at once (`From<Vec<HeaderValue>>` = membership check);
/// an empty list means no cross-origin access at all — never a wildcard.
fn cors_layer(origins: &[HeaderValue]) -> CorsLayer {
    CorsLayer::new()
        .allow_credentials(true)
        .allow_methods([Method::GET, Method::POST, Method::DELETE])
        .allow_headers([header::CONTENT_TYPE])
        .allow_origin(origins.to_vec())
}

impl FromRef<AppState> for Key {
    fn from_ref(state: &AppState) -> Self {
        state.cookie_key.clone()
    }
}

/// API + database health and build identification (docs/005-build-identification).
#[derive(Serialize, utoipa::ToSchema)]
pub struct HealthResponse {
    status: &'static str,
    /// `CARGO_PKG_VERSION`.
    version: &'static str,
    /// `git describe --tags --always --dirty` at build time (`build.rs`); "unknown" without
    /// git metadata, "dev" if the env var was not set at compile time.
    git: &'static str,
    /// UTC build time as YYYYMMDDHHMM (`build.rs`); "dev" if the env var was not set.
    built: &'static str,
    /// Full build identifier: `{git}-{built}` (docs/005-build-identification/).
    build: String,
}

#[utoipa::path(
    get,
    path = "/api/health",
    responses(
        (status = 200, description = "API and database reachable", body = HealthResponse),
        (status = 503, description = "Database unreachable", body = ErrorBody)
    )
)]
pub async fn health(State(state): State<AppState>) -> Result<Json<HealthResponse>, ApiError> {
    match sqlx::query_scalar!("select 1::bigint")
        .fetch_one(&state.pool)
        .await
    {
        Ok(_) => {
            let git = option_env!("NIVAM_GIT_DESCRIBE").unwrap_or("dev");
            let built = option_env!("NIVAM_BUILD_TS").unwrap_or("dev");
            Ok(Json(HealthResponse {
                status: "ok",
                version: env!("CARGO_PKG_VERSION"),
                git,
                built,
                build: format!("{git}-{built}"),
            }))
        }
        Err(_) => Err(ApiError::service_unavailable()),
    }
}

#[derive(OpenApi)]
#[openapi(
    paths(
        health,
        crate::auth::login,
        crate::auth::logout,
        crate::auth::me,
        crate::auth::update_me,
        crate::auth::change_password,
        crate::terminovnik::terminovnik,
        crate::podklady::podklady,
        crate::enums::enum_lookup,
        crate::documents::document_list,
        crate::documents::document_submit,
        crate::documents::document_delete,
        crate::round_info::round_info_get,
        crate::round_info::round_info_update,
        crate::round_info::round_info_list,
        crate::timeline::timeline,
        crate::users::list_users,
        crate::users::get_user,
        crate::users::create_users,
        crate::users::update_role_mapping,
        crate::users::activation_token,
        crate::users::disable_user,
        crate::users::reactivate_user,
        crate::users::reset_user,
        crate::users::remove_user,
        crate::users::activation_get,
        crate::users::activation_post
    ),
    components(schemas(
        HealthResponse,
        crate::error::ErrorBody,
        crate::auth::LoginRequest,
        crate::auth::LoginResponse,
        crate::auth::MeResponse,
        crate::auth::UpdateMeRequest,
        crate::auth::ChangePasswordRequest,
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
        crate::timeline::TimelineEntry,
        crate::auth::Role,
        crate::auth::RoleAssignment,
        crate::auth::UserState,
        crate::auth::UserType,
        crate::users::UserRow,
        crate::users::ContactInfo,
        crate::users::RoleAssignmentResponse,
        crate::users::CreateUserRequest,
        crate::users::CreatedUserResponse,
        crate::users::RoleMappingRequest,
        crate::users::RoleMappingEntryRequest,
        crate::users::RoleMappingResponse,
        crate::users::RoleMappingEntryResponse,
        crate::users::LeaderEntryRequest,
        crate::users::LeaderEntryResponse,
        crate::users::UserRef,
        crate::error::RowError,
        crate::users::ActivationTokenResponse,
        crate::users::ActivationInfo,
        crate::users::ActivateRequest
    ))
)]
pub struct ApiDoc;

pub fn build_app(state: AppState) -> Router {
    Router::new()
        .route("/api/health", get(health))
        .route("/api/login", post(login))
        .route("/api/logout", post(logout))
        .route("/api/me", get(me).put(update_me))
        .route("/api/me/password", post(change_password))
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
        .route(
            "/api/users",
            get(users::list_users).post(users::create_users),
        )
        .route("/api/users/{id}", get(users::get_user))
        .route("/api/role-mapping", put(users::update_role_mapping))
        .route(
            "/api/users/{id}/activation-token",
            post(users::activation_token),
        )
        .route("/api/users/{id}/disable", post(users::disable_user))
        .route("/api/users/{id}/reactivate", post(users::reactivate_user))
        .route("/api/users/{id}/reset", post(users::reset_user))
        .route("/api/users/{id}/remove", post(users::remove_user))
        .route(
            "/api/activation/{token}",
            get(users::activation_get).post(users::activation_post),
        )
        .merge(SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", ApiDoc::openapi()))
        .layer(cors_layer(&state.cors_origins))
        .layer(axum::middleware::from_fn_with_state(
            state.clone(),
            crate::logging::log_errors,
        ))
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::ApiDoc;
    use utoipa::OpenApi;

    /// Committed OpenAPI snapshot, consumed by the client type codegen (docs/011,
    /// `client/scripts/gen-api.mjs`). After changing utoipa annotations, refresh it with
    /// `UPDATE_OPENAPI=1 cargo test openapi_snapshot` (or `make api-contract`); without
    /// the env var the test fails when the committed file is stale. No DB needed.
    #[test]
    fn openapi_snapshot() {
        let actual = format!(
            "{}\n",
            serde_json::to_string_pretty(&ApiDoc::openapi()).unwrap()
        );
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/openapi.json");
        if std::env::var_os("UPDATE_OPENAPI").is_some() {
            std::fs::write(path, &actual).unwrap();
            return;
        }
        let expected = std::fs::read_to_string(path)
            .expect("api/openapi.json missing — run UPDATE_OPENAPI=1 cargo test openapi_snapshot");
        assert_eq!(
            expected, actual,
            "api/openapi.json is stale — run UPDATE_OPENAPI=1 cargo test openapi_snapshot"
        );
    }
}
