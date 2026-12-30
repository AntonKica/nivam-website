# 009 — UI cleanup and login page

Status: **implemented** (2026-12-30, branch `feat/009-ui-cleanup-login`). Resolves backlog item
`docs/backlog.md` → "UI cleanup and user login page" (a)–(f).

## Implementation notes (2026-12-30)

- Session fingerprint (spec said "first 8 hex chars of SHA-256" — changed during implementation,
  no `sha2` dependency added): the cookie value's third part is the **trailing 12 chars of the
  argon2-encoded `password_hash`** (`auth.rs::password_fingerprint`). The leading chars are the
  constant `$argon2id$v=…` algorithm prefix shared by all hashes — the first attempt using them
  did not invalidate sessions (caught by `change_password_invalidates_sessions`).
- `auth-bar` moved from `documents/` to `client/src/app/core/auth-bar.*` (it is global now);
  the per-page inline login form was removed — login lives only on `/login`.
- `/login` honors `?redirect=` **only after a fresh login**; an already-logged-in visitor is
  sent to `/` (avoids an /admin ↔ /login redirect loop for non-admins). `safeRedirect` in
  `core/pure.ts` rejects non-local URLs (open-redirect guard).
- Breadcrumb: the `{pos}` and `{round}. kolo` segments both link to `/podklady/:pos/:round`
  (there is no pos-level page); the last segment is plain text.
- API tests: 30/30 (`me_includes_role_categories`, `change_password_invalidates_sessions`);
  client: 135/135 vitest, build + prettier clean.

## Addition (user, 2026-12-30): home page + back-to-root link

- (a) Route `''` now serves a new top page `client/src/app/home/` (terminovník moved to
  `/terminovnik` only): h1 "Správa súťažných podkladov predmetových olympiád a súťaží v
  školskom roku {schoolYear}" (dynamic `schoolYearLabel(yyOf())` — moved from
  `terminovnik-view.ts` to `core/pure.ts` — renders "2026/2027" today), under h2
  "Dostupné stránky" a list linking `/terminovnik`, `/timeline`, `/account`.
- (b) Every page has a link back to `/`: the global topbar carries a `NIVaM` home link at the
  left edge (`core/auth-bar.html`, `.home` in `auth-bar.css`) — one shell element covers all
  pages. The `/account` back link now correctly points to `/terminovnik` (was `/`). The
  redundant `← termínovník` link was removed from `/timeline`.
- The admin link `Správa používateľov` moved from the auth bar to the home page: shown in the
  "Dostupné stránky" list only when `/api/me` reports the administrator role
  (`home/home.ts` `admin` signal). The topbar home link label is `NIVaM`.
