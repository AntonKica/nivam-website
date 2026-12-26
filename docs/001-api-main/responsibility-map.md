# Responsibility map: `api/src/main.rs` — SUPERSEDED by the Phase 2 split (ADR-002)

> `api/src/main.rs` was split into a lib crate with per-concern modules — see
> `docs/adr/002-lib-bin-split.md`. This map is kept as the historical concern inventory;
> current locations: bootstrap → `src/main.rs` (thin binary) + `src/app.rs` (`build_app`),
> shared state → `src/app.rs`, auth → `src/auth.rs`, utils → `src/util.rs`,
> validators → `src/enums.rs` (`code_exists`) + `src/documents.rs` (`prc_exists`),
> terminovnik → `src/terminovnik.rs`, podklady → `src/podklady.rs`,
> enum lookup → `src/enums.rs`, documents → `src/documents.rs`,
> round info → `src/round_info.rs`, timeline → `src/timeline.rs`,
> health + ApiDoc → `src/app.rs`.

Single-file axum 0.8 API (PostgreSQL via sqlx, utoipa OpenAPI + Swagger UI).
All line numbers refer to the pre-split `api/src/main.rs` (1199 lines) at the time of writing.

## Concern map

```
api/src/main.rs
├── 1. Bootstrap & config        main() L1165-1199
├── 2. Shared state              AppState L182, FromRef<AppState> for Key L188
├── 3. Auth & session            login L943, logout L988, me L1031, AuthUser L992-1017
├── 4. Formatting/naming utils   fmt_date L20, fmt_ts L26, capitalize L210,
│                                school_year_yy L219, document_name L226, valid_ext L246
├── 5. Lookup validators         code_exists L250, prc_exists L265, col_to_json L486
├── 6. Terminovnik (calendar)    terminovnik L282 + types L35-107 + cell_text L194
├── 7. Podklady (cell detail)    podklady L398 + PodkladyResponse L110
├── 8. Enum lookup               enum_lookup L454
├── 9. Document management       document_list L553, document_submit L595, document_delete L763
├── 10. Round submission info    round_info_get L818, round_info_update L857, round_info_list L1059
├── 11. Timeline                 timeline L1122 + TimelineEntry/TimelineRow L1090-1120
├── 12. Health                   health L908
└── 13. API docs                 ApiDoc L1162 (utoipa), /swagger-ui + /api-docs/openapi.json
```

## 1. Bootstrap & config — `main()` L1165-1199

- Env vars: `DATABASE_URL` (default `postgres://nivam_website_user@localhost/nivam_website_local`),
  `DOCUMENT_DIR` (default `../data/pos-documents`), `API_BIND` (default `127.0.0.1:3000`),
  `SESSION_SECRET` (insecure dev fallback with warning).
- Connects `PgPool`, builds `Router` with all routes, merges Swagger UI, applies permissive CORS,
  binds `TcpListener`, serves.
- `DefaultBodyLimit::max(100 MiB)` applied only to the document submit route.

## 2. Shared state — L182-192

```rust
struct AppState { pool: PgPool, document_dir: PathBuf, cookie_key: Key }
```
`FromRef<AppState> for Key` lets the signed-cookie extractor reach the cookie key.

## 3. Auth & session — L916-1041

- `POST /api/login`: looks up `app_user` by username, verifies argon2 hash (payload field is
  misleadingly named `password_hash` but carries plaintext), updates `last_logged_in`, sets signed
  cookie `nivam_session` = `{user_id}:{exp}` (7-day TTL, HttpOnly, SameSite=Lax, path=/).
- `POST /api/logout`: clears the cookie.
- `GET /api/me`: returns username for the session user.
- `AuthUser` extractor (L992): parses + expiry-checks the signed cookie; rejection = 401.
  Used by `me`, `document_submit`, `document_delete`, `round_info_update`.

## 4. Formatting / naming utilities — L20-278

- `fmt_date`: `D.M.YYYY` (Slovak display format).
- `fmt_ts`: UTC stored → Europe/Bratislava, sk-SK localized `%c`.
- `capitalize`: first-letter uppercase for round labels.
- `school_year_yy()`: two-digit school-year suffix (Sep-Dec belongs to ending year, e.g. "27" for 2026/27).
- `document_name(abbrev, volume, round, category, part?, type, yy, is_hungarian, ext)`:
  `{abbrev}{volume}{round}{category}{part?}{type}{yy}{m?}.{ext}` — the on-disk filename scheme.
- `valid_ext`: non-empty, ≤16 chars, ASCII alphanumeric.

## 5. Lookup validators — L250-278, L486

- `code_exists`: existence check restricted to whitelisted tables
  (`competition_document_part`, `competition_document_type`) — table name is interpolated, not bound.
- `prc_exists`: checks `pos_round_category` for (pos, round, category).
- `col_to_json`: dynamic PgRow → serde_json conversion by type info (bool/int/float/date/timestamp/text).

## 6. Terminovnik (calendar grid) — `terminovnik` L282-396

- Types: `Pos` L35, `RoundHead` L43, `Prc` L49, `Submission` L59, `Cell` L84, `CategoryRow` L93,
  `PosGroup` L99, `TerminovnikResponse` L105; `cell_text` L194 renders `do X`, `do X/Y`, `X–Y`, `X`.
- Reads `pos` (ordered by volume desc), `round` (custom order dk,sk,ok,kk,ck), all
  `pos_round_category`, and `round_category_submission_info` (into a HashMap).
