# Responsibility map: client (legacy vite + Alpine.js app, mid-migration to Angular)

## Angular migration layout (2026-12-26)

`client/` is now an **Angular 22 workspace** (`angular.json`, `src/`, standalone +
zoneless). The Alpine app below moved to `client/legacy/`; vite's root is `legacy/`, so
`npm run build` still produces `client/dist/*.html` — deploy/nginx unchanged until cutover.
The Angular app builds via `npm run build:ng` → `client/dist-ng/browser`. At cutover: point
nginx at the Angular bundle with an SPA fallback, delete `legacy/`, drop alpinejs/htmx.
Pure logic is ported `legacy/src/pure.js` → `src/app/core/pure.ts` with vitest specs
(`client/test/pure.test.js` for legacy, `src/app/core/pure.spec.ts` for Angular).

## Angular core layer (`client/src/app/core/`)

| File | Responsibility |
|---|---|
| `pure.ts` | DOM-free logic ported 1:1 from `legacy/src/pure.js` (filename regex/parsing, validation, name generation, date formatting, timeline bucketing); guarded by `pure.spec.ts` |
| `api.models.ts` | wire types for every `/api` route, mirroring the serde structs in `api/src/*.rs`; shapes shared with `pure.ts` extend its interfaces |
| `api.service.ts` | `ApiService` (`providedIn: 'root'`, `HttpClient`) — one typed method per endpoint in `api/src/app.rs::build_app`; relative `/api` URLs, path params URI-encoded; session cookie sent automatically (same origin); re-exports the pure helpers |
| `api-wire.ts` | pure, Angular-free wire helpers: `buildSubmitFormData` (exact legacy multipart: one `files` field per entry + single `metadata` JSON array with `file_index`) and `apiErrorMessage` (`status + ' ' + body`); guarded by `api-wire.spec.ts` |

`ng serve` proxies `/api` → `127.0.0.1:3000` (`client/proxy.conf.json`, wired in
`angular.json` serve options), mirroring the legacy vite dev proxy.

## Angular pages (`client/src/app/<page>/`)

Routed components consuming `ApiService` + pure view-model modules (zoneless signals,
`@for`/`@if`). Shared base styles (ported from the duplicated legacy inline `<style>`
blocks) live in `src/styles.css`. Routes in `src/app/app.routes.ts` mirror the legacy
URL shapes.

