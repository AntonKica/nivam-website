# 007 — User management (task spec)

Goal: administrator-managed lifecycle of an `app_user` via client + API. Role model itself
is done (ADR-004, `docs/004-roles/`); this task adds the lifecycle (states, activation)
and the admin UI/API on top of it.

## Terminology (aligned with ADR-004)

- Roles: `administrator`, `chairman`, `author_leader` — hardcoded Rust enum, stored as
  `role_code` text with CHECK in `app_user_role` (`pos_code ''` = global scope,
  administrator only). Author-leader categories live in `app_user_role_category`.
- User type: `admin` / `competition_official` — hardcoded Rust enum `UserType`
  (`api/src/auth.rs`), stored as `type` text with CHECK in `app_user` (migration 0005),
  wire field `type`. It records the context a user was created under; extensible (a future
  `secretary`/`distributor` type would be another value here, not a role).
- `docs/007-user-mgmt/app_user_role.svelte` is copied from the removed SvelteKit app —
  its domain model (contacts, school_year, team_leader) does not exist here; use it as
  layout inspiration only.

## Constraints

- The first administrator is inserted manually (`docs/setup-test-server.md` §9) with
  `type = 'admin'`. The API only ever creates `type = 'competition_official'` users
  (`type: 'admin'` → 403), and only `competition_official` users can hold pos-scoped
  roles — referencing an `admin`-type user in a role mapping → 403.
- User creation is decoupled from role assignment: `POST /api/users` takes a **list** of
  `{username}` only (docs/008; the client's create form is one editable multi-row list) —
  every user is created `type = 'competition_official'`, `state = 'pending_activation'`,
  with a fresh activation token in the 201 response. Chairman/author-leader assignments
  (with pos/categories) are set via the single whole-mapping bulk endpoint
  `PUT /api/role-mapping` (role-mapping page, docs/008) — there is no per-user role PUT
  anymore. A user may hold pos-scoped roles in several poses as long as each
  role is in one pos only (one row per pos+role in `app_user_role`).
- One pos per role per user: a `(user_id, role_code)` pair has a single `pos_code`
  (a chairman chairs exactly one POS; enforced by the API → 409).
- Exactly one chairman per pos, enforced at the DB level (partial unique index
  `app_user_role_one_chairman_per_pos`, migration 0005); the bulk PUT replaces the
  whole pos mapping in one tx, so it can never create a second chairman.
- Within one pos, two `author_leader` entries of the same payload must not overlap in
  categories (→ 409 `conflict`).
- Username: 3–64 chars, `[a-z0-9._-]`; password: 8–128 chars. Violations →
  422 `validation_failed` (ADR-003); the API is the authoritative validator, the client
  mirrors the rules in `client/src/app/core/pure.ts` (advisory).
- Only `state = 'active'` users may log in or hold a session: `auth.rs::login` and
  `resolve_app_user` reject anything else with 401 `unauthorized` (no state leak).
  Role revocation already applies per request (ADR-004); state is checked the same way.

## Schema — migration `0005_user_lifecycle.{up,down}.sql`

No PG enum type (ADR-004 pattern: hardcoded Rust enum + CHECK):

```sql
alter table app_user
    alter column password_hash drop not null,  -- 'initial' users have no password yet
    add column state text not null default 'initial'
        check (state in ('initial', 'pending_activation', 'active', 'disabled', 'removed')),
    add column created_by integer references app_user (id),  -- nullable: the seeded admin has none
    add column type text not null default 'competition_official'
        check (type in ('admin', 'competition_official'));  -- creation context; 'admin' is seed-only

update app_user set state = 'active';  -- backfill: existing users (the seeded admin) stay active
update app_user set type = 'admin'       -- fold existing administrator role rows into `type`
    where id in (select user_id from app_user_role where role_code = 'administrator');

create unique index app_user_role_one_chairman_per_pos
    on app_user_role (pos_code) where role_code = 'chairman';  -- exactly one chairman per pos

create table app_user_activation (
    user_id          integer not null primary key references app_user (id) on delete cascade,
    activation_token uuid    not null unique default gen_random_uuid(),  -- v4, built-in, no extension
    created_on       timestamp not null default (now() at time zone 'UTC'),
    expires_on       timestamp not null,  -- created_on + 30 days, set by the app
    activated        boolean not null default false  -- single-use token
);
```

Rust: `UserState` and `UserType` enums in `api/src/auth.rs` next to `Role` (serde snake_case;
`UserType` wire field is `type`). Regenerate `api/.sqlx/` after adding queries (ADR-001).

## API (all under `/api`, kebab-case, `#[utoipa::path]` + `ApiDoc`, guards via the
`AppUser` extractor: admin routes need `is_admin()` → 403 `forbidden` on insufficient
role, 401 without session; errors are ADR-003 `{code,message}`)

