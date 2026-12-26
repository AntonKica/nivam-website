# ADR-002: Split `api/src/main.rs` into a lib crate with per-concern modules + thin binary

- Status: accepted
- Context: Phase 0 (`docs/001-api-main/responsibility-map.md`) mapped `api/src/main.rs`
  (~1350 lines) as 13 concerns in one file. Phase 1 characterization tests
  (`api/src/tests.rs`) now guard current behavior, so the file can be restructured safely.
- Decision: convert the crate to a lib + thin binary layout:

  ```
  api/src/
  ├── main.rs        thin binary: env vars -> PgPool -> nivam_api::app::build_app -> axum::serve
  ├── lib.rs         pub mod declarations + #[cfg(test)] mod tests
  ├── app.rs         AppState, FromRef<AppState> for Key, build_app(), ApiDoc, health
  ├── auth.rs        session cookie, login/logout/me, AuthUser extractor
  ├── util.rs        fmt_date/fmt_ts, capitalize, school_year_yy, document_name, valid_ext, col_to_json
  ├── terminovnik.rs calendar grid (also owns shared row structs Pos/Prc/Submission)
  ├── podklady.rs    per-round/category submission status page data
  ├── enums.rs       enum_lookup + code_exists (whitelisted dynamic table names, ADR-001)
  ├── documents.rs   document submit/list/delete + prc_exists
  ├── round_info.rs  round-info get/update/list
  └── timeline.rs    timeline entries
  ```

  Package name `nivam-api` gives the lib crate name `nivam_api`; the binary stays
  `nivam-api` and only wires env/pool/listener.
- Rationale: lib target keeps `#[cfg(test)] mod tests` in-crate (drives the router
  in-process via `build_app()` + `tower::ServiceExt::oneshot`) and leaves room for
  integration tests later; per-concern modules match the responsibility map 1:1, and
  utoipa `paths(...)`/`components(...)` accept qualified `crate::module::Item` paths.
- Consequences:
  - + each concern gets its own file; handlers move verbatim first (behavior unchanged,
    characterization tests stay green), SQL macro conversion (ADR-001) happens per module
    afterwards, each with `.sqlx` regenerated in the same commit
  - + `main.rs` shrinks to env parsing + serve (~35 lines)
  - − the verbatim move is a single commit: intermediate commits that declare
    `mod foo;` without `foo.rs` would not build, and every commit must build (AGENTS.md §7)
  - `api/src/tests.rs` switches from `use super::*` to explicit `crate::…` imports
