# Responsibility map: client (Angular 22 app)

`client/` is the **Angular 22 workspace** (`angular.json`, `src/`, standalone +
zoneless). `npm run build` → `client/dist-ng/browser`, which `deploy/deploy-test.sh`
rsyncs to the nginx web root; nginx serves it with a single SPA fallback
(`try_files $uri $uri/ /index.html`, see `docs/setup-test-server.md`). The previous
vite + Alpine.js multi-page app was removed at cutover (2026-12-27); all 6 pages are
the routed components below. Source comments that still say "legacy: …" refer to that
removed app (provenance of the ported behavior).

## Core layer (`client/src/app/core/`)

| File | Responsibility |
|---|---|
| `pure.ts` | DOM-free logic (filename regex/parsing, validation, name generation, date formatting, timeline bucketing); guarded by `pure.spec.ts` |
| `api.gen/` | GENERATED wire types (docs/011, ADR-005): `@hey-api/openapi-ts` (config `client/openapi-ts.config.ts`) from the committed snapshot `api/openapi.json`; do not edit — `npm run gen:api` regenerates, `npm run check:api` verifies freshness |
| `api.models.ts` | thin alias/adaptor layer over `api.gen/` (re-exports + renamed aliases); shapes without an OpenAPI schema stay hand-written here (enum lookup rows, `SubmitMeta`, `UserAction`); shapes shared with `pure.ts` extend its interfaces |
| `api.service.ts` | `ApiService` (`providedIn: 'root'`, `HttpClient`) — one typed method per endpoint in `api/src/app.rs::build_app`; relative `/api` URLs, path params URI-encoded; session cookie sent automatically (same origin); re-exports the pure helpers |
| `api-wire.ts` | pure, Angular-free wire helpers: `buildSubmitFormData` (multipart: one `files` field per entry + single `metadata` JSON array with `file_index`) and `apiErrorMessage` (`status + ' ' + message` from the ADR-003 JSON error body); guarded by `api-wire.spec.ts` |
| `auth-bar.*` | global auth bar rendered once in `app.html` (docs/009 (e)): login status + konto/odhlásiť sa links + type/role labels; pure label helpers in `pure.ts` (`typeLabel`/`roleLabel`/`roleText`) |
| `me.store.ts` | shared `/api/me` signal (docs/010): the auth bar reloads it on every `NavigationEnd`, `/account` pushes the updated me after `PUT /api/me` — a username change shows in the auth bar immediately |
| `admin.guard.ts` / `auth.guard.ts` | route guards (docs/009 (c)): redirect to `/login?redirect=<url>` when not logged in / not admin (`/account` uses `authGuard`) |

`ng serve` proxies `/api` → `127.0.0.1:3000` (`client/proxy.conf.json`, wired in
`angular.json` serve options). `npm test` runs the vitest specs (`src/**/*.spec.ts`).

## Pages (`client/src/app/<page>/`)

Routed components consuming `ApiService` + pure view-model modules (zoneless
signals, `@for`/`@if`). Shared base styles live in `src/styles.css`. Routes in
`src/app/app.routes.ts`; prod routing is the nginx SPA fallback above.

| Page (component) | Routes | Ported from (removed Alpine component) | Notes |
|---|---|---|---|
| `home/` | `''` | — (docs/009) | top page: app h1 with dynamic school year + "Dostupné stránky" links to `/terminovnik`, `/timeline`, `/account` (+source-level spec) |
| `terminovnik/` | `'terminovnik'` | `'terminovnik'` | view logic in `terminovnik-view.ts` (+spec, 8 tests); hardcoded "2026/2027" replaced by `schoolYearLabel(yyOf())` (now in `core/pure.ts`); links use `routerLink` to `/podklady/…` |
| `podklady/` (detail + round overview) | `/podklady/:pos/:round`, `/podklady/:pos/:round/:category` | `'podklady'` / `'podklady_round'` | route params via `ActivatedRoute` (replaces `location.pathname` parsing); helpers in `podklady-view.ts` (+spec, 5 tests); 404 on podklady → "Neexistuje", missing round-info → "Zatiaľ žiadne údaje." |
| `documents/` (per-category + per-round) | `/documents/:pos/:round`, `/documents/:pos/:round/:category` | `'documents'` / `'documents_round'` / `'auth'` | pure staging/grouping helpers in `documents-view.ts` (+spec, 8 tests); filename regex/validation/name generation delegate to `core/pure.ts` (`withCategory` false/true); round page groups entries per category → one POST each; submit re-fetches the list instead of `window.location.reload()`; `{...}` filename pattern in templates escaped as `&#123;…&#125;`; breadcrumb under the h1 (docs/009 (a), `breadcrumb()` in `core/pure.ts`) |
| `timeline/` | `/timeline` | `'timeline'` | thin component; bucketing/formatting in `pure.ts` (`bucketView`/`dateText`/`statusText`, spec'd); `BucketDef`/`ViewItem`/`bucketView` generic so wire `TimelineEntry` (human_code/round_label) flows through; links `routerLink` to `/podklady/…` |
| `activate/` | `/activate/:token` | — (007) | anonymous activation; afterwards links to `/login` (docs/009) |
| `login/` · `logout/` · `account/` | `/login`, `/logout`, `/account` | — (docs/009 (c)/(d)/(f), docs/010) | dedicated login page (honors `?redirect=` only after a FRESH login, `safeRedirect` blocks open redirects); `/logout` calls `POST /api/logout` then redirects to `/login`; `/account` (`authGuard`) — profile form (username + pii_contact fields READONLY until "Upraviť" enables edit, then "Uložiť zmeny"/"Zrušiť" → `PUT /api/me`, 409 → „Používateľské meno je už obsadené.") + change-password form (old password + confirmation, warns that success logs the user out) |
| `account-user/` | `/account/:id` | — (docs/010) | read-only profile (`GET /api/users/{id}`; server allows admin or owner, 403/404 mapped to Slovak messages); „Upraviť svoje údaje" link to `/account` when it is the own profile |

## Observations

- `documents_round` submit can leave earlier categories committed when a later
  category fails — the API commits per request, there is no cross-category
  transaction.
- Errors are shown as raw `status + body` strings — no structured error display
  (mirrors the API's plain-text errors; see `docs/backlog.md` ApiError).
- Filename convention `{abbrev}{volume}{round}{category_doc}[{part}]{type}{yy}[m].{ext}`
  is implemented **twice** (server `api/src/util.rs::document_name`, client `pure.ts`
  `nameFromAttrs`/`buildFilenameRx`) — the two must be kept in sync manually; worth a
  shared spec in a feature doc.
