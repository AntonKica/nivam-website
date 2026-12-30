use axum::{
    extract::{FromRequest, Request},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use serde::{de::DeserializeOwned, Serialize};

/// One per-row validation error of a bulk request (422 `validation_failed` bodies carry
/// an `errors` array of these, docs/008-csv-import).
#[derive(Debug, Clone, Serialize, utoipa::ToSchema)]
pub struct RowError {
    /// 1-based row number in the submitted list/file.
    pub row: usize,
    pub field: String,
    pub message: String,
}

/// JSON body of every error response (ADR-003): `{"code": "...", "message": "..."}`.
/// Bulk endpoints add `errors` (per-row detail) on 422 `validation_failed`.
#[derive(Debug, Serialize, utoipa::ToSchema)]
pub struct ErrorBody {
    /// Stable machine-readable key, one per status class; never renamed once shipped.
    pub code: String,
    /// Human-readable fallback text (English); clients may localize via `code` (i18n).
    pub message: String,
    /// Per-row errors of a rejected bulk request (422 only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub errors: Option<Vec<RowError>>,
}

/// Unified handler error (ADR-003): handlers return `Result<T, ApiError>` and the
/// `AppUser` extractor rejects with `ApiError`, so no bare `StatusCode` remains.
#[derive(Debug)]
pub struct ApiError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
    /// Per-row errors attached to 422 `validation_failed` responses.
    pub errors: Option<Vec<RowError>>,
}

impl ApiError {
    pub fn new(status: StatusCode, code: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            code,
            message: message.into(),
            errors: None,
        }
    }
    pub fn bad_request(message: impl Into<String>) -> Self {
        Self::new(StatusCode::BAD_REQUEST, "bad_request", message)
    }
    pub fn unauthorized() -> Self {
        Self::new(StatusCode::UNAUTHORIZED, "unauthorized", "unauthorized")
    }
    pub fn forbidden(message: impl Into<String>) -> Self {
        Self::new(StatusCode::FORBIDDEN, "forbidden", message)
    }
    pub fn not_found(message: impl Into<String>) -> Self {
        Self::new(StatusCode::NOT_FOUND, "not_found", message)
    }
    pub fn conflict(message: impl Into<String>) -> Self {
        Self::new(StatusCode::CONFLICT, "conflict", message)
    }
    pub fn validation_failed(message: impl Into<String>) -> Self {
        Self::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "validation_failed",
            message,
        )
    }
    /// 422 with a per-row `errors` array (bulk endpoints, docs/008-csv-import).
    pub fn validation_failed_rows(message: impl Into<String>, errors: Vec<RowError>) -> Self {
        let mut e = Self::validation_failed(message);
        e.errors = Some(errors);
        e
    }
    pub fn internal(message: impl Into<String>) -> Self {
        Self::new(StatusCode::INTERNAL_SERVER_ERROR, "internal_error", message)
    }
    pub fn service_unavailable() -> Self {
        Self::new(
            StatusCode::SERVICE_UNAVAILABLE,
            "service_unavailable",
            "service unavailable",
        )
    }
}

impl From<sqlx::Error> for ApiError {
    fn from(e: sqlx::Error) -> Self {
        log_sqlx_error(&e);
        // the client gets a generic message so sqlx internals are not leaked (ADR-003)
        ApiError::internal("internal error")
    }
}

/// Log the full sqlx error including the Postgres error detail (sqlstate, constraint,
/// table, column, ...) so 500s are diagnosable from the logs.
fn log_sqlx_error(e: &sqlx::Error) {
    if let Some(db) = e.as_database_error() {
        if let Some(pg) = db
            .as_error()
            .downcast_ref::<sqlx::postgres::PgDatabaseError>()
        {
            tracing::error!(
                error = %e,
                sqlstate = %pg.code(),
                db_message = %pg.message(),
                detail = ?pg.detail(),
                hint = ?pg.hint(),
                schema = ?pg.schema(),
                table = ?pg.table(),
                column = ?pg.column(),
                constraint = ?pg.constraint(),
                "database error"
            );
            return;
        }
        tracing::error!(
            error = %e,
            db_code = ?db.code(),
            db_message = %db.message(),
            constraint = ?db.constraint(),
            table = ?db.table(),
            "database error"
        );
    } else {
        tracing::error!(error = %e, "sqlx error");
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (
            self.status,
            Json(ErrorBody {
                code: self.code.to_string(),
                message: self.message,
                errors: self.errors,
            }),
        )
            .into_response()
    }
}

/// `Json<T>` extractor whose rejection is an `ApiError`, so malformed request bodies
/// also produce the uniform `{code, message}` body (ADR-003).
pub struct ApiJson<T>(pub T);

impl<S, T> FromRequest<S> for ApiJson<T>
where
    S: Send + Sync,
    T: DeserializeOwned,
{
    type Rejection = ApiError;

    async fn from_request(req: Request, state: &S) -> Result<Self, Self::Rejection> {
        match Json::<T>::from_request(req, state).await {
            Ok(Json(value)) => Ok(ApiJson(value)),
            Err(rej) => Err(if rej.status() == StatusCode::UNPROCESSABLE_ENTITY {
                ApiError::validation_failed(rej.body_text())
            } else {
                ApiError::bad_request(rej.body_text())
            }),
        }
    }
}
