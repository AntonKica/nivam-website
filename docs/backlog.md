# Backlog — recorded future considerations

Not scheduled; each item becomes its own task (propose → review → implement) and, where
architectural, gets an ADR in `docs/adr/`. Resolved items are removed here and live in git
history + `docs/adr/` (ADR-001/002/003/004) + `docs/architecture.md`.

- **OpenAPI → TypeScript codegen for the client**: the API already serves
  `/api-docs/openapi.json` (utoipa, `api/src/app.rs::ApiDoc`); evaluate `openapi-typescript`
  generating the wire types now hand-maintained in `client/src/app/core/api.models.ts`.
  Needs a committed `openapi.json` snapshot (dump step, e.g. a `#[test]` writing
  `ApiDoc::openapi()`) + regeneration rule, and an ADR — decided 2026-12-29 to stay
  hand-written for now (see `docs/007-user-mgmt/` discussion); revisit when the API grows.
- **User contacts** — **implemented** (docs/010-user-contacts/, migration `0006_pii_contact`):
  `pii_contact` PII table (titles, names, email, phone — no address yet), self-service edit of
  username + contact on `/account` (`PUT /api/me`), read-only profile `/account/{id}`
  (`GET /api/users/{id}`, admin or owner), contact columns in the 008 user-create CSV import,
  read-only in the admin users table. Data owned externally + self-service. Remaining
  `pii_*` tables (addresses, contract/banking) are future tasks in the same naming family.
