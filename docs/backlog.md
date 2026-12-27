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
- **Prod environment setup** (`nivam-ulohy.online` — same device as test, AGENTS.md §8):
  prepare the production environment, evaluate hardware requirements, verify backup and
  restore (this time test → prod), and set up checks for handling production downtime.
  Checklist / open questions when this becomes a task:
  - Isolation from test: separate database, `/etc/nivam/api-prod.env` with its own
    `SESSION_SECRET` (never reuse the test one), systemd unit `nivam-api-prod` on port
    3001, own `DOCUMENT_DIR`, nginx vhost + TLS cert for the prod domain, deploy script
    separate from `deploy/deploy-test.sh` (pattern: `docs/setup-test-server.md`).
  - Hardware: CPU/RAM headroom for API + Postgres + nginx shared with test on one device; disk
    sizing for Postgres data + `DOCUMENT_DIR` growth (documents accumulate per volume and
    year) + backup storage; measure current usage on test first.
  - Backups: prod `pg_dump` + `DOCUMENT_DIR` tar on their own schedule (test has the daily
    script, §10 of the setup doc), stored off-device; restore drill — restore a backup into
    a scratch DB, verify row counts + `/api/health` + login, record RTO/RPO.
  - Downtime: planned deploy downtime (service stop during migrate/build, like the test
    deploy) + rollback (`.bak` binary or previous git sha), post-deploy health checks,
    optional nginx maintenance page during deploys; monitoring/alerting decision — none
    exists today (e.g. cron `curl /api/health` + mail) and who gets alerted.
  - Data start: fresh prod DB + seeds + first admin user + manual administrator grant
    (ADR-004, see setup doc), or `pg_dump` migrated from test excluding `app_user`? Decide.
  - Access: ssh key list, deploy key, env-file permissions (640 root:prod-user), Postgres
    localhost-only, firewall rules.
