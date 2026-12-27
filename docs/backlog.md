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
  upcoming Angular integration, not this repo. Status (2026-12-26): `client/` is now an
  Angular 22 workspace (`src/`); the Alpine app lives in `client/legacy/` and still builds
  to `client/dist` (deploy unchanged). The pure logic was extracted to
  `legacy/src/pure.js` with vitest tests (`client/test/pure.test.js`) and is being ported
  to `src/app/core/pure.ts` + `pure.spec.ts` — DONE (37/37 specs pass alongside the 37
  legacy ones). API service layer DONE: `src/app/core/api.service.ts` (typed
  `HttpClient` wrappers for all /api routes; wire types in `api.models.ts`, pure
  multipart/error helpers in `api-wire.ts` + `api-wire.spec.ts`, 80/80 specs green;
  `ng serve` proxies `/api` via `client/proxy.conf.json`). Pages ported one by one as
  routed components against the unchanged API contract: terminovnik DONE
  (`src/app/terminovnik/`), podklady DONE (`src/app/podklady/`, routes
  `/podklady/:pos/:round(/:category)`), timeline DONE (`src/app/timeline/`, route
  `/timeline`); next: documents (`/documents/:pos/:round(/:category)` — the big one:
  file staging, filename validation, grouped submit, delete, round-info edit, auth bar).
  At cutover: nginx serves the Angular bundle with an SPA fallback, `legacy/` and the
  alpinejs/htmx deps are deleted. (htmx was never used — no `hx-*` anywhere.)
