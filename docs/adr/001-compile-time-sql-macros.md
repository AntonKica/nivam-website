# ADR-001: Compile-time-checked SQL macros (`query!` / `query_as!`)

- Status: accepted
- Context: the original `api/src/main.rs` used runtime-checked `sqlx::query`/`query_as`
  only (sqlx `macros` feature off) so the binary built without a live `DATABASE_URL`.
  That was a description of the initial state, not a permanent decision. Runtime queries
  surface SQL errors only when the route is hit; the Phase 1 characterization tests now
  cover the routes, and we want schema/type errors caught at build time instead.
- Decision: use `sqlx::query!` / `sqlx::query_as!` / `query_scalar!` macros for all static
  SQL. Runtime `sqlx::query` remains only where SQL is dynamic — the whitelisted table-name
  interpolations in `enum_lookup` and `code_exists` (table names cannot be bind parameters).
- Build strategy: commit the `.sqlx/` offline cache (`cargo sqlx prepare` after changing
  migrations or queries; `SQLX_OFFLINE=true` or absence of `DATABASE_URL` makes sqlx use
  it). This keeps `cargo build` / `cargo test` working without a live database. On the
  test server `DATABASE_URL` is present in `/etc/nivam/api-test.env`, so release builds
  there can also check against the real schema. Whenever migrations change, re-run
  `cargo sqlx prepare` and commit the updated `.sqlx/` in the same commit.
- Cargo: the sqlx `macros` feature moves from `[dev-dependencies]` to `[dependencies]`;
  the dev-only copy can then be dropped (`migrate` stays dev-only, needed by
  `#[sqlx::test]`). Release builds embed the checked queries — no DB needed at compile
  time when `.sqlx/` is present.
- Consequences:
  - + SQL/schema errors caught at compile time; query result types inferred
  - − every query/migration change requires `cargo sqlx prepare` (add to the docs-sync
    checklist for schema changes)
  - − `.sqlx/` must stay in sync with `api/migrations/` (CI-style check possible later)
  - `#[sqlx::test]` still creates fresh DBs at runtime; macros expand at compile time from
    `.sqlx/`, so tests build offline
