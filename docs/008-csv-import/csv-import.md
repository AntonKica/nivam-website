# 008 — CSV import

Status: **implemented** (2026-12-30, branch `feat/008-csv-import`). Backlog source:
`docs/backlog.md` → "CSV import" (Option 1, in-app role-gated; CSV-only — xlsx is
converted offline). Resolves the backlog "CSV import" item.

## Requests (user, 2026-12-30)

1. **User import** on the user-management page (user wrote `/user-management`; the
   actual route is `/admin/user-management`): import a `.csv` with a `username` header →
   **bulk insert of users** instead of the single-user create form.
2. **Role-mapping import** on `/admin/user-management/role-mapping`: import a `.csv`
   with headers `username`, `pos_code`, `category_list` (+ `is_chairman`, decided
   below) → pair users by username, **prefill the tables**; the current contents are
   **fully replaced** by the imported rows, still editable before posting. Unmatched
   username or incorrect pos_code/category → **reject the csv stating the error**.

## Decisions (2026-12-30)

- **Dialect** (both imports): comma-delimited, RFC 4180 quoting, UTF-8 (BOM stripped if
  present). The header check is **permissive**: the required columns must be present (any
  order, first occurrence wins); extra columns are ignored. Inside `category_list` the
  entries are separated by a **single space**, e.g. `alice,mo,"A B C",false` — columns:
  `username,pos_code,category_list,is_chairman`.
- **Template download**: both import UIs get a button that downloads a ready-made
  template csv (generated client-side, no server round-trip): `users-template.csv` =
  `username,title_before,first_name,middle_name,last_name,title_after,email,phone` +
  `\nexample_user,,,Example,,,User,,example@example.com,+421900000000\n`;
  `role-mapping-template.csv` =
  `username,pos_code,category_list,is_chairman\nexample_user,mo,"A B",false\nexample_chairman,mo,,true`.
- **User csv** (extended by docs/010-user-contacts): required header `username` plus the
  OPTIONAL contact columns `title_before, first_name, middle_name, last_name, title_after,
  email, phone` (any order; absent columns import as empty; an all-empty contact creates no
  `pii_contact` row). The bulk response **issues one activation token per user** (each user
  goes straight to `pending_activation`).
- **Role-mapping csv columns**: `username`, `pos_code`, `category_list`, `is_chairman`
  (`true`/`false`, case-insensitive, empty = false). `is_chairman=true` ⇒ chairman of that
  pos; `category_list` non-empty ⇒ author_leader with those categories. **Both may be set
  in one row** ⇒ the user becomes chairman AND author_leader of that pos (accepted
  server-side: one pos per user, one chairman per pos). A row with neither ⇒ row error.
- **Replace scope**: the **whole mapping** — every pos table is replaced by the csv
  content; poses absent from the csv end up with no chairman and no leaders.
- **No new user endpoint**: the existing `POST /api/users` is changed to accept a **list**
  instead of a single item (breaking change); it succeeds only if **all** rows can be
  created (all-or-nothing, single transaction).
- **Whole-mapping role endpoint**: editing on `/admin/user-management/role-mapping`
  changes from **per-pos edit to whole-mapping edit**; `PUT /api/pos/{pos}/role-mapping`
  is replaced by **`PUT /api/role-mapping`** accepting the mapping for **all poses**
  (breaking change). This unifies csv import with manual edits: both just fill the single
  whole-mapping draft, submitted with one PUT.

## Backlog constraints (already decided)

- Client parses the CSV (pure helper in `client/src/app/core/pure.ts`, vitest-covered);
  editable preview grid with local format checks; **one JSON POST**; the API validates
  all rows (pure fn, no DB) and answers 422 with per-row `{row, field, message}` on any
  invalid row, else applies in a **single transaction** (all-or-nothing; unique violations →
  409). Per-row errors are mapped back onto the grid rows.
- Passwords never come from CSV.
- Client validation is advisory only; the API is the single authoritative validator.

## Design (implemented)

### API (breaking changes — both endpoints change shape)

- `POST /api/users` — body is now a **JSON list** `[{"username": "...", "contact": {...}?}, ...]`
  (docs/010: optional per-row contact, written to `pii_contact` in the same tx; the
  single-create form posts a one-element list) → 201 with a **list**
  `[{...UserRow, activation_token}]`; each user inserted with
  `state = 'pending_activation'`, `type = 'competition_official'`, plus one
  `app_user_activation` row — all in **one transaction**, succeed only if all rows are
  creatable. Errors: 422 `validation_failed` with per-row `errors: [{row, field, message}]`
  (invalid username, duplicate username within the list, empty list), 409 `conflict` for a
  username already in the DB, 401/403 as usual. Admin-only as before; `type` remains
  competition_official-only (admin seed-only).
- `PUT /api/role-mapping` (replaces `PUT /api/pos/{pos}/role-mapping`) — body is the
  **complete desired mapping for all poses**:
  `{ "poses": [{ "pos_code", "chairman": <user_id|null>, "leaders": [{ "user_id", "categories": [...] }] }] }`.
  PUT replace semantics on the whole collection: poses **not listed are emptied** (their
  pos-scoped chairman/author_leader rows are deleted). Validation before any write
  (same rules as the current per-pos endpoint, applied across the whole payload):
  unknown pos_code → 404; unknown/removed user → 404, `type='admin'` user → 403;
  user under two different poses → 409; duplicate pos_code in payload → 422; duplicate
  leader within a pos → 422; in-payload category overlap → 409; unknown category → 422;
  two chairmen for one pos → 422 (also enforced by the partial unique index
  `app_user_role_one_chairman_per_pos`). Single transaction: delete **all** pos-scoped
  chairman/author_leader rows, re-insert from the payload. Response 200: the full
  mapping with usernames.
