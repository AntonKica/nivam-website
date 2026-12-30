# Database schema

PostgreSQL. **Source of truth: `api/migrations/NNNN_name.up.sql` / `.down.sql`**, applied with
`sqlx migrate` (`make db-migrate` / `make db-revert` from the repo root). Seed data comes from
`enums/*.csv` via `make db-seed`.

## 1. Source of truth & seeds

- Migrations: `api/migrations/` (currently `0001_create_enums`, `0002_round_document_submission`,
  `0003_create_app_user`, `0004_add_app_user_roles`, `0005_user_lifecycle`, `0006_pii_contact`).
  Applied in order by sqlx; `_sqlx_migrations` table tracks them.
- Seeds (`make db-seed`, psql `\copy` from `enums/*.csv`):
  - `pos_enum.csv` → `pos`, `round_enum.csv` → `round`,
    `competition_document_part_enum.csv` → `competition_document_part`
    (plus one manual row `('', 'žiadna časť')`),
    `competition_document_type_enum.csv` → `competition_document_type`
  - `pos_category.csv` → staged via temp table `pos_category_src`, then inserted with
    `coalesce(category_code_document, '')`
  - `pos_round_category.csv` → staged via temp table `prc_src`, dates converted from
    `DD.MM.YYYY`, `is_do`/`has_mtz` cast from text to boolean

## 2. ER diagram

```
pos 1────< pos_category 1────< pos_round_category >────1 round
  │                                │
  │                                │ 1
  │                                ▼
  │                       round_category_submission_info (1──1)
  │                                ▲
  │                                │ n
  └────────────────── round_document_submission >────1 competition_document_part
                                                 >────1 competition_document_type

app_user 1────< app_user_role >────0..1 pos      (pos_code '' = global scope; no FK on '')
  │          1│
  │           └────< app_user_role_category >────1 pos_category
  │
  ├────0..1 app_user (created_by self-FK nullable, state, type)
  │
  ├────1 app_user_activation                 (single-use activation token)
  │
  └────0..1 pii_contact                      (PII: contact data, docs/010)
```

## 3. Table reference

### Lookup / enum tables (`0001`)

| Table | Columns | Notes |
|---|---|---|
| `competition_document_part` | `code` text PK, `name` text unique | document part, e.g. `pr` praktická časť; `''` = žiadna časť |
| `competition_document_type` | `code` text PK, `name` text unique | e.g. `ul` úlohy, `ri` riešenia |
| `pos` | `code` PK, `human_code` unique, `name`, `abbrev`, `volume` smallint (>0), `activity_code` smallint | POS = predmetová olympiáda; `volume` = ročník (e.g. 61); `abbrev` used in filenames |
| `round` | `code` PK, `human_code` unique, `name` unique | dk/sk/ok/kk/ck rounds; API orders them dk,sk,ok,kk,ck |
| `pos_category` | `pos_code` FK→pos, `category_code`, `category_code_document`, PK(pos_code, category_code) | `category_code_document` is the filename-safe variant (may be `''`) |
| `pos_round_category` | `pos_code`, `round_code` FK→round, `category_code`, `starts_on` date, `ends_on` date null, `is_do` bool, `has_mtz` bool, PK(pos,round,cat), FK(pos_code,category_code)→pos_category | one scheduled round instance per category; `is_do` = deadline round ("do") |

### Submission tables (`0002`)

| Table | Columns | Notes |
|---|---|---|
| `round_category_submission_info` | pos/round/category (PK, FK→prc), `received_on` date, `updated_on` timestamp, `distributed_on` date null | one row per prc; upserted on submit, bumped on delete; read by terminovnik/timeline/round-info |
| `round_document_submission` | pos/round/category (FK→prc), `document_part` FK→part, `document_type` FK→type, `document_ext`, `is_hungarian` bool, `original_name`, `updated_on` timestamp, PK(all except original_name/updated_on) | the PK doubles as duplicate detection → API returns 409 on unique violation |

### Auth (`0003`)

| Table | Columns | Notes |
|---|---|---|
| `app_user` | `id` serial PK, `username` unique, `password_hash` (argon2 PHC; nullable since `0005`), `last_logged_in` timestamp null | created manually on server via `examples/hash_password.rs`; altered by `0005` (see below) |

### Roles (`0004`, ADR-004)

| Table | Columns | Notes |
|---|---|---|
| `app_user_role` | `user_id` FK→app_user (cascade), `role_code` text CHECK in (`administrator`,`chairman`,`author_leader`), `pos_code` text not null default `''`, PK(user_id, role_code, pos_code) | one row per user+role+scope; `pos_code = ''` = global (administrator); no FK on `pos_code` (`''` is not a pos row); roles are a hardcoded enum in `api/src/auth.rs::Role`, not a lookup table (`role` is a reserved word in PostgreSQL) |
| `app_user_role_category` | `user_id`, `role_code` (must be `author_leader`), `pos_code`, `category_code`, PK(all), FK→app_user_role (cascade), FK(pos_code, category_code)→pos_category | explicit category list of an author-leader assignment; **no rows = no categories** |