- **Email client module: mail client integration and mailing token activations**:
  - (a) a mail client module shall be created providing an API to send mails utilising
    TLS and an API key with the provider webglobe.sk;
  - (b) when an activation token is (re)generated, a mail with the activation link shall be
    sent to the user (needs the user's mail address — see "User contacts" above);
  - (c) reasonable limits and controls shall be set on the client module preventing spam
    and abuse from accidental/malicious acts;
  - (d) API and client shall allow updating the mail configuration, e.g. API key rotation,
    limit configuration, an explicit whitelist of receivers, or default cc/bcc recipients;
  - (e) the administrator shall be notified via a suitable client page when there is an
    issue with the mail client.
  - ADR when implemented (provider, secret storage for the API key, rate limits).
- **UI cleanup and user login page** — **implemented** (docs/009-ui-cleanup-login/): home
  page at `/` with the app heading + page links and a global `nivam` back-to-`/` link in the
  topbar; global
  auth bar in the root shell (`client/src/app/core/auth-bar.*` in `app.html`), dedicated
  `/login` / `/logout` / `/account` routes, guards redirect to `/login?redirect=…`,
  breadcrumbs + uniform back links on podklady/documents pages, `POST /api/me/password`
  (old password + confirmation; all sessions invalidated via the cookie password
  fingerprint), `/api/me` roles carry `categories` for the auth-bar display.
- **i18n (client-side resolution)**: localized text is resolved in the Angular client
  (message catalog keyed by locale, Slovak default); the server stays locale-neutral —
  error `code`s instead of prose (ADR-003), ISO dates instead of sk-SK-formatted
  strings (later), enum `name`s remain Slovak data (locale columns in the enum tables
  only if a second language is actually needed). ADR when implemented.
- **Concurrent file writes / fs lock**: concurrent submits to the same
  `{pos}/{round}/{cat}` directory (and submit-vs-delete races) are guarded only by the DB
  unique constraint — there is no filesystem lock. Consider: lock the parent directory,
  copy current files to a temporary location, write the updates, swap back on success
  (restore originals on failure), then remove the lock. For now the write-before-commit
  order in `api/src/documents.rs::document_submit` keeps disk and DB consistent; a crash
  mid-batch can leave orphan files, which a retry overwrites (the row was never committed).
- **Prod environment setup** (`nivam-ulohy.online` — **separate machine** from test):
  prepare the production environment, evaluate hardware requirements, verify backup and
  restore, and set up checks for handling production downtime. Decisions already made:
  prod is its own machine; the prod database is bootstrapped with a `pg_dump` **from the
  test database**, and "verify" means a correct restore of the test database into the
  production database. Remaining details are revisited when the task is solved. Scope:
  - Provisioning: mirror `docs/setup-test-server.md` on the prod machine — dedicated
    `nivam-prod` user, SSH-key-only auth (no password login), sudo whitelist limited to
    stop/restart of `nivam-api-prod`, own database, `/etc/nivam/api-prod.env` (mode 640,
    root:nivam-prod) with its own `SESSION_SECRET` — never reuse the test one — systemd
    unit, own `DOCUMENT_DIR`, nginx vhost + TLS cert for `nivam-ulohy.online`, deploy
    script separate from `deploy/deploy-test.sh`. Firewall: 22 + 443 only; Postgres
    localhost-only.
  - Hardware: size the dedicated machine — CPU/RAM for API + Postgres + nginx, disk for
    Postgres data + `DOCUMENT_DIR` growth (documents accumulate per volume and year) +
    backup storage; measure current usage on test first.
  - Bootstrap + restore verification: `pg_dump` from the test DB restored into the prod
    DB; verify correctness (per-table row counts, `/api/health`, login, sample document
    list / timeline), then grant the administrator role manually (ADR-004). Thereafter:
    prod `pg_dump` + `DOCUMENT_DIR` tar on their own schedule stored off-machine, with
    periodic restore drills; record RTO/RPO in the prod setup doc.
  - Downtime: planned deploy downtime (service stop during migrate/build, like the test
    deploy) + rollback (`.bak` binary or previous git sha), post-deploy health checks,
    optional nginx maintenance page during deploys; monitoring/alerting does not exist yet —
    decide (e.g. cron `curl /api/health` + mail) and who is alerted.
  - Access list: the explicit, documented enumeration of principals allowed on the prod
    machine — named admins' personal SSH pubkeys (key auth only, no shared accounts), the
    read-only CodeBerg deploy key under `nivam-prod`, sudo limited to the service
    stop/restart commands, env file root-owned 640. Record owner + key fingerprint + date
    per entry in the prod setup doc; review on every personnel change.
- **Show who changed a row (UI)**: today only the change *date* is displayed —
  `round_category_submission_info.updated_on` as "Posledná zmena" on the podklady page
  (`client/src/app/podklady/podklady.html`), plus per-document `updated_on` in
  `round_document_submission`. It would be useful to also show the *user* who made the
  change. When solved: add `updated_by` (and possibly `received_by`) columns FK → `app_user`
  on `round_category_submission_info` (new migration; existing rows NULL → display
  fallback like a dash), set them from the `AppUser` already available in every write
  handler (`api/src/documents.rs` submit/delete, `api/src/round_info.rs` round-info update,
  ADR-004), extend the wire types + podklady/timeline UI to render the username. Decide
  whether `round_document_submission` rows also get `updated_by` (they are rewritten on
  every submit, so the info row may be sufficient).
- **Review git commit process and fixing of already-committed changes via fixup**: review
  the commit process in AGENTS.md §7 together with the user: when
  `git commit --fixup` + `git rebase --autosquash` is appropriate for changes already
  committed on an unpushed feature branch, when separate per-category commits are
  required, and how the agent should ask before any git write.
- **Revisit field parsing**: unify serialization with explicit (parsed) types instead of
  generic strings — "parse, don't validate"
  (https://lexi-lambda.github.io/blog/2019/11/05/parse-don-t-validate/).
  - API: newtypes (`Username`, `Email`, `Phone`, `Title`, …) with `TryFrom<String>` / custom
    `Deserialize`, so an invalid value is unrepresentable inside handlers; replaces the
    hand-written `validate_username` / `validate_contact` / `validate_password`
    (`api/src/users.rs`) at the `Json<T>` boundary. Custom deserialize errors keep the Slovak
    `contact.<field>` messages (ADR-003).
  - Client: merge the validate+convert pairs in `client/src/app/core/pure.ts`
    (`validateContact` + `stringsToContact`, username/password counterparts) into single parse
    functions returning the typed value or a field error.
  - Database: reconsider plain-`text` columns — length limits as `varchar(n)` / `check`, and
    the missing enums: `app_user.state`, `app_user.type`, `app_user_role.role_code` are `text` +
    CHECK mirrored by hardcoded Rust enums (ADR-004 pattern, deliberately not PG enums) — decide
    per column whether a real PG enum, a lookup table, or the Rust-enum pattern is right.
  - Bulk endpoint (`POST /api/users`, docs/008): flatten the per-row 422
    `errors: [{row, field, message}]` array into a single error string incorporating the
    erroneous lines (e.g. „riadky 3, 7: …") — amends the ADR-003 bulk-error shape; open:
    keep all-or-nothing semantics, or import the valid rows and report the skipped ones?
  - ADR when implemented (the type model is an architectural decision).
- **Application configuration**: specify server configuration for identified culprits and
  reasonable limits — this requires first identifying such places within this application
  (e.g. upload size/count limits in `api/src/documents.rs`, request body size and rate limits
  in `api/src/app.rs`, session/activation-token lifetimes, bulk-endpoint row limits in
  `api/src/users.rs`, CSV import file size in the client). Outcome: a config table (env vars
  with defaults, like `api/src/main.rs::main`), the enforcement point per culprit, and
  matching client-side behaviour. ADR if the configuration model itself changes.
