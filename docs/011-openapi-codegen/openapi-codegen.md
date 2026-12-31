# 011 — OpenAPI → TypeScript codegen for client wire types

Status: **implemented** (2026-12-31, branch `feat/011-openapi-codegen`). Backlog source:
`docs/backlog.md` → "OpenAPI → TypeScript codegen for the client" (deferred 2026-12-29,
revisited on user request). ADR: `docs/adr/005-openapi-codegen.md`.

## Goal

Eliminate hand-maintained drift between the API contract (utoipa `ApiDoc`,
`api/src/app.rs`) and the client wire types (`client/src/app/core/api.models.ts`).
Before this feature a server shape change did **not** break the client build — drift
surfaced only at runtime. Now server shape changes become client **compile errors**,
and the generated types are reviewable as git diffs.

## Decisions (user, 2026-12-31)

1. **Tool: `@hey-api/openapi-ts`** (types-only via the `@hey-api/typescript` plugin).
   Originally proposed as `openapi-typescript`, switched during implementation (user
   decision): all its versions declare `peer typescript ^5.x`, conflicting with the
   project's TS ~6.0.2 (npm ERESOLVE; overrides cannot widen peer ranges), and npm flags
   the package as **maintenance-mode** (no updates/security fixes). `@hey-api/openapi-ts`
   0.99.0 explicitly supports TS 6 and is actively maintained. swagger-codegen-cli
   rejected earlier: Java toolchain + generates an HTTP layer that would collide with
   the hand-written `HttpClient` service, the custom multipart `FormData` builder and
   the ADR-003 error mapping.
2. **`api.models.ts` stays as a thin alias/adaptor layer** over the generated files —
   existing import sites across pages/services do not change.
3. **Snapshot at `api/openapi.json`** (committed); the codegen config references it via
   the relative path `../api/openapi.json`.
4. **Service layer stays hand-written**: `api.service.ts` (thin `HttpClient` methods) and
   `api-wire.ts` (multipart `FormData`, error-body helpers) are not generated.
5. **Snapshot test in `api/src/app.rs`** next to `ApiDoc` (review decision).
6. **Schemas-only consumption** (review decision): the generated operation/`paths` types
   are not consumed — see "Paths types — considered and deferred" below.

## Design (as built)

### API side

- Plain `#[test]` `openapi_snapshot` in `api/src/app.rs` (no DB needed): serializes
  `ApiDoc::openapi()` with `serde_json::to_string_pretty` (deterministic).
  - `UPDATE_OPENAPI=1` set → rewrite `api/openapi.json`.
  - otherwise → compare against the committed file; on mismatch fail with
    "run UPDATE_OPENAPI=1 cargo test openapi_snapshot".
- Contract documentation lives in **Rust doc comments** on the serde structs/fields —
  utoipa emits them as OpenAPI `description`, so they land as JSDoc in the generated TS
  (date formats, `password_hash` plaintext, null semantics, …).
- **`#[schema(required)]` rule**: serde always serializes `Option` fields as explicit
  `null`, and the client contract always sends keys that the old hand-written types
  declared required-nullable. Such fields are marked `#[schema(required)]` so the
  generated types keep the required-nullable shape (responses: `contact`, `created_by`,
  `chairman` in responses, all date `Option`s, all `ContactInfo` fields; requests:
  `RoleMappingEntryRequest.chairman`, `RoundInfoUpdate.distributed_on`). Serde stays
  lenient on missing keys; the spec is deliberately stricter (documented per field).
  Genuinely optional request keys (`UpdateMeRequest.contact`, `CreateUserRequest.contact`)
  stay optional.
- utoipa `chrono` feature enabled: `NaiveDate` maps to `string`/`format: date` natively;
  the old `value_type = String` override on `Option<NaiveDate>` had dropped nullability
  from the spec (fixed in commit `fix(api): round-info update schema nullability…`).

### Client side

- devDependency `@hey-api/openapi-ts` (exact-pinned 0.99.0), config
  `client/openapi-ts.config.ts`: input `../api/openapi.json`, output
  `src/app/core/api.gen/`, plugins `['@hey-api/typescript']` (types-only).
- Generated (committed, do not edit): `src/app/core/api.gen/types.gen.ts` +
  `index.ts`. Flat `export type X = {...}` per schema with JSDoc from the Rust doc
  comments; enums arrive as string unions (`Role`, `UserState`, `UserType`).
- `client/scripts/gen-api.mjs` (pattern follows `gen-version.mjs`):
  - `npm run gen:api` — regenerate `src/app/core/api.gen/`.
  - `npm run check:api` — regenerate to a temp dir and `diff -r` against the committed
    output; fails when stale.
