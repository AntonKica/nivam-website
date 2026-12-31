# AGENTS.md — nivam-website

Entry point for anyone (human or agent) working in this repo. Read this first.

## 0. Scope of action

You shall do only what you are asked to, when in doubt, state it and ask explicitly so
that I can clarify for you what to do next.

## 1. Overview

Nivam website: management of POS (predmetová olympiáda) competitions — rounds, categories,
document submissions, timelines.

| Component | Tech | Notes |
|---|---|---|
| `api/` | Rust, axum 0.8, sqlx (Postgres), utoipa | lib+bin split (ADR-002), compile-time SQL (ADR-001); see `docs/architecture.md` |
| `client/` | Angular 22 app (`src/`, `angular.json`) | `npm run build` → `client/dist-ng/browser`, the nginx web root |
| `api/migrations/` | SQL (sqlx-cli) | schema source of truth; see `docs/schema.md` |
| `enums/` | CSV seed files | loaded by `make db-seed` |
| `data/` | `DOCUMENT_DIR` | uploaded competition documents (backed up separately from DB) |
| `deploy/` | shell + systemd + nginx | test server deploy; see `docs/setup-test-server.md` |

## 2. Repo layout

```
├── AGENTS.md            this file
├── Makefile             db-*, api, client targets
├── api/                 Rust API (src/main.rs thin binary + src/lib.rs modules, migrations/, Cargo.toml — ADR-002)
├── client/              Angular 22 app (src/, angular.json); build → dist-ng/browser = nginx web root
├── data/                uploaded documents (DOCUMENT_DIR)
├── docs/                architecture.md, schema.md, NNN-feature/, adr/, setup-test-server.md
├── deploy/              deploy-test.sh
├── enums/               CSV seeds for lookup tables
└── shell.nix            dev shell: sqlx-cli, sqlite, python (openpyxl, pandas)
```

## 3. Style

### Rust (`api/`)

- `cargo fmt` defaults — **no `rustfmt.toml`**; do not add one without an ADR.
- `cargo clippy --all-targets -- -D warnings` must pass — required for all new/changed code.
- No `.unwrap()` in HTTP handlers; map errors to `ApiError` (`api/src/error.rs`, ADR-003:
  JSON `{code,message}` error bodies, plain payloads on success).
- Log via `tracing` (`api/src/logging.rs::init_subscriber`, level from `RUST_LOG`, default
  `info`). The `logging::log_errors` middleware logs every 4xx/5xx with `user_id` when
  logged in; DB errors log sqlstate/constraint/table/column (`error.rs`), fs errors log
  the path (`documents.rs`), failed logins log the attempted username — never the
  password (`auth.rs`).
- Every route carries `#[utoipa::path]` and is registered in `ApiDoc`.
- SQL: use compile-time-checked `sqlx::query!` / `query_as!` macros whenever possible.
  Runtime `sqlx::query` only for whitelisted dynamic table names (`enum_lookup`, `code_exists`).
  Builds need the sqlx `macros` feature plus either `DATABASE_URL` at compile time or a
  committed `.sqlx/` offline cache (`cargo sqlx prepare`; see ADR-001).
- Role-based access (ADR-004, `docs/004-roles/`): hardcoded `Role` enum +
  `app_user_role`/`app_user_role_category` join tables; write-route handlers take `AppUser`
  (roles resolved per request) and guard with `is_admin()` / `can_manage_documents(pos, cat)`
  → 403 `forbidden`; all GET routes except `/api/me` are anonymous.

### Client (`client/`)

- `client/` is the **Angular 22 workspace** (standalone components, zoneless; `src/`,
  `angular.json`); `npm run build` → `client/dist-ng/browser`, the nginx web root. The
  vite + alpinejs + htmx app was removed at cutover (2026-12-27); all 6 pages are
  routed components in `src/app/<page>/` (see `docs/003-client/`).
- Prettier: `.prettierrc` + `format` / `format:check` scripts scoped to `src/` — user
  decision 2026-12-26; this overrides the earlier "no formatter without ADR" rule for
  those paths only.