- Builds groups: pos → categories → one cell per round with term text, href to
  `/podklady/{pos}/{round}/{category}`, and received/distributed dates.
- DB errors are `.unwrap()`ed (handler panics on failure).

## 7. Podklady (cell detail header) — `podklady` L398-451

- Validates pos/round exist (404 otherwise); loads matching `pos_round_category` for the term.
- Response: `PodkladyResponse` { title: `{pos.name} – {volume}. ročník`, round_label (capitalized),
  category_code, termin }.

## 8. Enum lookup — `enum_lookup` L454-484

- `GET /api/enum/{schema}` — whitelisted mapping of dash-form names to tables:
  `competition-document-part`, `competition-document-type`, `pos`, `round`, `pos-category`.
  Dynamic `select * from {table} order by {order}`; unknown schema → 404.
  Rows serialized generically via `col_to_json`.

## 9. Document management — L118-179 (types), L553-816 (handlers)

- Types: `SubmitMeta` L118, `DocumentRow` L127 / `DocumentRowDb` L140 (+ `From` impl L152),
  `SubmitResponse` L169, `DocumentDelete` L174.
- `GET /api/document/{pos}/{round}/{cat}` (`document_list` L553): 404 if no `pos_round_category`;
  lists rows from `round_document_submission` ordered by part/type/hungarian/ext.
- `POST .../submit` (`document_submit` L595, auth, 100 MiB): multipart with `files[]` + `metadata`
  (JSON array of `SubmitMeta`). Per file: validates part/type codes via `code_exists`, ext via
  `valid_ext`, builds filename via `document_name`, rejects in-batch duplicates (409), inserts row
  (unique violation → 409). After loop: upsert `round_category_submission_info` (update or insert
  with `received_on = today`), commit tx. **Then** creates `{DOCUMENT_DIR}/{pos}/{round}/{cat}/`
  and writes files — file writes happen after DB commit (partial-failure window).
- `DELETE /api/document/{pos}/{round}/{cat}` (`document_delete` L763, auth): deletes matching row
  (404 if none), bumps `updated_on` in submission info (400 if no info row), commits.

## 10. Round submission info — L66-82 (types), L818-1088 (handlers)

- `GET /api/round-info/{pos}/{round}/{cat}` (`round_info_get` L818): single row or 404.
- `POST /api/round-info/{pos}/{round}/{cat}` (`round_info_update` L857, auth): upsert
  (insert ... on conflict do update) of received_on/distributed_on; FK violation → 404.
- `GET /api/round-info/{pos}` (`round_info_list` L1059): all rounds/categories for a pos,
  left-joined with submission info, ordered by round_code, category_code.

## 11. Timeline — `timeline` L1122-1160

- `GET /api/timeline`: joins `pos_round_category` × `pos` × `round` × (left) submission info.
  Returns ISO dates (`%Y-%m-%d`); `is_do` flag included; ordering by starts_on, volume desc,
  round order, category. Bucketing is client-side.

## 12. Health — `health` L908-913

- `GET /api/health`: `select 1` → 200 `{status:"ok"}`, DB error → 503.

## 13. API docs — `ApiDoc` L1162-1163

- utoipa `#[derive(OpenApi)]` listing all paths/schemas; served at `/swagger-ui` and
  `/api-docs/openapi.json`.

## Route inventory

| Method | Path | Handler | Auth |
|---|---|---|---|
| GET | `/api/health` | health | no |
| POST | `/api/login` | login | no |
| POST | `/api/logout` | logout | no |
| GET | `/api/me` | me | yes |
| GET | `/api/terminovnik` | terminovnik | no |
| GET | `/api/podklady/{pos_code}/{pos_round}/{pos_category}` | podklady | no |
| GET | `/api/enum/{schema}` | enum_lookup | no |
| GET | `/api/document/{pos_code}/{pos_round}/{pos_category}` | document_list | no |
| POST | `/api/document/{pos_code}/{pos_round}/{pos_category}/submit` | document_submit | yes (100 MiB limit) |
| DELETE | `/api/document/{pos_code}/{pos_round}/{pos_category}` | document_delete | yes |
| GET | `/api/round-info/{pos_category}` | round_info_list | no |
| GET | `/api/round-info/{pos_category}/{round_code}/{category_code}` | round_info_get | no |
| POST | `/api/round-info/{pos_category}/{round_code}/{category_code}` | round_info_update | yes |
| GET | `/api/timeline` | timeline | no |
| GET | `/swagger-ui`, `/api-docs/openapi.json` | Swagger UI | no |

## Cross-cutting observations

- **Auth asymmetry**: all read endpoints are public; only `me`, `document_submit`,
  `document_delete`, `round_info_update` require the session cookie. No role/permission checks
  exist yet (the domain model in the deleted `model_definition.rs` described roles but they were
  never implemented).
- **Inconsistent error handling**: `terminovnik`, `podklady`, `timeline` use `.unwrap()` on DB
  queries (a DB error panics the handler → connection drop); the document/round-info/auth handlers
  map errors to `StatusCode`.
- **Submit ordering**: `document_submit` commits DB rows before writing files to disk — a filesystem
  failure after commit leaves DB rows without files (and vice versa is prevented only by ordering).
- **Dynamic SQL**: `enum_lookup` and `code_exists` interpolate table names; both use whitelists.
- **Filename scheme** is centralized in `document_name`; school year derived from server clock.
- Date display: dates `D.M.YYYY`; timestamps localized to Europe/Bratislava in sk-SK; API timeline
  uses ISO format instead.
