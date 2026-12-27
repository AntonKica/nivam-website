# Test harness: `api/src/tests.rs`

Test harness for the API. Goals: guard current behavior so refactors stay safe, and
provide programmatic fixtures for new route tests (`make test-api`).

## Design

- Tests live **in-crate** (`api/src/tests.rs`, `#[cfg(test)] mod tests;` in `lib.rs`).
  The crate is a lib + thin binary (ADR-002): `src/main.rs` only wires env/pool/listener and
  calls `build_app(state: AppState) -> Router` from `src/app.rs`, which tests reuse.
- Requests are made in-process: `app.clone().oneshot(request)` (`tower::ServiceExt`), so no
  subprocess, no TCP port, no reqwest.
- **DB isolation via `#[sqlx::test(migrations = "./migrations")]`**: each test function
  receives a `PgPool` connected to a freshly created, migrated database (dropped afterwards).
  Under the hood sqlx connects to `DATABASE_URL`, runs `CREATE DATABASE <random>`, applies
  `api/migrations/`, and tears it down.

## Prerequisites

- `DATABASE_URL` must be set when running tests and point at a reachable Postgres.
- The `DATABASE_URL` user needs `CREATEDB` (one-time, as superuser):
  `make db-create-test` → `alter user nivam_website_user createdb`.
- Run: `make test-api` (repo root) or `cd api && DATABASE_URL=... cargo test`.

## Fixtures

`seed(&pool)` in `api/src/tests.rs` inserts a fixed, known state programmatically (never from
`enums/*.csv`):

- rounds `dk`, `sk`; document parts `''`, `tr`; document types `ul`, `ri`
- pos `mo` (Matematická olympiáda, abbrev `M`, volume 76), category `mo/A`
- prc rows: `mo/dk/A` (2026-12-01, not a deadline), `mo/sk/A` (2026-12-08 → 2026-12-09, `is_do`)
- submission info for `mo/dk/A` (received 2026-11-20)
- app user `admin` with argon2 hash of password `secret` (generated at runtime)

`test_app(pool)` builds the router with a `tempfile::TempDir` as `DOCUMENT_DIR` and a fixed
64-byte test `Key`, returning `(Router, TempDir)` so tests can assert on written files.

## Conventions for new tests

- One `#[sqlx::test(migrations = "./migrations")]` per test; call `seed(&pool).await` first.
- Assert CURRENT behavior exactly (status codes, JSON shapes, `D.M.YYYY` date format, ISO dates
  in `/api/timeline`, 401/404/409/422 semantics). If a test documents surprising behavior,
  comment it — that marks a candidate for a deliberate behavior change.
- Error responses are plain text (`(StatusCode, String)`), not JSON — the `call` helper wraps
  them as `Value::String`.
- Note: `document_submit` on an existing submission-info row only bumps `updated_on`
  (`received_on` stays); the insert branch (no row yet) sets `received_on` = today UTC.
  Both branches are covered by `document_submit_list_delete`.

## dev-dependencies

`api/Cargo.toml [dev-dependencies]`: `sqlx` (+`macros`, `migrate` — enables `#[sqlx::test]`
and `sqlx::migrate!`), `tower` (+`util` — `oneshot`), `tempfile`. Dev-deps are excluded from
`cargo build --release`. All SQL uses compile-time `query!` macros (ADR-001) with the
committed `api/.sqlx/` offline cache; runtime `query` is used only for the whitelisted
dynamic table names in `enums.rs::code_exists`. Crate rationale: `docs/architecture.md` §2.
