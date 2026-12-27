# ADR-003: `ApiError` — structured JSON error bodies; plain payloads on success

- Status: proposed (2026-12-27)
- Context: handlers today return bare `StatusCode` (empty body) or, only in
  `api/src/documents.rs::document_submit`, plain-text `(StatusCode, String)` bodies.
  The Angular client formats errors as `status + ' ' + body`
  (`client/src/app/core/api-wire.ts::apiErrorMessage`) and has no machine-readable
  error key. Backlog item 1; the i18n direction needs stable error codes, not prose.
- Decision:
  - **Success responses are never enveloped.** The body is the payload itself
    (resource, list, or small status object); the HTTP status carries the semantics:
    `200 OK` for reads / login / logout / me / round-info update / document delete,
    `201 Created` for `POST /api/document/{pos}/{round}/{cat}/submit` (the only
    resource-creating route).
  - **Error responses always carry a JSON body** `{"code": "...", "message": "..."}`:
    - `code` — stable snake_case machine key, one per status class; never renamed once
      shipped. The client's i18n catalog keys off it (with `message` as fallback).
    - `message` — human-readable fallback (English technical text; may change).
  - New module `api/src/error.rs`: `ApiError { status, code, message }` plus serde
    `ErrorBody`, `impl IntoResponse` → `(status, Json(ErrorBody))`, one constructor per
    class, and `From<sqlx::Error>` → 500. All handlers return `Result<T, ApiError>`;
    the `AuthUser` extractor rejects with `ApiError::unauthorized()`. No bare
    `StatusCode` returns remain in handlers.
  - Error code registry:

    | status | code | raised for |
    |---|---|---|
    | 400 | `bad_request` | malformed multipart / request body |
    | 401 | `unauthorized` | missing, invalid or expired session cookie; wrong username/password |
    | 404 | `not_found` | unknown pos / round / category / enum schema / document / round-info row (the `message` names the cause) |
    | 409 | `conflict` | filename duplicate — DB unique violation or duplicate within one submit batch |
    | 422 | `validation_failed` | invalid `document_part` / `document_type` / extension, batch validation failures |
    | 500 | `internal_error` | DB / argon2 / filesystem failures — `message` is generic (`"internal error"`), the real error goes to the logs (backlog item 2, tracing) |
    | 503 | `service_unavailable` | `/api/health` when the DB is down |

  - 500 bodies no longer leak sqlx error strings to the client.
  - utoipa: `ErrorBody` registered as a component; every `#[utoipa::path]` lists its
    error responses with `body = ErrorBody`; submit documents `201`.
- Rationale: the HTTP status is already the success/error channel — `HttpClient`,
  nginx, caches and monitoring all key off it. Alternatives rejected in review:
  returning 200 with an error payload, and a universal `{code, message, data}`
  envelope on every response (duplicates the status, forces every success read to
  unwrap `data`). One code per status class keeps the client translation catalog
  small; the specific cause stays in `message`. `201` for submit is the only
  success-status change — the client treats any 2xx as success.
- Consequences:
  - `api/src/tests.rs`: error assertions now check `json["code"]`; add a shape test for
    `ErrorBody`; the "error responses are plain-text" comment goes away.
  - Client follow-up commit: `apiErrorMessage` reads `err.error.message` from the JSON
    body instead of raw text; success wire types unchanged.
  - 500 responses become generic — clients stop seeing sqlx internals (intended;
    the detail moves to server logs once tracing lands).
