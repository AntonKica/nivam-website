# Dependency map: `api/Cargo.toml`

All dependencies of the `nivam-api` crate (edition 2021). No dev-dependencies; exact versions
are pinned in `api/Cargo.lock`. Line references point to the pre-split `api/src/main.rs`
(see the SUPERSEDED banner in `responsibility-map.md`; module layout in ADR-002).

## Direct dependencies

| Crate | Version / features | Where used | Rationale |
|---|---|---|---|
| `axum` | 0.8, `multipart` | Router + all handlers (`main` L1179-1191); `Multipart` extractor in `document_submit` L595 | Core web framework. `multipart` is required only for the grouped document upload endpoint. |
| `axum-extra` | 0.10, `cookie`, `cookie-signed` | `SignedCookieJar` in `login` L943, `logout` L988, `AuthUser` L992 | Signed session cookie (`nivam_session`) without hand-rolling HMAC signing. |
| `argon2` | 0.5 | `login` L943 (verify), `api/examples/hash_password.rs` | Password hashing/verification; PHC strings stored in `app_user.password_hash`. |
| `tokio` | 1, `macros`, `rt-multi-thread`, `fs` | `#[tokio::main]` L1164, `TcpListener` L1197, `tokio::fs::write`/`create_dir_all` in `document_submit` | Async runtime; `fs` feature for async document writes to `DOCUMENT_DIR`. |
| `sqlx` | 0.8, `runtime-tokio`, `postgres`, `chrono` | `PgPool` + every query in the file | Postgres access. Deliberately **without** the `macros` feature: all queries use runtime-checked `query`/`query_as`, so no compile-time `DATABASE_URL` / `sqlx prepare` step is needed. `chrono` feature maps `date`/`timestamp` to `NaiveDate`/`NaiveDateTime`. |
| `serde` | 1, `derive` | All request/response structs (L35-179, L66-1160) | (De)serialization derive. |
| `serde_json` | 1 | `metadata` multipart field parsing in `document_submit` L641; `col_to_json` L486; `Value` in `enum_lookup` | JSON body handling + generic serialization of dynamic enum rows. |
| `chrono` | 0.4, `unstable-locales`, `serde` | `NaiveDate`/`NaiveDateTime`/`Utc`/`Local` throughout; sk-SK locale in `fmt_ts` L26 | Date/time math and display. `unstable-locales` is required for `format_localized(..., Locale::sk_SK)`. |
| `chrono-tz` | 0.10 | `fmt_ts` L26 — `chrono_tz::Europe::Bratislava` | UTC → Europe/Bratislava (CET/CEST) conversion for timestamp display. |
| `tower-http` | 0.6, `cors` | `cors_layer` in `api/src/app.rs::build_app` | CORS restricted to the `CORS_ALLOWED_ORIGINS` env list (default: no cross-origin access; the client is same-origin via dev proxy / nginx). Backlog item 4. |
| `tracing` | 0.1 | `warn!`/`error!`/`info!` in `api/src/logging.rs`, `api/src/error.rs`, `api/src/auth.rs`, `api/src/documents.rs`, `api/src/main.rs` | Structured logging; 4xx/5xx request logging middleware + detailed DB/fs/auth-failure logs (backlog item 2). |
| `tracing-subscriber` | 0.3, `env-filter` | `logging::init_subscriber` in `api/src/logging.rs` | fmt subscriber; level via `RUST_LOG` (default `info`); systemd journal captures stdout/stderr. |
| `utoipa` | 5, `axum_extras` | `#[utoipa::path]` on every handler; `#[derive(OpenApi)]` `ApiDoc` L1162 | Generates the OpenAPI spec from code annotations. |
| `utoipa-swagger-ui` | 9, `axum` | `SwaggerUi::new("/swagger-ui").url("/api-docs/openapi.json", ...)` L1193 | Serves the generated spec as interactive Swagger UI. |

## Notes

- **No compile-time DB checks**: sqlx is used in runtime mode only (`query`, `query_as`,
  `query_scalar`), so building the API does not require a live database or `DATABASE_URL` at
  compile time. Migrations run separately via `sqlx migrate` (see `Makefile` `db-migrate`).
- **Transitive heavy deps** come from these: `libsqlite3-sys` (via sqlx build), `argon2`'s
  `password-hash`, tokio's full runtime.
- **Client** (`client/package.json`) is an Angular 22 workspace with prettier + vitest dev
  tooling; the previous vite + alpinejs + htmx app was removed at cutover (2026-12-27).
