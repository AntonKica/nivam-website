# 005 — Build identification

Every build (API binary, client bundle) carries an identifier so it is verifiable which
build is running/served. Both sides embed `git describe --tags --always --dirty` plus a
UTC build timestamp `YYYYMMDDHHMM`; the full build id is `{git}-{built}`.

## API

- `api/build.rs` (auto-detected build script, no extra dependencies) sets
  `NIVAM_GIT_DESCRIBE` (`git describe --tags --always --dirty`; `"unknown"` when git
  metadata is absent, e.g. a source tarball) and `NIVAM_BUILD_TS` (UTC now as
  `YYYYMMDDHHMM`, computed with a small civil-from-days conversion so no chrono
  build-dependency is needed). No `rerun-if-changed` directives on purpose: the script
  re-runs whenever any package file changes, keeping the `-dirty` suffix correct.
- `app.rs::health` (`GET /api/health`) returns
  `{status, version, git, built, build}` — `version` = `CARGO_PKG_VERSION`,
  `build` = `{git}-{built}`; `option_env!` falls back to `"dev"` if unset.
- Server deploys build from the repo checkout, so `git` reflects the checked-out tag
  (once tagging lands, backlog item "standardise tagging"); local builds report the
  short sha, plus `-dirty` on a modified working tree.

## Client

- `client/scripts/gen-version.mjs` (node, no deps) writes the gitignored
  `client/src/app/core/version.ts` exporting
  `CLIENT_BUILD = { version, git, built, id }` (`version` from `package.json`).
  It runs automatically via the `prebuild` / `prestart` / `pretest` / `prewatch` npm
  scripts, so `npm run build`, `npm start`, `npm test`, `npm run watch` always have a
  fresh file. The file is also in `.prettierignore` (emitted code is prettier-compatible
  anyway).
- The root component footer (`app.html` / `app.css`) renders `v{version} · {id}`.

## Tests

- API: `tests.rs::health_ok` asserts the new fields, the 12-digit `built`, and
  `build == "{git}-{built}"`.
- Client: `src/app/app.spec.ts` asserts `App` exposes `CLIENT_BUILD`, `id` composes
  `git-built`, `built` matches `YYYYMMDDHHMM`, and the real `app.html` template binds
  `{{ build.id }}` / `{{ build.version }}` (raw import — plain vitest has no Angular
  resource plugin, so TestBed cannot resolve `templateUrl`; the spec needs
  `import '@angular/compiler'` for JIT).