- Pure DOM-free logic (filename regex/parsing, validation, name generation, date
  formatting, timeline bucketing) lives in `client/src/app/core/pure.ts` (ported from
  the removed vite app); vitest covers it via `src/**/*.spec.ts` (`npm test`).
- Typed API client for all `/api` routes: `client/src/app/core/api.service.ts`
  (`HttpClient`, provided via `provideHttpClient(withFetch())` in `app.config.ts`)
  with wire types in `api.models.ts` and pure wire-format helpers in `api-wire.ts`
  (re-exported by the service). Wire types are GENERATED from the committed OpenAPI
  snapshot `api/openapi.json` by `@hey-api/openapi-ts` (docs/011, ADR-005):
  `src/app/core/api.gen/` is generated (do not edit; `npm run gen:api`), and
  `api.models.ts` is the thin alias/adaptor layer over it — after changing utoipa
  annotations run `UPDATE_OPENAPI=1 cargo test openapi_snapshot` then `npm run gen:api`
  (or `make api-contract`); `npm run check:api` and the `openapi_snapshot` test fail
  when either side is stale. `ng serve` proxies `/api` → `127.0.0.1:3000` via
  `client/proxy.conf.json`. Pages are routed standalone components in
  `client/src/app/<page>/` (view-model logic in pure sibling modules + vitest specs;
  routes in `app.routes.ts`).
- Build identification (`docs/005-build-identification/`): `api/build.rs` embeds
  `git describe --tags --always --dirty` + UTC `YYYYMMDDHHMM` into the binary, exposed
  via `GET /api/health` (`{status, version, git, built, build}`); the client runs
  `scripts/gen-version.mjs` via the `prebuild`/`prestart`/`pretest`/`prewatch` npm
  scripts to generate the gitignored `src/app/core/version.ts` (`CLIENT_BUILD`), shown
  in the root-component footer.

### Docs stay in sync

- Every committed change must update the affected docs in the same commit:
  routes/behavior → `docs/NNN-feature/` + `docs/architecture.md`,
  schema → `api/migrations/` + `docs/schema.md`,
  tooling/style/env → this `AGENTS.md`.
- Verify the change against these files before committing; add/remove/update as needed.

### Dependency documentation

- Prefer reading dependency sources directly under
  ~/.cargo/registry/src/ matching the version in Cargo.lock.
- Use cargo doc --no-deps for own-crate docs only; do not run
  plain cargo doc (slow, rebuilds all dependencies).
- Use https://docs.rs/<crate>/<version>/ only for crates not
  present locally, with the version pinned to Cargo.lock.

## 4. Tooling & commands

```bash
# environment
nix-shell                       # provides sqlx-cli, psql-less sqlite, python; rust from system

# build / format / lint / test (api)
cd api
cargo build                     # add --release for server (CARGO_TARGET_DIR on server)
cargo fmt --check               # or cargo fmt to apply
cargo clippy --all-targets -- -D warnings
cargo test                      # or from repo root: make test-api (sets DATABASE_URL);
                                #   includes the openapi_snapshot freshness test (docs/011)
UPDATE_OPENAPI=1 cargo test openapi_snapshot   # refresh api/openapi.json after utoipa
                                #   annotation changes (or: make api-contract)

# database (from repo root; DATABASE_URL default in Makefile)
make db-setup                   # clean + migrate + seed (destructive)
make db-migrate                 # sqlx migrate run --source api/migrations
make db-seed                    # load enums/*.csv via psql \copy
make db-revert                  # revert last migration
make db-clean                   # drop schema public cascade
make db-create-test             # one-time: grant CREATEDB to the DATABASE_URL user (needed by #[sqlx::test])
make test-api                   # characterization tests; each test gets a fresh migrated DB
make api-contract               # refresh api/openapi.json + regenerate client wire types (docs/011)
make api-contract-check         # fail when the snapshot / generated types are stale

# run
make api                        # cargo run, DATABASE_URL + DOCUMENT_DIR set
make api-watch                  # cargo watch -x run
make client                     # ng serve (Angular app in client/)
cd client
npm start                       # ng serve (proxies /api -> 127.0.0.1:3000 via proxy.conf.json)
npm run build                   # Angular build -> client/dist-ng/browser (nginx web root)
npm test                        # vitest: src/**/*.spec.ts
npm run format:check            # prettier check (src/ only)
npm run gen:api                 # regenerate src/app/core/api.gen/ from ../api/openapi.json (docs/011)
npm run check:api               # fail when src/app/core/api.gen/ is stale vs ../api/openapi.json
```

