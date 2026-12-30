# 010 — User contacts (pii_contact) + self-service on /account + CSV import

Status: **implemented** (2026-12-30, branch `feat/010-user-contacts`). Backlog source:
`docs/backlog.md` → "User contacts" (deferred from 008): *schema + import of
mail/phone/address, read-only in-app, data owned externally* — plus the user request:
users edit their own login (username) and bound contact info on `/account`, and a
read-only profile page `/account/{id}` exists for admin + owner.

## Decisions (user, 2026-12-30)

1. **Separate table, named `pii_contact`** (NOT `app_user_contact`): future `pii_*`
   tables are expected (`pii_contact_address`, `pii_residence_address`,
   `pii_contract_information`, `pii_banking_information`) — the `pii_` prefix marks
   sensitive data as a category. Separate from `app_user` because the contact record is
   optional (0..1), externally owned, and PII-isolated from the auth/identity columns
   (username, password_hash, state, …) — a future import/sync writes only `pii_contact`.
2. **Columns**: `title_before`, `first_name`, `middle_name`, `last_name`, `title_after`,
   `email`, `phone` — **no address for now** (titles instead).
3. **CSV import of contacts IS in scope**: the 008 user-create CSV gains optional contact
   columns.
4. **Profile page `/account/{id}`**: read-only account page; access = administrator (any
   id) or the account owner (own id) — enforced server-side on the new
   `GET /api/users/{id}` (403 otherwise), the client route just handles 401/403/404.

## Schema — migration `0006_pii_contact.{up,down}.sql`

```sql
create table pii_contact (
    user_id      integer primary key references app_user (id) on delete cascade,
    title_before text,
    first_name   text,
    middle_name  text,
    last_name    text,
    title_after  text,
    email        text,
    phone        text
    -- all nullable; no row = no contact data
);
```

- `remove_user` (`POST /api/users/{id}/remove`) additionally deletes the `pii_contact` row
  (PII of a `removed` user must not linger; the `app_user` row itself stays for the
  `created_by` audit). The cascade covers a hard row delete only.
- No PG enum, no constraints beyond PK/FK (ADR-004 pattern for anything hardcoded would
  apply if we ever add contact *types*).

## Wire types (shared shape, `api/src/users.rs` + `client/.../core/api.models.ts`)

```json
ContactInfo = {
  "title_before": string|null, "first_name": string|null, "middle_name": string|null,
  "last_name": string|null, "title_after": string|null,
  "email": string|null, "phone": string|null
}
```

Validation (API authoritative, client mirrors in `core/pure.ts`): empty/whitespace-only →
NULL; `email` ≤ 254 chars and matches `^[^\s@]+@[^\s@]+\.[^\s@]+$`; `phone` ≤ 32 chars;
titles ≤ 32, names ≤ 64. Violations → 422 `validation_failed` (per-row
`errors: [{row, field, message}]` with `field` like `contact.email` on bulk endpoints).

## API (ADR-003 errors, `#[utoipa::path]` + ApiDoc, `.sqlx` re-prepared)

| Method | Path | Role | Success | Notes |
|---|---|---|---|---|
| GET | `/api/me` | any active user | 200 | **additive**: response gains `id: i32` and `contact: ContactInfo \| null` (one extra query in the `me` handler only — `AppUser`/`resolve_app_user` stay lean, no per-request join); `id` lets the client tell self from others on `/account/{id}` |
| GET | `/api/users/{id}` | admin **or** the user themself | 200 `UserRow` | read-only profile for `/account/{id}`: `auth.is_admin()` or `auth.id == id`, else 403 `forbidden`; unknown or `removed` id → 404 (same convention as the other `/api/users/{id}/*` actions) |
| PUT | `/api/me` | any active user | 200 `MeResponse` | body `{username, contact: ContactInfo \| null}`; single tx: `validate_username` → 422, username taken by ANOTHER user → 409 `conflict` (nothing written; `where username=$1 and id<>$2`), contact validation → 422; upsert `pii_contact` (`contact: null` or all-empty → delete row if present); update `username`; returns the updated `MeResponse`. Username change does NOT invalidate sessions (cookie = user_id + password fingerprint) — the new username is used at next login |
| GET | `/api/users` | admin | 200 | `UserRow` gains read-only `contact: ContactInfo \| null` (one LEFT JOIN in the list query + in `load_user_row`); admin sees contacts in the user table, does not edit them |
| POST | `/api/users` | admin | 201 list | **breaking (additive field)**: each row `{username, contact?: ContactInfo \| null}` (`deny_unknown_fields` kept) — a row with a non-empty contact inserts its `pii_contact` row in the same tx; per-row 422 `errors` for invalid contact fields (field `contact.email` etc.); `CreatedUserResponse` (extends `UserRow`) carries the contact |