- `src/app/core/api.gen/` is listed in `.prettierignore` (generated formatting).
- `api.models.ts` is the alias/adaptor layer: identical names re-exported from
  `./api.gen/index`, renamed ones aliased (`RoleCode = Role`, `RoundInfo =
  RoundInfoResponse`, `RoundInfoListRow = RoundInfoRow`, `RoleAssignmentRow =
  RoleAssignmentResponse`, `TerminovnikCell = Cell`, `TerminovnikCategoryRow =
  CategoryRow`, `TerminovnikPosGroup = PosGroup`). Shapes **without** an OpenAPI schema
  stay hand-written there: enum lookup rows (`PosRow`, `RoundRow`, `CodeNameRow`,
  `PosCategoryRow` — `enum_lookup` returns `Vec<serde_json::Value>`), `SubmitMeta`
  (multipart metadata is not in the spec), `UserAction`. `ContactInfo` stays defined in
  `pure.ts` (canonical shared shape; the generated one is structurally identical thanks
  to the required flags).

### Workflow (per API contract change)

1. Edit the Rust struct/handler + utoipa annotations (+ doc comments, `#[schema(required)]`
   where the client contract requires the key).
2. `make api-contract` (or: `UPDATE_OPENAPI=1 cargo test openapi_snapshot` then
   `npm run gen:api`) → refreshes `api/openapi.json` + `src/app/core/api.gen/`.
3. Review the diffs; fix the alias layer + any compile errors in service/pages — now
   compiler-enforced.
4. Commit api + client + both generated artifacts atomically (one contract commit).

### Verification gates

- `cargo test` includes the snapshot equality test (runs under `make test-api`; the
  test itself needs no DB).
- `npm run check:api` fails on a stale `src/app/core/api.gen/`.
- `make api-contract-check` runs both.
- Existing gates unchanged: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`,
  `make test-api`, `npm test`, `npm run build`, `npm run format:check`.

## Affected files (as built)

| File | Change |
|---|---|
| `api/openapi.json` | **new**, committed snapshot of `ApiDoc::openapi()` |
| `api/src/app.rs` | **mod**: `openapi_snapshot` test (end of file); `HealthResponse` doc |
| `api/src/*.rs` | **mod**: contract doc comments on serde structs; `#[schema(required)]` flags; `RoundInfoUpdate` chrono mapping |
| `api/Cargo.toml` | **mod**: utoipa `chrono` feature |
| `client/src/app/core/api.gen/` | **new**, generated + committed (`types.gen.ts`, `index.ts`) |
| `client/openapi-ts.config.ts` | **new**, codegen config |
| `client/scripts/gen-api.mjs` | **new**, `gen:api` / `check:api` driver |
| `client/src/app/core/api.models.ts` | **mod**: thin alias/adaptor layer over `api.gen/` |
| `client/package.json` / `package-lock.json` | **mod**: `@hey-api/openapi-ts` devDep + `gen:api` / `check:api` scripts |
| `client/.prettierignore` | **mod**: ignore `src/app/core/api.gen/` |
| `client/src/app/core/api.service.ts`, `api-wire.ts` | unchanged (hand-written HTTP layer) |
| `Makefile` | **mod**: `api-contract`, `api-contract-check` targets |
| `AGENTS.md` | **mod**: §3 client style, §4 commands, §6 verify list |
| `docs/architecture.md`, `docs/003-client/responsibility-map.md` | **mod**: codegen description |
| `docs/backlog.md` | **mod**: item removed |
| `docs/adr/005-openapi-codegen.md` | **new** |
| `docs/011-openapi-codegen/openapi-codegen.md` | **new** (this file) |

No DB schema changes. No CI (none exists); gates are local, per AGENTS.md §6.

## Paths types — considered and deferred (review 2026-12-31)

Question raised in review: since schemas are generated, why not `paths` too? Findings:

1. **Types-only generation eliminates nothing.** Consuming operation/`paths` types in the
   hand-written service only makes annotations more verbose — URL strings and methods
   stay hand-written. Generated paths remove hardcoded URLs only together with a client
   runtime (fetch-style typed path keys) — a separate tool + paradigm decision (Angular
   `HttpClient` / Observables / `firstValueFrom` at all call sites today).
2. **The spec under-describes operations**, so generated operation types would be wrong
   until the Rust annotations are extended: `document_submit` has no `request_body`
   (custom multipart + `metadata` JSON field), `document_delete` carries a DELETE body
   (semantics undefined per RFC 7231/9110), action POSTs send `{}` with no `request_body`
   declared.
3. Runtime concerns no types capture either way: `encodeURIComponent` path params,
   multipart field ordering, central ADR-003 error mapping (`api-wire.ts`), domain method
   names hiding URL structure from pages.

Decision: 011 consumes **schemas only**. A future typed-paths step would first extend the
utoipa annotations to fully describe request bodies, then evaluate a fetch-based client
in its own ADR. (The generated `types.gen.ts` already contains the operation types, so
that future step needs no tooling change.)

## Out of scope

- Generating the service/HTTP layer.
- Runtime request/response validation from the schema.
- CI integration.
- Any change to the error contract (ADR-003 untouched).

## Notes

- Pre-existing, not fixed here (out of scope): `npx tsc --noEmit -p tsconfig.spec.json`
  reports 2 excess-property errors in `pure.spec.ts` (`isAdmin` literals with `pos_code`);
  they exist on the base commit too — vitest does not typecheck specs and the required
  gates (`npm test`, `npm run build`) pass.