| Page (component) | Routes | Legacy source | Status |
|---|---|---|---|
| `terminovnik/` | `''`, `'terminovnik'` | `terminovnik.html` + Alpine `'terminovnik'` | DONE — view logic in `terminovnik-view.ts` (+spec, 8 tests); hardcoded "2026/2027" replaced by `schoolYearLabel(yyOf())`; links use `routerLink` to `/podklady/…` |
| `podklady/` (detail + round overview) | `/podklady/:pos/:round`, `/podklady/:pos/:round/:category` | `podklady.html`/`podklady_round.html` + Alpine `'podklady'`/`'podklady_round'` | DONE — route params via `ActivatedRoute` (replaces legacy `location.pathname` parsing); helpers in `podklady-view.ts` (+spec, 5 tests); 404 on podklady → "Neexistuje", missing round-info → "Zatiaľ žiadne údaje." |
| `documents/` (per-category + per-round) | `/documents/:pos/:round`, `/documents/:pos/:round/:category` | `documents.html`/`documents_round.html` + Alpine `'documents'`/`'documents_round'`/`'auth'` | DONE — shared `auth-bar` component (me/login/logout); pure staging/grouping helpers in `documents-view.ts` (+spec, 8 tests); filename regex/validation/name generation delegate to `core/pure.ts` (`withCategory` false/true); round page groups entries per category → one POST each; submit re-fetches the list instead of `window.location.reload()`; `{...}` filename pattern in templates escaped as `&#123;…&#125;` |
| `timeline/` | `/timeline` | `timeline.html` + Alpine `'timeline'` | DONE — thin component; bucketing/formatting already in `pure.ts` (`bucketView`/`dateText`/`statusText`, spec'd); `BucketDef`/`ViewItem`/`bucketView` made generic so wire `TimelineEntry` (human_code/round_label) flows through; links `routerLink` to `/podklady/…` |

## Legacy app (`client/legacy/`)

Static multi-page site, no build-time framework. Every page loads the single entry
`legacy/src/main.js` (`<script type="module">`); Alpine components are registered there
via `Alpine.data('<name>')` and bound in the HTML via `x-data="<name>"`. Anchors below are
component/file names, not line numbers.

Pure, DOM-free logic (filename regex/parsing, validation, name generation, date formatting,
timeline bucketing) lives in `client/src/pure.js` as plain exported functions; the Alpine
components in `main.js` are thin wrappers delegating to it (see "Observations").

## Build & routing

- `client/vite.config.js` — build inputs are the 6 HTML pages → `client/dist/` (nginx web
  root). The `spaFallback` plugin maps pretty URLs to pages **in dev/preview only**:
  `/` and `/terminovnik` → `terminovnik.html`, `/timeline` → `timeline.html`,
  `/podklady/:pos/:round` → `podklady_round.html`, `/podklady/:pos/:round/:cat` →
  `podklady.html`, same for `/documents/…`. Dev server proxies `/api` → `127.0.0.1:3000`.
- Prod routing is nginx `try_files` regex locations (`docs/setup-test-server.md`):
  same URL shapes → same HTML files; `/api/` → the axum binary.
- `htmx.org` is imported in `main.js` but **no `hx-*` attribute exists in any page** —
  htmx is currently dead weight.

## `client/legacy/src/main.js` concern map

| Concern | Anchor (`Alpine.data`) | Responsibility |
|---|---|---|
| Bootstrap | top of `main.js`, `Alpine.start()` | imports Alpine + htmx, `window.Alpine`, starts Alpine |
| Terminovnik grid | `'terminovnik'` | fetches `/api/terminovnik` + `/api/enum/pos` + `/api/enum/round`; sorts rounds by `ROUND_ORDER`; flattens pos→categories→cells into single-root `x-for` rows; `cellLabel`/`cellTitle` render date + `[P/D]` status |
| Podklady detail | `'podklady'` | parses `/podklady/:pos/:round/:cat` from `location.pathname`; fetches `/api/podklady/…` (404 → "Neexistuje") + `/api/round-info/…`; links to documents page |
| Documents (per-category) | `'documents'` | `/documents/:pos/:round/:cat`: fetches all 5 enums + `/api/document/…` + `/api/round-info/…`; builds `filenameRx` via `pure.buildFilenameRx` (longest-first alternations, abbrev anchored); filename parsing / validation / name generation delegate to `pure.js` (`parseFilename`, `validateEntry` with `withCategory=false`, `nameFromAttrs`); `addFiles` dedups by name\|size\|mtime; `saveRoundInfo` (POST round-info); `submitAll` (multipart `files`+`metadata`, reload on success); `deleteDoc` (DELETE) |
| Auth bar | `'auth'` | on both documents pages: `/api/me` on load, `/api/login` (field `password_hash` carries plaintext), `/api/logout`; signed `nivam_session` cookie |
| Podklady round overview | `'podklady_round'` | `/podklady/:pos/:round`: `/api/enum/pos` + `/api/enum/round` + `/api/round-info/:pos` filtered to the round; table of categories with dates + P/D |
| Documents round (grouped) | `'documents_round'` | `/documents/:pos/:round`: like `'documents'` but category is per file (parsed from filename or chosen manually) — same `pure.js` delegates with `withCategory=true`; fetches `/api/document/…` **per category**; `submitAll` groups entries by category → one POST per category; `deleteDoc` per category |
| Timeline | `'timeline'` | `/timeline`: `/api/timeline`; bucketing by `starts_on` via `pure.bucketView` (past / ≤10 d / ≤20 d / >20 d); flat `view` list of sec/row items for single-root `x-for`; `dateText`/`fmtD` in `pure.js` mirror server `cell_text` rules / D.M.YYYY |

## HTML pages

| File | URL (dev fallback = nginx `try_files`) | `x-data` | API endpoints used |
|---|---|---|---|
| `terminovnik.html` | `/`, `/terminovnik` | `terminovnik` | terminovnik, enum/pos, enum/round |
| `podklady_round.html` | `/podklady/:pos/:round` | `podklady_round` | enum/pos, enum/round, round-info/:pos |
| `podklady.html` | `/podklady/:pos/:round/:cat` | `podklady` | podklady/…, round-info/… |
| `documents_round.html` | `/documents/:pos/:round` | `auth`, `documents_round` | enum/*, document/… per category, document submit/delete |
| `documents.html` | `/documents/:pos/:round/:cat` | `auth`, `documents` | enum/*, document/…, round-info/…, submit/delete |
| `timeline.html` | `/timeline` | `timeline` | timeline |

All pages share inline `<style>` (Calibri, bordered tables, `.error` red) — duplicated per
file; only `documents*.html` have the auth topbar.

## Observations (Phase 2 candidates)

- **Shared pure logic**: `'documents'` and `'documents_round'` differ only in category
  handling (fixed vs per-file); the shared logic (filename regex builder, `parseFilename`,
  `extOf`, validation keys, `validateEntry`, `nameFromAttrs`, `yyOf`, `toIso`, timeline
  `bucketView`/`dateText`/`fmtD`/`statusText`, `submittedGroups`, `categoryOfParsed`/
  `docCodeOf`) lives in `client/src/pure.js` — plain exported functions, unit-tested in
  `client/test/` (vitest), ready to port into the Angular client. `partName`/`typeName`
  remain per-component (enum lookup only).
- `htmx` imported but unused — either use it or drop the dependency.
- `submitAll` does `window.location.reload()` on success — fine, but any error mid-way in
  `documents_round` (multi-category) leaves earlier categories committed and the UI stale
  until reload.
- Errors are shown as raw `String(e)` / `HTTP <status>` — no structured error display
  (mirrors the API's plain-text errors; see `docs/backlog.md` ApiError).
- `terminovnik.html` `<h2>` hardcodes "školskom roku 2026/2027" — goes stale each year.
- Filename convention `{abbrev}{volume}{round}{category_doc}[{part}]{type}{yy}[m].{ext}`
  is implemented **twice** (server `api/src/util.rs::document_name`, client `nameFromAttrs` /
  `filenameRx` in `main.js`) — the two must be kept in sync manually; worth a shared spec
  in `docs/schema.md` or a feature doc.
