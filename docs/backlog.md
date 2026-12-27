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

- Rewrite + cutover DONE (2026-12-27): `client/` is the Angular 22 app
  (`npm run build` → `client/dist-ng/browser`, served by nginx with an SPA fallback);
  the vite + Alpine.js app (`client/legacy/`), its vitest dir (`client/test/`) and the
  alpinejs/htmx deps were removed. See `docs/003-client/responsibility-map.md`.
