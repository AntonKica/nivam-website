# Architecture

Nivam website: management of POS (predmetová olympiáda) competitions — rounds, categories,
document submissions, timelines. Two deployable pieces: a Rust API binary and a static client.

## 1. Purpose & actors

- **Public (no login)**: health, terminovník calendar grid, podklady detail, timeline, enum
  lookups, document listing, round-info reads.
- **Authenticated (signed session cookie)**: login/logout, `/api/me`, and the write routes —
  role-gated per ADR-004 (`docs/004-roles/`): document submit/delete need admin ∨
  chairman(pos) ∨ author-leader(pos, cat); round-info update is admin-only. 401 without a
  valid session, 403 `forbidden` when the role is insufficient.

Routes (all under `/api` unless noted; handlers in the named `api/src/` module; errors are
ADR-003 `{"code","message"}` bodies, success is a plain payload — 201 only for submit):

| Method | Path | Handler | Auth |
|---|---|---|---|
| GET | `/api/health` | `app.rs::health` | no |
| POST | `/api/login` | `auth.rs::login` | no |
| POST | `/api/logout` | `auth.rs::logout` | no |
| GET | `/api/me` | `auth.rs::me` (roles carry `categories` docs/009; + `id` and `contact` docs/010) | yes |
| PUT | `/api/me` | `auth.rs::update_me` (docs/010: own username + pii_contact, one tx; 409 taken username, 422 invalid; sessions stay valid) | yes |
| POST | `/api/me/password` | `auth.rs::change_password` (docs/009: old password + confirmation → 204, all sessions invalidated) | yes |
| GET | `/api/terminovnik` | `terminovnik.rs::terminovnik` | no |
| GET | `/api/podklady/{pos_code}/{pos_round}/{pos_category}` | `podklady.rs::podklady` | no |
| GET | `/api/enum/{schema}` | `enums.rs::enum_lookup` | no |
| GET | `/api/document/{pos_code}/{pos_round}/{pos_category}` | `documents.rs::document_list` | no |
| POST | `/api/document/{pos_code}/{pos_round}/{pos_category}/submit` | `documents.rs::document_submit` (100 MiB) | yes — role: admin/chairman/leader (403) |
| DELETE | `/api/document/{pos_code}/{pos_round}/{pos_category}` | `documents.rs::document_delete` | yes — role: admin/chairman/leader (403) |
| GET | `/api/round-info/{pos_code}` | `round_info.rs::round_info_list` | no |
| GET | `/api/round-info/{pos_code}/{round_code}/{category_code}` | `round_info.rs::round_info_get` | no |
| POST | `/api/round-info/{pos_code}/{round_code}/{category_code}` | `round_info.rs::round_info_update` | yes — admin only (403) |
| GET | `/api/timeline` | `timeline.rs::timeline` | no |
| GET | `/api/users` | `users.rs::list_users` (rows carry read-only `contact`, docs/010) | yes — admin only (403) |
| GET | `/api/users/{id}` | `users.rs::get_user` (docs/010: read-only profile for `/account/{id}`) | yes — admin **or** the user themself (403) |
| POST | `/api/users` | `users.rs::create_users` (docs/008 + docs/010: bulk list of `{username, contact?}` → 201 list with activation tokens + contact, single tx, per-row 422 `errors`) | yes — admin only (403) |
| PUT | `/api/role-mapping` | `users.rs::update_role_mapping` (docs/008: only writer of pos-scoped roles; whole-mapping replace of ALL poses, single tx) | yes — admin only (403) |
| POST | `/api/users/{id}/activation-token` · `disable` · `reactivate` · `reset` · `remove` | `users.rs::*` state actions | yes — admin only (403) |
| GET | `/api/activation/{token}` | `users.rs::activation_get` | no |
| POST | `/api/activation/{token}` | `users.rs::activation_post` (sets password, state `active`) | no |
| GET | `/swagger-ui`, `/api-docs/openapi.json` | Swagger UI (`app.rs::ApiDoc`) | no |

## 2. Components

| Component | Tech | Role |
|---|---|---|
| `api/` | axum 0.8 lib+bin (ADR-002), sqlx compile-time-checked SQL (ADR-001), utoipa + Swagger UI | REST API on `API_BIND` (default `127.0.0.1:3000`) |
| `client/` | Angular 22 app (`src/`) → `client/dist-ng/browser`; wire types generated from `api/openapi.json` via `@hey-api/openapi-ts` (docs/011, ADR-005) | SPA served by nginx |
| PostgreSQL | localhost only | all relational data (`docs/schema.md`) |
| `DOCUMENT_DIR` | filesystem, e.g. `/srv/nivam/data/test` | uploaded competition documents, layout `{pos}/{round}/{category}/{filename}` |
| nginx | reverse proxy + static root + TLS (certbot) | see `docs/setup-test-server.md` |
| systemd | `nivam-api-test.service` (and a separate prod unit) | runs the API binary |

