# 004 — Role model & route guards

ADR-004. Schema: migration `0004_add_app_user_roles` (tables in `docs/schema.md`).

## Roles

Hardcoded enum `Role` in `api/src/auth.rs` (snake_case = `role_code` in the DB):

| `role_code` | Scope | Meaning |
|---|---|---|
| `administrator` | global (`app_user_role.pos_code = ''`) | full access |
| `chairman` | one `pos_code` | manages that POS |
| `author_leader` | one `pos_code` + explicit rows in `app_user_role_category` | leads the listed categories only — **no rows = no categories** |

Since migration 0005 (docs/007-user-mgmt) `app_user.type` additionally records the creation
context (`admin` / `competition_official`, enum `UserType` in `api/src/auth.rs`); `admin` is
seed-only and never granted via the API. Permission checks stay role-row based.

## Route matrix

| Method | Path | Access |
|---|---|---|
| GET | `/api/health`, `/api/terminovnik`, `/api/podklady/...`, `/api/enum/{schema}`, `/api/document/...`, `/api/round-info/...` (GET), `/api/timeline` | anonymous |
| POST | `/api/login`, `/api/logout` | anonymous |
| GET | `/api/me` | authenticated (401) |
| POST | `/api/document/{pos}/{round}/{cat}/submit` | admin ∨ chairman(pos) ∨ author-leader(pos, cat) — else 403 |
| DELETE | `/api/document/{pos}/{round}/{cat}` | same as submit — else 403 |
| POST | `/api/round-info/{pos}/{round}/{cat}` | **admin only** — else 403 |

`received_on` is set automatically on document submit; overriding round-info (incl.
`distributed_on`) is admin-only. Error contract (ADR-003): 401 `unauthorized` = not logged
in; 403 `forbidden` = logged in but role insufficient — body `{"code":"forbidden","message":...}`.

## Resolution

On every authenticated request the `AuthUser` extractor loads `app_user` + `app_user_role` +
`app_user_role_category` into `AppUser { id, username, last_logged_in, roles,
leader_categories }`. Roles are not in the session cookie, so revocation applies
immediately. `password_hash` never leaves the auth layer.

## Operations

Test server — grant the administrator manually over ssh after the first deploy running this
migration (user management is direct DB until the admin-UI feature lands):

```sh
psql "$DATABASE_URL" -c \
  "insert into app_user_role (user_id, role_code, pos_code) values (<id>, 'administrator', '') on conflict do nothing;"
```

## Edge cases

- `author_leader` with an empty `app_user_role_category` list → no access to any category.
- `chairman` whose `pos_code` does not match the route's pos → 403.
- `pos_code = ''` is global scope and valid only in `app_user_role`; impossible in
  `app_user_role_category` (FK to `pos_category`).
- Adding a role value requires a code change (enum) + a migration (CHECK constraint).
- Guard runs before any other check in the handler → 403 even for a nonexistent prc.

## Tests

`api/src/tests.rs`: `public_gets_stay_anonymous`, `me_requires_auth`, `writes_require_auth`,
`admin_full_access`, `round_info_admin_only`, `chairman_scoped_to_own_pos`,
`author_leader_explicit_categories`, `role_revoked_immediately`.
