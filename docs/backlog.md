# Backlog — recorded future considerations

Not scheduled; each item becomes its own task (propose → review → implement) and, where
architectural, gets an ADR in `docs/adr/`. Recorded during bootstrap Phase 2.

- **ApiError type + verbose errors**: replace bare `StatusCode` rejections and the
  plain-text `(StatusCode, String)` error bodies with an `ApiError: IntoResponse`
  (status + structured JSON message), so clients get machine-readable errors.
  Architectural — ADR recommended before implementing.
- **Logging / tracing**: add `tracing` + `tracing-subscriber` (env-filter); instrument
  handlers and log mapped DB errors (today a 500 carries no log line). systemd already
  captures stdout/stderr into the journal on the test server.
- **Submit ordering** (`api/src/documents.rs::document_submit`): the DB tx commits before
  files are written; on filesystem failure the rows are orphaned. Needs an ADR
  (compensating delete vs write-first vs outbox).
- **CORS**: `CorsLayer::permissive()` in `api/src/app.rs::build_app` — tighten to known
  origins before prod.
- **Role model**: admin / chairman / author-leader was designed (deleted
  `model_definition.rs`) but never enforced; `AuthUser` in `api/src/auth.rs` carries only
  `id`.
- **Per-feature docs**: migrate `docs/001-api-main/` content into per-feature
  `docs/NNN-feature/` docs as the modules stabilize.

## Client

- **Rewrite into the existing Angular client**: the current vite + Alpine.js client
  (`client/`, see `docs/003-client/responsibility-map.md`) is transitional — it will be
  absorbed into the existing Angular client and Alpine removed once the refactor is
  complete; page count will grow (administration and more features). Decision (user,
  2026-12-26): **no ADR required** for the framework switch — justification is the
  upcoming Angular integration, not this repo. Status: the pure logic (filename
  regex/parsing, validation, name generation, timeline bucketing, date formatting)
  has been extracted from `client/src/main.js` into `client/src/pure.js` and is guarded
  by vitest characterization tests in `client/test/pure.test.js` (the
  `documents`/`documents_round` duplication is unified there via a `withCategory` flag).
  When picked up: port `pure.js` against those tests first, then migrate pages one by one
  against the unchanged API contract. Dropping the unused `htmx.org` dependency only
  makes sense if the Alpine client lives longer than expected — skip unless that changes.