Routes registered in `api/src/app.rs` + `ApiDoc`.

## Client

- **`/account`** (009 page): new section above "Zmena hesla" — **„Prihlásenie a kontaktné
  údaje"**: inputs Prihlasovacie meno, Titul pred menom, Meno, Druhé meno, Priezvisko,
  Titul za menom, E-mail, Telefón — prefilled from `GET /api/me` and **READONLY until
  "Upraviť" is pressed** (edit mode swaps the button for "Uložiť zmeny" + "Zrušiť";
  "Zrušiť" resets the form from `/api/me`; a successful save leaves edit mode);
  `PUT /api/me`; 409 → „Používateľské meno je už obsadené."; 422 → server message;
  200 → update the shared me signal and show „Zmeny uložené.". Password section unchanged.
- **Shared me state**: new tiny `core/me.store.ts` (`me = signal<MeResponse|null>` +
  `reload()`); `AuthBar` reads it (reload on `NavigationEnd` as today) and `Account`
  refreshes it after a successful save → the auth bar shows the new username immediately.
- **User-management page** (`/admin/user-management`): read-only „Kontakt" column in the
  users table (e.g. `Titul Meno Priezvisko Titul <email>` joined sensibly, dash if no
  contact row); the **username links to `/account/{id}`**.
- **`/account/{id}`** (new route, `authGuard` + in-component 401→`/login`, 403→`/`,
  404→„Používateľ neexistuje"): read-only profile — Prihlasovacie meno, Typ, Stav,
  Vytvoril, Roly (`roleText`), Kontaktné údaje — loaded via `GET /api/users/{id}`.
  If `me.id == id`, an „Upraviť svoje údaje" link points to `/account` (the editable page).
- **CSV import (008 extension)**: user CSV header — required `username` (unchanged) +
  optional `title_before, first_name, middle_name, last_name, title_after, email, phone`
  (permissive header: required present, extras ignored → old CSVs still import).
  `USER_CSV_TEMPLATE` becomes
  `username,title_before,first_name,middle_name,last_name,title_after,email,phone\nexample_user,,,Example,,,User,,example@example.com,+421900000000\n`.
  `parseUserCsv` maps the columns into `CreateUserRequest.contact` (all-empty → omitted);
  per-row client validation of email/lengths (advisory; server authoritative), whole file
  rejected on any row error as today.
- Wiring: `core/api.models.ts` (`ContactInfo`, `MeResponse.contact`, `UserRow.contact`,
  `CreateUserRequest.contact?`), `core/api.service.ts` (`updateMe` → PUT), `core/pure.ts`
  (`validateEmail`, `validateContact`, `contactSummary` for the admin table) + specs;
  `user-management-view.ts` (`USER_CSV_HEADER`, template, `parseUserCsv`).

## Tests

- API (`api/src/tests.rs`): `/api/me` carries `id` + `contact` (null for a fresh user);
  `GET /api/users/{id}`: admin 200, owner 200, other user 403, anon 401, unknown/removed
  404; PUT
  happy path → 200 with updated me, old username login → 401, new → 200, session still
  valid; 409 on taken username (nothing changed); 422 bad username / bad email / too-long
  field; contact null → row deleted; upsert → second PUT updates the row (no duplicate);
  anon → 401; disabled user → 401. Bulk create with contact rows → 201 carries contact +
  `pii_contact` row exists; per-row 422 on `contact.email`; all-or-nothing preserved.
  `remove_user` deletes the contact row. Admin list shows contact.
- Client: `pure.spec.ts` (`validateEmail`, `validateContact`, `contactSummary`),
  `user-management-view.spec.ts` (user CSV with contact columns: mapping, all-empty →
  no contact, per-row email error, template), account view-model spec; `npm test`,
  `npm run build`, `format:check`.

## Docs to sync in the same change

- `docs/010-user-contacts/user-contacts.md` (this file, → implemented), `docs/schema.md`
  (migration 0006, table row, endpoint map), `docs/architecture.md` (route table + §4),
  `docs/backlog.md` (mark „User contacts" resolved), `docs/008-csv-import/csv-import.md`
  (user CSV columns + template), `docs/007-user-mgmt/user-management.md`
  (`POST /api/users` body shape, `GET /api/users` contact field).

## Out of scope (stays in backlog)

- Email delivery of activation tokens (backlog item 3) — will read `pii_contact.email`.
- `pii_*` tables for address/contract/banking — future tasks, same naming family.
- Admin editing of contacts (read-only in admin UI; data owned externally + self-service).

## Implementation notes (2026-12-30)

- API: `ContactInfo` + `normalize_contact` / `contact_is_empty` / `validate_contact` /
  `load_contact` in `api/src/users.rs` (validate_username is now `pub(crate)`);
  `GET /api/users/{id}` = `users.rs::get_user` (admin-or-owner, `removed` → 404);
  `PUT /api/me` = `auth.rs::update_me` (single tx; 409 checked against OTHER users via
  `id <> $2`; upsert `on conflict (user_id) do update`, `contact: null`/all-empty → delete);
  `MeResponse` gained `id` + `contact` (contact loaded only in the `me`/`update_me`
  handlers — `resolve_app_user` stays lean); `UserRow`/`CreatedUserResponse` carry `contact`;
  `CreateUserRequest` gained `contact?` (inserted in the same tx; per-row 422 field
  `contact.<field>`); `Transition` gained `delete_contact` (true only for `remove_user`).
  Routes + ApiDoc in `api/src/app.rs`; `api/.sqlx/` re-prepared.
- Client: `ContactInfo`/`CONTACT_FIELDS`/`CONTACT_FIELD_LABEL` + `validateEmail` /
  `validateContact` / `stringsToContact` / `contactToStrings` / `contactIsEmpty` /
  `emptyContact` / `contactName` / `contactSummary` in `core/pure.ts`;
  `parseCsv` gained an `optional` column list (appended after the required ones, absent → '');
  `core/me.store.ts` (shared `/api/me` signal) — `AuthBar` reads it on every
  `NavigationEnd`, `Account` pushes the `PUT /api/me` response into it;
  `/account` profile form → `api.updateMe` (inputs readonly until "Upraviť" enables edit —
  `editing` signal + `startEdit`/`cancelEdit` in `account.ts`, source-level spec
  `account.spec.ts`); new `account-user/` page at `/account/:id`
  (authGuard; 403 → „Nemáte oprávnenie zobraziť tento účet.", 404 → „Používateľ neexistuje.");
  admin users table: username links to `/account/{id}`, read-only Kontakt column
  (`contactSummary`); create-form rows are `CreateUserRequest` objects (username +
  7 contact inputs); `parseUserCsv` maps the optional contact columns (any header order),
  `USER_CSV_TEMPLATE` has all 8 columns; `rowsToCreateRequests` trims and drops all-empty
  contacts before the POST.
- Tests: api `make test-api` 33/33 (`me_and_user_profile_contact`,
  `update_me_username_and_contact`, `user_create_with_contact_and_remove_cleans_pii`,
  +403 case in `users_routes_admin_only`); client `npm test` 148/148 (pure contact helpers,
  parseCsv optional columns, parseUserCsv contact mapping/errors, validateUserRows,
  rowsToCreateRequests, auth-bar MeStore); `npm run build` + `format:check` green;
  api `cargo fmt --check`, clippy online+offline clean.
- Docs synced: this file, `docs/schema.md`, `docs/architecture.md`, `docs/backlog.md`,
  `docs/007-user-mgmt/`, `docs/008-csv-import/`, `docs/003-client/responsibility-map.md`.