Module layout: `api/src/main.rs` (thin binary) + `lib.rs` + per-concern modules (`app`, `auth`,
`logging`, `error`, `util`, `enums`, `terminovnik`, `podklady`, `documents`, `round_info`,
`timeline`, `users`) — ADR-002.

Direct crates of `nivam-api` (`api/Cargo.toml`; exact versions in `api/Cargo.lock`):

| Crate | Version / features | Role |
|---|---|---|
| `axum` | 0.8, `multipart` | router + handlers (`app.rs`); `Multipart` in `documents.rs::document_submit` |
| `axum-extra` | 0.10, `cookie`, `cookie-signed` | signed session cookie (`auth.rs`) |
| `tower-http` | 0.6, `cors` | `cors_layer` in `app.rs::build_app` (backlog item 4) |
| `sqlx` | 0.8, `runtime-tokio`, `postgres`, `chrono`, `macros` | all SQL: compile-time `query!` macros (ADR-001, `api/.sqlx/` offline cache); runtime `query` only for whitelisted dynamic tables (`enums.rs::code_exists`) |
| `argon2` | 0.5 | password verify (`auth.rs::login`) + hashing on activation (`users.rs::activation_post`) |
| `tokio` | 1, `macros`, `rt-multi-thread`, `fs` | async runtime; async fs writes (`documents.rs`) |
| `serde` / `serde_json` | 1, `derive` / 1 | (de)serialization; multipart metadata parsing |
| `chrono` + `chrono-tz` | 0.4 (`unstable-locales`, `serde`) + 0.10 | date/time math + Europe/Bratislava display (`util.rs`) |
| `tracing` + `tracing-subscriber` | 0.1 + 0.3 (`env-filter`) | logging (`logging.rs`, backlog item 2) |
| `utoipa` + `utoipa-swagger-ui` | 5 (`axum_extras`, `chrono`) + 9 (`axum`) | OpenAPI annotations + Swagger UI (`app.rs::ApiDoc`); committed snapshot `api/openapi.json` guarded by the `openapi_snapshot` test (docs/011) |

dev-dependencies (`sqlx` `migrate` for `#[sqlx::test]`, `tower` `util` for `oneshot`,
`tempfile`) are excluded from release builds.

## 3. Request flow

**Production/test:**

```
browser ──https──> nginx :443 (root=/srv/nivam/build/client, client_max_body_size 100m)
                    │  location /api/ → proxy_pass http://127.0.0.1:3000 (prod: 3001)
                    ▼
              nivam-api (systemd) ──> PostgreSQL (localhost)
                              └────> DOCUMENT_DIR (file writes on submit)
```

nginx SPA fallback: `try_files $uri $uri/ /index.html` — real assets are served as-is,
every other path loads the Angular bundle and the router takes over. Dotfiles denied.

**Local dev:** `make client` (`ng serve`, proxies `/api` → `http://127.0.0.1:3000` via
`client/proxy.conf.json`) + `make api` (binary on `API_BIND`).

## 4. Auth flow

`POST /api/login` {username, password} → argon2 verify against `app_user.password_hash` →
signed cookie `nivam_session` = `{user_id}:{exp}:{password_fingerprint}`, 7-day TTL, HttpOnly,
SameSite=Lax, signed with `SESSION_SECRET`. The fingerprint is the trailing 12 chars of the
argon2-encoded hash (the hash itself; the leading `$argon2id$v=…` prefix is constant across
hashes) — `resolve_app_user` recomputes it from the current `password_hash`, so a password
change (`POST /api/me/password`, docs/009) instantly invalidates ALL existing sessions while
staying stateless (no session table; old 2-part cookies are rejected → one re-login on deploy).
The `AppUser` extractor (`api/src/auth.rs`) parses + expiry-checks the
cookie on protected routes (401 otherwise) and resolves the full user — `app_user` row +
`app_user_role` (+ `app_user_role_category`) — on every authenticated request (ADR-004), so
grants/revocations apply immediately. Only `state = 'active'` users may log in or hold a
session (docs/007-user-mgmt: `login` and `resolve_app_user` 401 anything else, no state leak).
`GET /api/me` returns `id`, username + `type` (creation context, `app_user.type`) + role
assignments with their led `categories` (docs/009 auth-bar display; the client admin guard
checks `administrator`) + `contact` (pii_contact, docs/010; loaded only in this handler, not in
`resolve_app_user`). `PUT /api/me` (docs/010) updates the own username + contact in one tx and
returns the updated body; a username change does NOT invalidate sessions (the cookie carries
user id + fingerprint, not the username). `POST /api/logout` clears the cookie. No server-side
session store. Write-route handlers guard via `require_admin()` / `is_admin()` /
`can_manage_documents(pos, cat)` → 403 `forbidden` when the role is insufficient; all GET
routes except `/api/me` are anonymous.

