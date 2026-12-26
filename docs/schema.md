# Database schema

PostgreSQL. **Source of truth: `api/migrations/NNNN_name.up.sql` / `.down.sql`**, applied with
`sqlx migrate` (`make db-migrate` / `make db-revert` from the repo root). Seed data comes from
`enums/*.csv` via `make db-seed`.

## 1. Source of truth & seeds

- Migrations: `api/migrations/` (currently `0001_create_enums`, `0002_round_document_submission`,
  `0003_create_app_user`). Applied in order by sqlx; `_sqlx_migrations` table tracks them.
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

app_user  (standalone — authentication only, no FKs)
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
| `app_user` | `id` serial PK, `username` unique, `password_hash` (argon2 PHC), `last_logged_in` timestamp null | created manually on server via `examples/hash_password.rs` |

### Endpoint ↔ table map

| Endpoint(s) | Tables |
|---|---|
| `GET /api/terminovnik`, `GET /api/timeline`, `GET /api/podklady/...` | pos, round, pos_round_category, round_category_submission_info |
| `GET /api/enum/{schema}` | the 5 lookup tables (whitelisted) |
| `GET/POST/DELETE /api/document/...` | round_document_submission, pos_round_category, pos, pos_category, round_category_submission_info + part/type lookups |
| `GET/POST /api/round-info/...` | round_category_submission_info, pos_round_category |
| `POST /api/login`, `GET /api/me` | app_user |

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