API env vars (all optional, defaults in `api/src/main.rs` `main()`):

| Var | Default | Purpose |
|---|---|---|
| `DATABASE_URL` | `postgres://nivam_website_user@localhost/nivam_website_local` | Postgres |
| `DOCUMENT_DIR` | `../data/pos-documents` | upload destination |
| `API_BIND` | `127.0.0.1:3000` | listen address |
| `SESSION_SECRET` | insecure dev fallback (warns) | cookie signing key — **must be set in prod** |
| `RUST_LOG` | `info` | tracing env-filter level (`trace` for per-request debugging) |
| `CORS_ALLOWED_ORIGINS` | empty = no cross-origin access | comma-separated allowed CORS origins (backlog item 4; never `*`) |

### Agent tooling

- Linux shell (bash), git, cargo/rust (system toolchain), node/npm (client), sqlx-cli, psql.
- `nix-shell` additionally provides sqlite and python3 with openpyxl + pandas — useful for
  inspecting `.xlsx`/CSV seeds in `enums/` and `data/`.
- Agents may use these freely for inspection and scripting; changes to the repo still go
  through the workflow in §6.

### Extending agent tooling

- Use only the tools already in your disposal — and use them to their fullest
  capabilities before asking for more.
- If a tool would greatly help and simplify a task solution, you may request adding it,
  with justification of why the existing tools are insufficient.
- The user may install the requested tool or deny the request.
- Priority is to minimize the tools required for executing tasks — do not accumulate tools.

## 5. Docs

| Location | Content |
|---|---|
| `AGENTS.md` | this file: style, tooling, workflow |
| `docs/architecture.md` | system architecture, crate-level dependency rationale |
| `docs/schema.md` | DB schema (from `api/migrations/`) |
| `docs/NNN-feature/` | per-feature docs (behavior, endpoints, edge cases) |
| `docs/adr/xxx-*.md` | architectural decision records (created when an architectural decision needs recording) |
| `docs/backlog.md` | recorded future considerations (ApiError, tracing, submit ordering, CORS, roles) |
| `docs/setup-test-server.md` | one-time test server provisioning (Arch) |

Living docs reference **module paths** (`api/src/auth.rs`), never line numbers.

## 6. Feature development workflow

Each feature is developed on its own branch and merged into `main`.

**Branch & release model**: long-lived branches `main` (development), `test` and `prod`
(what is deployed to the test/prod servers). Releases into an environment are
controlled by **tags**, not branch heads: `test-YYYYMMDD-N` deploys to the test server,
`prod-vX.Y.Z` to prod. Deploy scripts check out the newest tag of their environment
(or an explicitly given tag) instead of pulling a branch. Rollback = check out the
previous tag.

Per task:

1. **Branch** — before anything else, create a feature branch from current `main`:
   `git switch -c feat/NNN-short-name` (`NNN` = the feature's number, matching
   `docs/NNN-feature/`). All work for the feature — code, tests, docs, ADR — happens
   on this branch.
2. **Describe** — the user describes the task: goal, constraints, edge cases.
3. **Propose** — the agent proposes the design before writing code: affected modules
   (`api/src/...`, `client/src/app/...`), schema changes (`api/migrations/`), tests,
   and docs (`docs/NNN-feature/`, `architecture.md`, `schema.md`, `AGENTS.md`). An ADR
   (`docs/adr/`) is part of the proposal whenever the change is an architectural
   decision (data model, auth/role model, crate structure, error contract).
4. **Review** — user reviews and changes the proposal; open questions resolved. No code
   before approval.