### User lifecycle (`0005`, docs/007-user-mgmt/)

| Table | Columns | Notes |
|---|---|---|
| `app_user` (altered) | + `state` text not null default `'initial'` CHECK in (`initial`,`pending_activation`,`active`,`disabled`,`removed`); + `created_by` integer null FK→app_user (self); + `type` text not null default `'competition_official'` CHECK in (`admin`,`competition_official`); `password_hash` now nullable; existing rows backfilled to `state='active'`, and to `type='admin'` where an `administrator` role row exists | `state`: hardcoded Rust enum `api/src/auth.rs::UserState` (ADR-004 pattern, no PG enum); only `active` may log in or hold a session (401 otherwise); `removed` = soft delete — row kept for `created_by` audit, hidden from listings. `type`: hardcoded Rust enum `api/src/auth.rs::UserType` (wire field `type`), creation context; `admin` is seed-only, never created via the API (403) |
| `app_user_activation` | `user_id` PK FK→app_user (cascade), `activation_token` uuid unique default `gen_random_uuid()`, `created_on` timestamp default UTC now, `expires_on` timestamp (app-set, created_on + 30 days), `activated` bool default false | single-use activation token; generated/refreshed by an administrator via `POST /api/users/{id}/activation-token` |
| index `app_user_role_one_chairman_per_pos` | `create unique index on app_user_role (pos_code) where role_code = 'chairman'` | exactly one chairman per pos, DB-enforced; the only writer of pos-scoped roles is `PUT /api/role-mapping` (whole mapping, single tx; docs/008) |

### PII contact (`0006`, docs/010-user-contacts/)

| Table | Columns | Notes |
|---|---|---|
| `pii_contact` | `user_id` integer PK FK→app_user (cascade), `title_before`, `first_name`, `middle_name`, `last_name`, `title_after`, `email`, `phone` — all text, nullable | 1:0..1 with `app_user` (no row = no contact). The `pii_` prefix marks sensitive data as a category — future `pii_*` tables (addresses, contract/banking) follow the same naming (user decision 2026-12-30). Externally owned data (CSV import, docs/008) + self-service via `PUT /api/me`; read-only in the admin UI. `POST /api/users/{id}/remove` also deletes the row (PII must not linger on a `removed` user). Wire type `api/src/users.rs::ContactInfo`; validation in `validate_contact` (email ≈ `^[^\s@]+@[^\s@]+\.[^\s@]+$` ≤254, titles ≤32, names ≤64, phone ≤32; empty → NULL) |

### Endpoint ↔ table map

| Endpoint(s) | Tables |
|---|---|
| `GET /api/terminovnik`, `GET /api/timeline`, `GET /api/podklady/...` | pos, round, pos_round_category, round_category_submission_info |
| `GET /api/enum/{schema}` | the 5 lookup tables (whitelisted) |
| `GET/POST/DELETE /api/document/...` (POST/DELETE role-guarded) | round_document_submission, pos_round_category, pos, pos_category, round_category_submission_info + part/type lookups; guard reads app_user + app_user_role(+_category) |
| `GET/POST /api/round-info/...` (POST admin-only) | round_category_submission_info, pos_round_category; guard reads app_user + app_user_role |
| `POST /api/login`, `GET /api/me`, `PUT /api/me` | app_user (+ app_user_role on authenticated requests; + pii_contact on the `/api/me` reads/writes, docs/010) |
| `GET/POST /api/users`, `GET /api/users/{id}` (admin or self), `POST /api/users/{id}/...`, `PUT /api/role-mapping` (admin-only; the only writer of pos-scoped roles) | app_user, app_user_role, app_user_role_category, app_user_activation, pii_contact (docs/010) |
| `GET/POST /api/activation/{token}` (anonymous) | app_user, app_user_activation |

## 4. Conventions

- Timestamps stored as UTC: writes use `now() at time zone 'UTC'`; display converts to
  Europe/Bratislava, sk-SK locale (`fmt_ts` in the API). Dates display as `D.M.YYYY`.
- `updated_on` is bumped on every document submit/delete (separate UPDATE, or set in INSERT).
- `received_on` is set to "today" (UTC date) when the first document of a prc is submitted.
- Duplicate document → PK unique violation → HTTP 409.

## 5. Migration workflow

- New schema changes: add a new pair `NNNN_name.up.sql` / `NNNN_name.down.sql` (next free number).
- While a migration is **still in progress** (not committed/deployed): edit it in place.
  If it was already applied to your local dev DB, roll it back first, then edit and re-apply:
  ```bash
  sqlx migrate revert                          # undo only the last applied migration
  sqlx migrate revert --target-version N      # roll back down to specific version N
  # ... edit the NNNN_*.up.sql / .down.sql files ...
  sqlx migrate run
  ```
  (Makefile wrappers: `make db-migrate`, `make db-revert`.)
  Do **not** stack a new migration on top of your own unfinished one.
- **Never edit a migration that has already been applied on a shared environment**
  (test server, prod) — applied migrations are immutable history. Fix forward with a
  new migration instead.
- `make db-setup` is destructive (drops schema public, re-migrates, re-seeds) — local dev only.
