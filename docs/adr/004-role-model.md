# ADR-004: role model — hardcoded `Role` enum + join tables; role guards on write routes

- Status: accepted (2026-12-27)
- Context: `app_user` (migration 0003) has no roles; the `AuthUser` extractor
  (`api/src/auth.rs`) only proves a valid session, so any logged-in user can submit/delete
  documents and update round-info. Roles were designed earlier (deleted
  `model_definition.rs`) but never enforced. Required roles: administrator (global),
  pos chairman (scoped to one pos), author-collective leader (scoped to a pos + an
  explicit category list). `role` is a reserved word in PostgreSQL and must not be used as
  an identifier. Test-server users are managed by direct DB edits; an admin UI is a separate
  later feature (backlog).
- Decision:
  - **Hardcoded role enum in the API**, no lookup table: `Role::{Administrator, Chairman,
    AuthorLeader}` in `api/src/auth.rs`, serialized snake_case as `role_code` text. The DB
    enforces the same values with a CHECK constraint (a new role = code change + migration).
  - **Join tables** (migration `0004_add_app_user_roles`), not a column on `app_user`:
    - `app_user_role(user_id, role_code, pos_code)`, PK all three. `pos_code` is
      `text not null default ''` where `''` = global scope (administrator) — the `''`
      sentinel precedent from `pos_category.category_code_document`. No FK on this column
      (`''` is not a `pos` row); no NULLs, no surrogate keys.
    - `app_user_role_category(user_id, role_code, pos_code, category_code)`, PK all four,
      only for `author_leader` (CHECK), FK to the parent row (cascade) and to
      `pos_category(pos_code, category_code)` — the latter makes `pos_code = ''`
      impossible here. **No rows = the leader has no categories** (explicit list,
      empty ≠ all).
  - **Per-request resolution**: the `AuthUser` extractor (now yielding `AppUser`) loads the
    user row + both join tables on every authenticated request. Roles are not stored in the
    signed cookie, so grants/revocations apply immediately without re-login.
    `password_hash` never leaves the auth layer.
  - **Guards on `AppUser`**: `is_admin()`, `can_chair(pos)`, `can_lead(pos, cat)`,
    `can_manage_documents(pos, cat)` = admin ∨ chairman(pos) ∨ author-leader(pos, cat).
  - **Route matrix** — all GETs stay anonymous except `/api/me`; only writes are gated:
    - `POST /api/document/.../submit`, `DELETE /api/document/...` → `can_manage_documents`
    - `POST /api/round-info/...` → `is_admin()` only (`received_on` is set automatically on
      submit; overriding round-info, incl. `distributed_on`, is admin-only)
    - 401 = missing/invalid session; **403 = authenticated but role insufficient** — new
      `forbidden` code in `ApiError` (the ADR-003 code registry gains one row; ADR-003 itself
      is a point-in-time record and stays unchanged).
  - **No backfill** in the migration: on the test server the administrator grant is a manual
    SQL statement over ssh (see `docs/004-roles/`), consistent with direct-DB user management
    until the admin UI lands.
- Rationale: join tables support multiple scoped roles per user (chairman of pos A +
  leader in pos B) without NULLs or surrogate keys; a hardcoded enum avoids a lookup table
  for three fixed values and keeps the reserved word `role` out of identifiers; per-request
  resolution costs two cheap indexed queries and makes revocation immediate. Alternatives
  rejected in review: a single `role_code` column on `app_user` (one role per user, no
  scoping), a `role` lookup table (reserved word + extra seed path), an `_all` sentinel row
  in `pos` (would leak into public pos listings, enum pickers and URLs), storing roles in the
  session cookie (stale until re-login).
- Consequences:
  - `api/src/auth.rs`: `Role`, `RoleAssignment`, `AppUser` + guards; `me` serves the username
    from the resolved user without a second query.
  - `api/src/error.rs`: `ApiError::forbidden()`; utoipa annotations list 403 on gated routes.
  - `api/src/documents.rs`, `api/src/round_info.rs`: guard at the start of the handler
    (403 before any other check).
  - `api/src/tests.rs`: `seed()` grants the fixture user `administrator`; new tests cover
    anonymous GETs, 401 on writes without a session, the 403 matrix per role/scope, the
    explicit category list (empty = none) and immediate revocation. See `docs/004-roles/`.
  - Docs: `docs/004-roles/` feature doc; `docs/schema.md` (0004 tables + ER); `architecture.md`
    §1/§4/§7; `docs/setup-test-server.md` (manual grant); the role-model backlog item is
    removed.
