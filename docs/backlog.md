# Backlog — recorded future considerations

Not scheduled; each item becomes its own task (propose → review → implement) and, where
architectural, gets an ADR in `docs/adr/`. Recorded during bootstrap Phase 2.

- **ApiError type + verbose errors**: replace bare `StatusCode` rejections and the
  plain-text `(StatusCode, String)` error bodies with an `ApiError: IntoResponse`
  (status + structured JSON message), so clients get machine-readable errors.
  Architectural — ADR recommended before implementing.
  Status (2026-12-27): DONE — ADR-003 accepted and implemented (`api/src/error.rs`
  `ApiError` + `ApiJson`; submit returns 201; tests assert `code`); the client
  `apiErrorMessage` reads the JSON `message`.
- **i18n (client-side resolution)**: localized text is resolved in the Angular client
  (message catalog keyed by locale, Slovak default); the server stays locale-neutral —
  error `code`s instead of prose (ADR-003), ISO dates instead of sk-SK-formatted
  strings (later), enum `name`s remain Slovak data (locale columns in the enum tables
  only if a second language is actually needed). ADR when implemented.
- **Logging / tracing**: add `tracing` + `tracing-subscriber` (env-filter); instrument
  handlers and log mapped DB errors (today a 500 carries no log line). systemd already
  captures stdout/stderr into the journal on the test server.
  Status (2026-12-27): DONE — `tracing` + `tracing-subscriber` (env-filter, `RUST_LOG`,
  default `info`) initialized in `api/src/logging.rs::init_subscriber` (called from
  `api/src/main.rs`); middleware `logging::log_errors` (layered in `api/src/app.rs`)
  logs every 4xx (`warn!`) / 5xx (`error!`) with method, path, status, `user_id` when
  the session cookie is valid (via `auth::user_id_from_parts`), and the ADR-003 error
  body — 2xx is not logged. `From<sqlx::Error>` in `api/src/error.rs` logs the full
  Postgres error (sqlstate, message, detail, hint, schema, table, column,
  constraint) while the client still gets the generic 500 body. Filesystem failures in
  `api/src/documents.rs::document_submit` log the affected `path` + io error. Failed
  logins in `api/src/auth.rs::login` log the attempted username (never the password).
- **Submit ordering** (`api/src/documents.rs::document_submit`): the DB tx used to commit
  before files were written; on filesystem failure the rows were orphaned (and the unique
  constraint then 409-blocked retries).
  Status (2026-12-27): DONE — no ADR (oversight from initial development, not an
  architectural choice). Files are now written after the inserts but BEFORE
  `tx.commit()`; on fs-write or commit failure the tx rolls back and the files written
  so far are removed (`remove_written`), so a committed row always has its file and a
  rolled-back tx leaves no orphan files. The unique constraint serializes concurrent
  duplicate submits (the loser 409s before writing any file).
- **Concurrent file writes / fs lock** (future feature): concurrent submits to the same
  `{pos}/{round}/{cat}` directory (and submit-vs-delete races) are guarded only by the DB
  unique constraint — there is no filesystem lock. Consider: lock the parent directory,
  copy current files to a temporary location, write the updates, swap back on success
  (restore originals on failure), then remove the lock. For now the write-before-commit
  order keeps disk and DB consistent; a crash mid-batch can leave orphan files, which a
  retry overwrites (the row was never committed).
- **CORS**: `CorsLayer::permissive()` in `api/src/app.rs::build_app` — tighten to known
  origins before prod.
  Status (2026-12-27): DONE — `build_app` now builds the `CorsLayer` from
  `AppState.cors_origins` (parsed from the `CORS_ALLOWED_ORIGINS` env var, comma-separated,
  default empty = no cross-origin access; wildcard entries are refused with a warning).
  Methods limited to GET/POST/DELETE, headers to `Content-Type`, credentials only for the
  explicit origin list (never wildcard). The client is same-origin anyway (dev proxy in
  `client/proxy.conf.json`, nginx in prod/test); test server sets
  `CORS_ALLOWED_ORIGINS=https://test.nivam-ulohy.online`, prod `https://nivam-ulohy.online`.
- **Role model**: admin / chairman / author-leader was designed (deleted
  `model_definition.rs`) but never enforced; `AuthUser` in `api/src/auth.rs` carries only
  `id`.
- **Per-feature docs**: migrate `docs/001-api-main/` content into per-feature
  `docs/NNN-feature/` docs as the modules stabilize.
  Status (2026-12-27): DONE — `docs/001-api-main/` was removed outright: it mapped the
  pre-split single-file `api/src/main.rs` (superseded by ADR-002) and its line references no
  longer exist. The living content (route inventory, crate rationale) was folded into
  `docs/architecture.md` §1/§2; `docs/002-api-tests/` and `docs/003-client/` keep their
  numbering. Per-feature API docs can be added later under `docs/NNN-feature/` as modules
  stabilize.

## Client

- Rewrite + cutover DONE (2026-12-27): `client/` is the Angular 22 app
  (`npm run build` → `client/dist-ng/browser`, served by nginx with an SPA fallback);
  the vite + Alpine.js app (`client/legacy/`), its vitest dir (`client/test/`) and the
  alpinejs/htmx deps were removed. See `docs/003-client/responsibility-map.md`.
