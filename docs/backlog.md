# Backlog — recorded future considerations

Not scheduled; each item becomes its own task (propose → review → implement) and, where
architectural, gets an ADR in `docs/adr/`. Resolved items are removed here and live in git
history + `docs/adr/` (ADR-001/002/003/004) + `docs/architecture.md`.

- **User management (admin UI)**: lifecycle of `app_user` — create/edit/deactivate users and
  assign roles (incl. pos/category scope) behind the administrator role. Until then, user
  management on the test server is done by direct DB edits (see `docs/setup-test-server.md`).
  The role model itself is done (ADR-004); this item blocks the CSV import item below.
- **CSV import**: two viable options, to be refined per import target (gated by the role
  model, ADR-004):
  - *Option 0 — ops-side*: script / `examples/` binary + `psql \copy` (like
    `make db-seed`). Best for one-off loads (initial user list — organisers are stable,
    their data is not maintained by this app).
  - *Option 1 — in-app, role-gated*: client parses CSV (pure helper in
    `client/src/app/core/pure.ts`, vitest-covered; xlsx converted offline) → editable
    preview grid with local format checks (on blur/submit, never per keystroke) → one
    JSON POST → API validates all rows (pure fn, no DB), 422 with per-row
    `{row, field, message}` on any invalid row, else inserts in a single transaction
    (unique violations → 409). All-or-nothing; per-row errors mapped back onto grid rows.
    Best for the recurring annual import (e.g. competition dates → `pos_round_category`).
  - CSV-only in-app. Passwords never come from CSV. Client validation is advisory only;
    the API is the single authoritative validator (no duplicated semantic rules).
  - Deferred, separate feature: user contacts (mail/phone/address) — schema + import,
    read-only in-app, data owned externally.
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
- **Standardise tagging**: the tag convention exists only in `AGENTS.md` §6/§8
  (`test-YYYYMMDD-N`, `prod-vX.Y.Z`) — current practice has **no tags at all** (repo has zero
  tags; `deploy/deploy-test.sh` still does `git pull` on the branch head and rolls back via
  `git checkout <prev-sha>`). When this becomes a task: confirm or amend the convention,
  create the initial tags for what is currently deployed, switch the deploy scripts to
  tag checkout (newest env tag or explicit argument), document the convention in one
  canonical place (AGENTS.md + deploy script header), and consider protecting release tags.
- **Build identification**: neither the API nor the client build carries an identifier, so it
  is hard to verify which build is actually running (or served to the browser). Proposal:
  - API: `/api/health` returns `{status, version, git_sha, built_at}` — `CARGO_PKG_VERSION`
    plus the git sha / build time injected at build time (e.g. `option_env!("GIT_SHA")` set
    by the deploy script from the checked-out tag, fallback `"dev"` locally).
  - Client: footer (or header) in `client/src/app/app.html` shows the client build
    identifier — a generated `version.ts` (prebuild script writing package version + git
    sha/tag into `client/src/`), so it is verifiable from the browser without calling the
    API; the API version is visible via `/api/health`.
  - Tests: health response shape includes the new fields; client spec asserts the footer
    renders the identifier.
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