| Method | Path | Role | Success | Notes |
|---|---|---|---|---|
| GET | `/api/users` | admin | 200 | list users with `state != 'removed'`, each with username, `type`, state, created_by username, role assignments (pos, categories) + read-only `contact` (pii_contact, docs/010) |
| GET | `/api/users/{id}` | admin **or** the user themself | 200 | read-only profile (docs/010, `/account/{id}` page): `auth.is_admin()` or `auth.id == id`, else 403; unknown/`removed` → 404; response is a `UserRow` with `contact` |
| POST | `/api/users` | admin | 201 list | **bulk create** (docs/008 + docs/010): body is a JSON list `[{username, contact?}, ...]` (`deny_unknown_fields` — `type` is rejected); all-or-nothing in a single tx; each user created `type='competition_official'`, `state='pending_activation'`, plus one `app_user_activation` row (30 days), plus a `pii_contact` row when the row's contact is non-empty; 201 = list of the created users, each with `activation_token` and `contact`; empty list / invalid username / invalid contact field / duplicate within the list → 422 with per-row `errors: [{row, field, message}]` (`contact.<field>`); username already in DB → 409 `conflict` (nothing created) |
| PUT | `/api/role-mapping` | admin | 200 | **the only writer of pos-scoped roles, RFC 9110-conformant** (docs/008; replaces the per-pos `PUT /api/pos/{pos}/role-mapping`): body `{"poses": [{pos_code, chairman: user_id|null, leaders: [{user_id, categories: [...]}]}]}` is the COMPLETE desired mapping of ALL poses — poses not listed are emptied; applied in a single tx (delete all pos-scoped `chairman`/`author_leader` rows, re-insert; one chairman per pos via DB unique index); validation before any write: duplicate pos_code / unknown category → 422 (per-row `errors`), unknown pos/user → 404, admin-type user referenced → 403, user in two poses or category overlap in payload → 409 |
| POST | `/api/users/{id}/activation-token` | admin | 200 `{activation_token}` | generate or refresh (upsert into `app_user_activation`, new uuid, fresh 30-day expiry, `activated=false`); user must be `initial`/`pending_activation`/`disabled` (a reset user re-enters via a fresh token), becomes `pending_activation`; unknown id → 404 |
| POST | `/api/users/{id}/disable` | admin | 200 | state → `disabled` (from `initial`/`pending_activation`/`active`; sessions die on next request) |
| POST | `/api/users/{id}/reactivate` | admin | 200 | `disabled` → `active` |
| POST | `/api/users/{id}/reset` | admin | 200 | from `disabled`: stays `disabled`, deletes the user's `app_user_role`/`app_user_role_category` rows (re-entry via a fresh activation token) |
| POST | `/api/users/{id}/remove` | admin | 200 | from `disabled`: state → `removed`, roles + activation row deleted; user row kept for audit (`created_by`), excluded from GET; all later actions on the id → 404 |
| GET | `/api/activation/{token}` | anon | 200 `{username}` | token unknown/expired/already used → 404 `not_found` (indistinguishable, no state leak) |
| POST | `/api/activation/{token}` | anon | 201 | body `{password}`; validates password (422), token known + not expired (404) + not used (409 `conflict`); sets `password_hash` (argon2), state `active`, `activated=true` |

## Client (Angular, `client/src/app/`)