## 5. Document submit flow (multipart, auth, 100 MiB body limit)

1. Validate `pos_round_category` exists; load `pos.abbrev/volume` and
   `pos_category.category_code_document`.
2. Parse multipart: `files[]` + `metadata` (JSON array of {file_index, document_part,
   document_type, document_ext, is_hungarian}).
3. Per file: whitelist-validate part/type codes and ext; build filename
   `{abbrev}{volume}{round}{category}{part?}{type}{yy}{m?}.{ext}` (`yy` = school-year suffix);
   reject in-batch duplicates (409).
4. DB transaction: insert rows (unique violation → 409, tx rolls back before any file is
   written), upsert `round_category_submission_info` (received_on = today on first insert).
5. **Before commit**: create `{DOCUMENT_DIR}/{pos}/{round}/{cat}/` and write the files, then
   `commit()`. If an fs write or the commit fails, the tx rolls back and the files written
   so far are removed — a committed row always has its file (backlog item 3). A crash
   before commit leaves at most orphan files, which a retry overwrites. Concurrent
   submits are serialized by the unique constraint; a real fs lock for same-directory
   writes is a future backlog item.

## 6. Environments

| | Local dev | Test server | Prod |
|---|---|---|---|
| Host | dev machine | `test.nivam-ulohy.online` | separate machine (`nivam-ulohy.online`) |
| API bind | `127.0.0.1:3000` (env `API_BIND`) | `127.0.0.1:3000` | `127.0.0.1:3001` |
| Config | env vars / Makefile defaults | `/etc/nivam/api-test.env` (mode 640, root:nivam-test) | separate env file |
| DB | `nivam_website_local` | `nivam_website_test` | separate database |
| `SESSION_SECRET` | insecure dev fallback (warns) | random 64 chars | **different** random value |
| Files | `../data/pos-documents` | `/srv/nivam/data/test` | separate dir |
| Deploy | `make api` | `deploy/deploy-test.sh` over SSH (see below) | separate service/env |

Test-server layout (`/srv/nivam`): `app` (git clone), `build/api` (`CARGO_TARGET_DIR`, release
binary + `.bak`), `build/client` (nginx web root), `data/test` (`DOCUMENT_DIR`), `backups`
(daily pg_dump + tar of DOCUMENT_DIR, monthly snapshot).

`deploy/deploy-test.sh` sequence: `git pull` → **stop** `nivam-api-test` (old binary never runs
against half-migrated schema; trap restarts it on failure) → `sqlx migrate run` (every deploy;
`--seed` flag for first deploy only) → keep previous binary as `.bak` → clean release build of api
+ client build → rsync `client/dist-ng/browser` → restart → health checks (`systemctl is-active`,
`curl 127.0.0.1:3000/api/health`, `curl https://test.nivam-ulohy.online/api/health`).
Rollback: restore `.bak` binary + restart, or `git checkout <prev-sha>` + rerun.
Provisioning details: `docs/setup-test-server.md`.

## 7. Cross-cutting conventions

- **Time**: DB timestamps UTC (`now() at time zone 'UTC'`); API displays Europe/Bratislava,
  sk-SK locale; dates `D.M.YYYY`; `/api/timeline` returns ISO `%Y-%m-%d`.
- **Filenames**: `{abbrev}{volume}{round}{category}{part?}{type}{yy}{m?}.{ext}` — `m` suffix =
  Hungarian translation; `yy` = two-digit school-year (Sep–Dec belongs to ending year).
- **CORS** (backlog item 4, done): origins come from `CORS_ALLOWED_ORIGINS` (comma-separated,
  default empty = no cross-origin access; wildcards refused). Methods GET/POST/DELETE,
  header `Content-Type`, credentials only for explicit origins — `cors_layer` in
  `api/src/app.rs::build_app`. The client is same-origin via the dev proxy / nginx.