- Docs to sync in the same change: `docs/007-user-mgmt/user-management.md` (endpoint
  table + client bullets), `docs/architecture.md`, `docs/schema.md` endpoint map.

### Client

- `parseCsv(text)` pure helper in `core/pure.ts` + spec: comma delimiter, RFC 4180
  quoting, UTF-8 BOM strip, header validation, per-row `{row, field, message}` errors.
  `parseUserCsv` / `parseRoleMappingCsv` map parsed rows to per-row validation.
- User-management page: ONE create form — an editable list of username rows (add/remove/
  edit in place). "Import CSV" + template-download buttons → file picker → parse →
  validate client-side (per-row errors reject the whole file) → the parsed rows FILL the
  same form rows; one submit posts the whole list as ONE POST `/api/users` → on success
  reload the user list and show the returned activation tokens for hand-out; client-side row
  validation and server 422 `errors[]` both map onto the form rows (row = 1-based list index).
- Role-mapping page: one **whole-mapping edit mode** (no more per-pos edit) — a single
  draft holds the mapping of all poses; "Import CSV" and manual edits (chairman select,
  leader rows, add/remove row, per-pos sections) all just modify that one draft.
  "Import CSV" + template-download buttons → parse → validate each row client-side
  against the already-loaded
  `users` (by username), `poses` (pos_code) and `posCats` (category_list).
  Import-time rules (any violation ⇒ **reject the whole file**, show per-row errors, keep
  the current draft untouched):
  - a required column missing from the header ⇒ file-level error (extra columns ignored);
  - unknown username / unknown pos_code / unknown category for that pos ⇒ row error;
  - same username under two different pos_codes ⇒ row error (cross-pos role, 409 server-side);
  - two chairmen for the same pos, or duplicate (username, pos_code) row ⇒ row error;
  - a row with neither `is_chairman=true` nor categories ⇒ row error; a row MAY set both
    (chairman + author_leader of the same pos).
  On success: **replace the whole draft** with the imported mapping (still editable) and
  enter edit mode; "Uložiť zmeny" submits **one** `PUT /api/role-mapping` with all poses.

### Tests

- api: `POST /api/users` list — happy path (single tx, tokens returned, all
  pending_activation), per-row 422 (bad username, duplicate in list, empty list),
  409 existing username, 401/403, all-or-nothing rollback; `PUT /api/role-mapping` —
  happy path across multiple poses, emptied poses (omitted) lose their roles, each
  validation rule (404/403/409/422), one tx; update the existing bulk/role-mapping
  tests from the per-pos endpoint to the new one.
- client: `parseCsv` specs (quoting, BOM, headers, row errors); user-import preview +
  error mapping; role-mapping import: username/pos/category resolution, each
  reject-with-errors rule, replace-whole-draft path; whole-mapping edit/submit.

## Implementation notes (2026-12-30)

- API: `POST /api/users` takes `Vec<CreateUserRequest>` (`{username, contact?}`,
  `deny_unknown_fields`) → 201 `Vec<CreatedUserResponse>` (UserRow + `activation_token`;
  UserRow carries `contact` since docs/010),
  single tx, per-row 422 `errors` (`api/src/error.rs::RowError`; only bulk endpoints carry
  the `errors` field), 409 for usernames already in the DB (nothing created).
  `PUT /api/role-mapping` (`api/src/users.rs::update_role_mapping`) validates the whole
  payload before one tx that deletes all pos-scoped `chairman`/`author_leader` rows and
  re-inserts; poses absent from `poses` are emptied. `ensure_role_free_for_pos` was removed
  (the whole-mapping replace makes the per-pos DB-level check moot; the payload-level
  one-pos-per-user rule is `claim_pos` → 409).
- Client: `parseCsvRows`/`parseCsv` in `client/src/app/core/pure.ts` (dialect above;
  presence-only header check, extra columns ignored; `parseCsv` also takes OPTIONAL columns
  appended after the required ones — used for the docs/010 user-csv contact columns);
  `parseUserCsv`/`parseRoleMappingCsv` + header/template constants in
  `client/src/app/admin/user-management/user-management-view.ts`; `apiRowErrors` in
  `core/api-wire.ts`; `downloadTextFile` in `core/download.ts`. User page: ONE editable
  row list (add/remove/edit) — CSV import fills the same rows, one submit POSTs the whole
  list, client/server per-row errors map onto the rows. Role-mapping page: one
  whole-mapping draft for all poses; CSV import replaces
  the draft (edit mode on, NOT submitted — one `PUT` on "Uložiť zmeny"); both pages have
  template-download buttons.
- Tests: api `make test-api` 28/28; client `npm test` 112/112 (`parseCsvRows`/`parseCsv`
  in `core/pure.spec.ts`, mapping + csv specs in `user-management-view.spec.ts`,
  `apiRowErrors` in `core/api-wire.spec.ts`).