- `/admin/user-management` — table (username, `type`, state, created by, role summary,
  actions), `state='removed'` never listed: `initial` → generate token;
  `pending_activation` → regenerate; `active` → disable; `disabled` → reset / reactivate /
  remove. ONE create form (docs/008): an editable list of username rows (Pridať riadok /
  Odstrániť / edit in place); CSV import ("Importovať CSV" + "Stiahnuť šablónu") parses the
  file client-side (required `username` column, extra columns ignored; any per-row error
  rejects the whole file) and fills the SAME rows; one submit posts the whole list to
  `POST /api/users` — every created user is `competition_official`, `pending_activation`,
  and the 201 returns each user's activation token; client-side row validation and server
  422 per-row `errors` are shown on the form rows (row = 1-based list index). Issued
  activation tokens (bulk create, regenerate) are listed for the admin to hand over
  out-of-band (no email yet).
- `/admin/user-management/role-mapping` — ALL poses shown, each with a chairman select + a
  table of only the pos's author_leader rows (columns = pos categories) behind ONE "Upraviť"
  button (docs/008: whole-mapping edit mode, not per-pos). Edit mode: the row's first
  column becomes a user select (only `competition_official` users — admins get 403), rows
  can be removed ("Odstrániť") and appended ("Pridať riadok", defaults to the first assignable
  user not claimed by any pos). All changes stage in ONE local draft of the whole mapping;
  "Zrušiť" discards it (no request), "Uložiť zmeny" sends ONE `PUT /api/role-mapping` with the
  complete mapping of all poses (replace semantics); on success the data reloads and edit
  mode exits; on error the server message (+ per-row 422 `errors`) is shown and the draft is
  kept in edit mode (the failed PUT wrote nothing — validation happens before any write), so
  the user can adjust and submit again. "Importovať CSV" (docs/008) validates each row
  client-side against the loaded users/poses/categories (unknown username/pos/category,
  cross-pos user, second chairman, duplicate row, empty row ⇒ per-row errors reject the
  whole file and keep the draft; a row may set both chairman and categories — chairman +
  author_leader of one pos); on success the imported mapping REPLACES the whole
  draft and enters edit mode without submitting. Template-download button included.
- `/activate/{token}` — anon page (`activate/`): GET check → show username + password form
  (client-side policy check) → POST activate → show the auth bar for login (there is no
  standalone login page yet — that is the login-split task).
- `/admin/*` gets a route guard (`core/admin.guard.ts`: fetch `/api/me`, require
  `administrator` in `me.roles`, else redirect to `/`; the server re-checks every
  `/api/users*` call with 403). `/api/me` also carries the user `type`. Admins get a
  "Správa používateľov" link in the auth bar (`documents/auth-bar.*`).
- Wiring: routes in `app.routes.ts`, calls in `core/api.service.ts`, wire types in
  `core/api.models.ts`, validators in `core/pure.ts` + `*.spec.ts`.

## Flows

1. Admin creates user → state `initial`, no password yet.
2. Admin generates activation token (200 returns it) → hands it to the user out-of-band.
3. User opens `/activate/{token}` → check → sets password → activate → `active` → login.
4. Disable blocks login + existing sessions; reset/remove strip roles; `removed` is
   hidden everywhere but kept in the DB.

## Tests

- API (`api/src/tests.rs`): admin-only 403s on all `/api/users/*` writes; anon activation
  happy path + unknown token 404 + expired 404 + reuse 409; login blocked for
  non-`active`; bulk create (docs/008): 201 list with tokens, per-row 422 `errors`,
  duplicate-in-list 422, existing-username 409 with nothing created, empty list 422,
  `type` field rejected 422; whole-mapping PUT: happy path across poses, poses not listed
  emptied, category overlap in payload 409, user in two poses in payload 409, duplicate
  pos_code 422, admin-type user 403, unknown pos/user 404, unknown category 422, failed PUTs
  leave state unchanged; 401s.
- Client: pure validator specs (username/password), activation page view-model spec.

## Out of scope (separate tasks)

- Split login page / account info on every page (existing TODO).
- Password change for a logged-in user — belongs to the login-page-split /
  account-management page task, not this feature.
- Email delivery of activation tokens (backlog: contacts).
- User contacts (pii_contact) — implemented as 010 (`docs/010-user-contacts/`).