- **Body limit**: 100 MiB only on the submit route (nginx `client_max_body_size 100m` matches).
- **Error handling** (ADR-003): success responses are plain payloads (`200`; `201` for
  document submit); every error response is JSON `{"code","message"}` via `ApiError`
  (`api/src/error.rs`) — codes `bad_request` / `unauthorized` / `forbidden` (ADR-004: role
  insufficient) / `not_found` / `conflict` /
  `validation_failed` / `internal_error` / `service_unavailable`. No `unwrap()` in HTTP
  handlers. 500 bodies are generic (no sqlx internals leaked); the detail goes to server
  logs.
- **Logging** (backlog item 2, done): `tracing` + `tracing-subscriber` with `RUST_LOG`
  env filter (default `info`), initialized in `api/src/logging.rs::init_subscriber`;
  systemd captures stdout/stderr into the journal. The `logging::log_errors` middleware
  (layered in `api/src/app.rs::build_app`) logs every 4xx/5xx with method, path, status,
  `user_id` when the session cookie is valid, and the error body; 2xx is not logged.
  `From<sqlx::Error>` (`api/src/error.rs`) logs the full Postgres error (sqlstate,
  constraint, table, column, ...); filesystem errors in `api/src/documents.rs` log the
  affected path; failed logins (`api/src/auth.rs::login`) log the attempted username,
  never the password.

## 8. Testing

- Characterization tests live in `api/src/tests.rs` (in-crate, so they can drive `build_app`
  in-process via `tower::ServiceExt::oneshot` — no subprocess needed).
- DB isolation: `#[sqlx::test(migrations = "./migrations")]` gives each test a fresh,
  migrated database (requires `DATABASE_URL` at test time and a CREATEDB user —
  `make db-create-test`). Fixtures are seeded programmatically in Rust; CSV seeds are not
  used as test fixtures.
- Run: `make test-api` (or `cd api && DATABASE_URL=... cargo test`).
- dev-dependencies (`sqlx` `migrate` for `#[sqlx::test]`, `tower/util`, `tempfile`) are
  excluded from release builds; all SQL uses compile-time `query!` macros (ADR-001) with
  the committed `api/.sqlx/` offline cache.
- Details: `docs/002-api-tests/test-harness.md`.

## 9. Feature docs

- `docs/002-api-tests/` — test harness.
- `docs/003-client/` — client responsibility map (Angular app: core layer, routed
  pages, nginx SPA fallback).
- `docs/004-roles/` — role model & route permission matrix.
- `docs/005-build-identification/` — build id (`git describe` + UTC `YYYYMMDDHHMM`) in
  the API (`/api/health` via `api/build.rs`) and client (generated `version.ts`, footer).
- `docs/007-user-mgmt/` — administrator-managed user lifecycle: `app_user.state` +
  `app_user.type` (creation context; `admin` seed-only) + single-use activation tokens
  (migration 0005), admin-only `/api/users*` routes (bulk POST create takes a list of
  `{username}`, roles via whole-mapping `PUT /api/role-mapping`, competition_official-only
  targets), anonymous `/api/activation/{token}`, admin client pages under `/admin/...`.
- `docs/008-csv-import/` — CSV import (client-parsed, RFC 4180 dialect in
  `client/src/app/core/pure.ts`): bulk `POST /api/users` (list + per-row 422 `errors`,
  activation tokens in the 201), whole-mapping `PUT /api/role-mapping`, admin UI with
  preview/validation, per-row error mapping and template downloads.
- `docs/009-ui-cleanup-login/` — UI cleanup + login page: global auth bar in the root shell
  (`core/auth-bar.*`, `app.html`), `/login` + `/logout` + `/account` routes, guards redirect
  to `/login?redirect=…`, breadcrumbs + uniform back links, `POST /api/me/password` with
  session invalidation via the cookie password fingerprint, `/api/me` roles carry `categories`.
- `docs/010-user-contacts/` — `pii_contact` PII table (migration 0006), self-service username +
  contact edit on `/account` (`PUT /api/me`), read-only profile `/account/{id}`
  (`GET /api/users/{id}`, admin or owner), contact columns in the 008 user CSV import,
  shared `core/me.store.ts` for the auth bar.
- `docs/adr/` — decision records (ADR-001 compile-time SQL, ADR-002 lib+bin split,
  ADR-003 ApiError, ADR-004 role model).
- `docs/001-api-main/` was removed (2026-12-27, backlog item 6): it mapped the pre-split
  single-file `api/src/main.rs` (superseded by ADR-002). Its living content — the route
  inventory and the crate rationale — now lives in §1 and §2 of this file. The `002`/`003`
  numbering was kept stable.