5. **Implement** — code, tests, and docs in the same commit(s), atomic per category (§7).
6. **Verify** — before every commit: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
   `make test-api` for api changes (includes the `openapi_snapshot` freshness test);
   `npm test`, `npm run build`, `npm run format:check`, `npm run check:api` for
   client changes.
7. **Approve & merge** — user approves; rebase the branch onto the latest `main`
   (keeps history linear; every branch commit is buildable on its own per §7, so the
   rebase + merge is always safe), merge into `main`, delete the branch. Never push
   unless explicitly asked. To release: merge `main` into `test` and tag
   `test-YYYYMMDD-N` (deploy to test server); for prod, merge `test` into `prod` and tag
   `prod-vX.Y.Z`. Tags are annotated, created on the env branch, and pushed — never tag
   `main` directly (index `N` starts at 1 and increments per day):
   ```bash
   git switch test && git merge main
   git tag -a "test-$(date +%Y%m%d)-1" -m "deploy to test" && git push origin test "test-$(date +%Y%m%d)-1"
   # prod:
   git switch prod && git merge test
   git tag -a prod-v1.2.3 -m "release 1.2.3" && git push origin prod prod-v1.2.3
   ```
   The deploy script picks the newest env tag by creatordate (or an explicit tag argument
   for rollback) — see `deploy/deploy-test.sh` and `docs/setup-test-server.md` §9.

Interaction loop per task: branch → task described → solution proposed → review →
resolve → implement → verify → approve → merge → next task.

## 7. Commits

- Conventional Commits 1.0.0: `<type>[optional scope]: <description>`
  — imperative mood, lowercase, no trailing period.
- Types: `feat fix docs refactor test chore style perf build ci`
- Scope (optional): `api client docs db deploy ...`
- Breaking change: `feat(api)!: ...` and/or a `BREAKING CHANGE:` footer.
- Footers allowed per spec (`Signed-off-by`, `Co-Authored-By`, ...).
- Always commit with `-s` (equivalent to `--signoff`) so git appends the
  `Signed-off-by:` trailer.
- Stage only the specific files you changed — never `git add *` / `git add -A`;
  review `git status` first and add files by name.
- Keep commits atomic by category: functional (behavior) changes, refactoring, and
  formatting/lint fixes go into separate commits — never mix them into one commit.
- Every commit must leave the repo in a consistent, buildable state: verify
  (`cargo build` / `cargo clippy --all-targets -- -D warnings` / `cargo fmt --check` /
  `make test-api`) before committing, and test each commit individually when splitting
  a change into several commits — stash uncommitted changes first (`git stash -u`) so the
  verification runs against the committed state, not the working tree, then `git stash pop`.
- Agent-generated commits append generator + model name as footers:
  `Generated by Mistral Vibe (<model>).` and `Co-Authored-By: Mistral Vibe <vibe@mistral.ai>`.
- `<model>` is resolved at commit time, never hardcoded: take `$VIBE_ACTIVE_MODEL` if set,
  else `active_model` from `$VIBE_HOME/config.toml` (default `~/.vibe/config.toml`), then map
  that alias to the actual model via the `name` field of the matching `[[models]]` entry
  (alias ≠ name, e.g. `mistral-large` → `mistral-large-4-0`).
- **Cross-check before committing**: the config file can be stale relative to the running
  session (e.g. model switched mid-session). Verify the resolved model against the session's
  actual model name (stated in the agent's system prompt); on mismatch, the session model
  wins — do not commit with a footer that names a different model than the one that ran.
  (Lesson from feat/011: footers initially recorded `mistral-large-4-0` while the session
  ran `mistral-5-flash`; fixed by rewording.)

## 8. Deploy

Test server `test.nivam-ulohy.online`: `deploy/deploy-test.sh` checks out the newest `test-*`
tag (or the tag passed as an argument) instead of pulling a branch, then rsyncs + restarts
`nivam-api-test`. Provisioning: `docs/setup-test-server.md`. Prod (`nivam-ulohy.online`) runs
on a **separate machine** — its own service/env/database, deployed the same way from `prod-*`
tags; never reuse the test `SESSION_SECRET` or database.