- On `/podklady/:pos/:round/:category` the links ("Odovzdanie dokumentov →", "← späť na
  termínovník") moved above the `Aktuálny stav` h2, matching the link position on the documents
  submission page (`/documents/...`: back link right after the context, before its h2). Same on
  `/podklady/:pos/:round` (links before the table).
- Pos-info block on all four detail pages (`/podklady/:pos/:round[/:category]`,
  `/documents/:pos/:round[/:category]`): `h2` = resolved `{pos.name}`, followed by a bullet
  list `<li><b>{key}</b>: {value}</li>` with Slovak keys matching the original wording: `ročník`
  (pos.volume, e.g. "76."), `kolo` (round name), `školský rok` (school year via
  `schoolYearLabel(yyOf())`), `kategória` (round pages: all categories of the round; category
  pages: the category, and on podklady also `termín` when present) — pure helper `posInfoItems()`
  in `core/pure.ts` (+specs). The old "Kolo / Kategória / Termín" paragraphs (podklady category)
  and the `ctxInfo()` line (documents pages) were replaced by this list.

## Requests / decisions (user, 2026-12-30)

1. Simple site map of the current client + simple navigation/layout improvements only — no
   redesign, no sidebar.
2. Auth bar shows, when logged in:
   `Prihlásený: {username} (<a href="/account">konto</a> - <a href="/logout">odhlásiť sa</a> | {type-label} | {role-labels})`
   and when logged out: `Neprihlásený (<a href="/login">prihlásiť sa</a>)`.
   Admins additionally see the link `Správa používateľov` → `/admin/user-management`.
3. Type labels: `admin` → `admin`, `competition_official` → `odborný garant`.
4. Password change asks for the **old password** and a **confirmation** of the new one.
   On success the user is **logged out** (all sessions invalidated), and the account page
   tells the user this beforehand.
5. `/logout` is a real route: it calls `POST /api/logout` and redirects to `/login`.

## Backlog mapping

| Backlog | Resolved by |
|---|---|
| (a) location/breadcrumb (pos → round → category) | breadcrumb line under the h1 on podklady/documents pages |
| (b) navigate back to parent page | normalized "← späť" link on every child page |
| (c) redirect to login when logged out | `adminGuard` / account guard redirect to `/login?redirect=…` |
| (d) dedicated login page | new `/login` route (replaces per-page inline form) |
| (e) login status always visible + logout | `<app-auth-bar/>` moved into the root shell (`app.html`) |
| (f) account page with password change | new `/account` route + `POST /api/me/password` |

## Design (proposed)

### API (`api/src/auth.rs`, `api/src/app.rs`, `api/src/tests.rs`, `api/.sqlx/`)

1. `GET /api/me` — **additive** wire change: each `roles[]` entry gains
   `categories: string[]` (that user's `app_user_role_category` rows for the role's pos;
   `[]` for chairman/administrator). Implementation: extend `RoleAssignment` with
   `categories`, populated in `resolve_app_user` from the already-loaded
   `leader_categories`. Client `RoleAssignment` in `core/api.models.ts` updated to match.
2. `POST /api/me/password` — new route, auth required (`AppUser`), any `active` user:
   - body `{old_password, new_password, confirm_new_password}` (`deny_unknown_fields`);
   - 422 `validation_failed` when `new_password` is empty or ≠ `confirm_new_password`;
   - `old_password` verified against the stored argon2 hash → 401 on mismatch (plain
     `unauthorized`, same as login; failed attempt logged with username, never the password);
   - on success: update `app_user.password_hash`; **all existing sessions are invalidated**
     via the cookie fingerprint below; 204 No Content.
3. Session invalidation on password change — sessions are stateless signed cookies
   (`nivam_session = "{user_id}:{expiry_ts}",` signed with `SESSION_SECRET`; there is no
   session table). Cookie value becomes `"{user_id}:{expiry_ts}:{fingerprint}"` where
   `fingerprint` = trailing 12 chars of the current argon2-encoded `password_hash` (the hash
   itself — the leading `$argon2id$v=…` prefix is constant across hashes).
   `resolve_app_user` recomputes the fingerprint from the DB row and rejects on mismatch →
   every pre-change cookie dies immediately, no migration, stateless design preserved.
   Old 2-part cookies (before this deploy) fail parsing → those users log in once again.

### Client (`client/src/app/`)

4. Root shell: `<app-auth-bar/>` moved into `app.html` above `<router-outlet/>`; removed
   from the `documents`, `documents-round` and `activate` templates (it renders on every
   page now, including `/login` — accepted, harmless). Footer unchanged.
5. Auth bar template exactly per decision 2. Role labels: `administrator` →
   `administrátor`; `chairman` → `predseda {pos_code}`; `author_leader` →
   `autor {pos_code} ({cat1, cat2})` (categories from the new `/api/me` field); multiple
   roles joined with `, `. Label helpers (`typeLabel`, `roleLabel`) are pure functions in
   `core/pure.ts`, vitest-covered.
6. New routes in `app.routes.ts`:
   - `/login` — standalone login form (username/password); 401 → "Nesprávne meno alebo
     heslo."; on success navigate to `?redirect=` (set by guards) or `/`; if already
     logged in, redirect to `/`.
   - `/logout` — on init call `POST /api/logout`, then navigate to `/login` (decision 5).
   - `/account` — guarded (not logged in → `/login?redirect=/account`); change-password
     form: old password, new password, confirm new password; static note shown before
     submit: "Po úspešnej zmene hesla budete odhlásení." On 204 → navigate to `/login`;
     401 → old-password error; 422 → confirmation-mismatch error.
7. `adminGuard`: not logged in or not admin → redirect `/login?redirect=<attemptedUrl>`.
8. Breadcrumbs (a): on `podklady/:pos/:round`, `podklady/:pos/:round/:category`,
   `documents/:pos/:round`, `documents/:pos/:round/:category` a line under the h1:
   `termínovník / {pos} / {round}. kolo / {category}` — each segment a `routerLink`
   (`/terminovnik`, `/podklady/:pos/:round`, …). Pure helper `breadcrumb(...)` in
   `core/pure.ts`, vitest-covered.
9. Back links (b): one consistent "← späť na …" link on every child page pointing at its
   parent route (podklady/documents/timeline as today, now uniform).

### Tests

- API (`api/src/tests.rs`): `/api/me` carries `categories` per role; `POST /api/me/password`:
  wrong old → 401, mismatch confirm → 422, success → 204 and the **old session cookie now
  gets 401** on `/api/me` (fingerprint mismatch), login with old password → 401, login with
  new password → 200. Existing `/api/me` assertions stay valid (additive change).
- Client: vitest for `typeLabel`/`roleLabel`/`breadcrumb` helpers; auth-bar states;
  build + prettier as usual.

### Docs synced at implementation time

- this doc → status **implemented**; `docs/architecture.md` (client routes, `/api/me`
  shape, `POST /api/me/password`, cookie format); `docs/backlog.md` item 4 → implemented;
  `docs/schema.md` unchanged (no migration).
