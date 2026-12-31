# ADR-005: OpenAPI → TypeScript codegen for client wire types

- Status: accepted (2026-12-31)
- Context: the client wire types (`client/src/app/core/api.models.ts`) were hand-maintained
  mirrors of the serde structs annotated with utoipa (`api/src/*.rs`, `ApiDoc` in
  `api/src/app.rs`). The API already serves `/api-docs/openapi.json` + Swagger UI, but the
  client build never consumed them. A server shape change therefore did not break the
  client build — drift between the two sides surfaced only at runtime. A 2026-12-29
  decision deferred codegen ("stay hand-written for now"); revisited 2026-12-31 as the
  API keeps growing (docs/007…010 added ~15 routes since).
- Decision:
  - **`@hey-api/openapi-ts`** (exact-pinned devDependency, types-only via the
    `@hey-api/typescript` plugin, config `client/openapi-ts.config.ts`) generates
    `client/src/app/core/api.gen/` from the **committed snapshot** `api/openapi.json`.
    Tool switched from the originally proposed `openapi-typescript` during implementation
    (user decision 2026-12-31): its peer range `typescript ^5.x` conflicts with the
    project's TS ~6.0.2 (npm ERESOLVE, not fixable via overrides) and the package is in
    maintenance mode (no updates/security fixes); `@hey-api/openapi-ts` supports TS 6
    explicitly and is actively maintained.
  - The snapshot is produced by a plain `#[test]` `openapi_snapshot` in `api/src/app.rs`
    (no DB) serializing `ApiDoc::openapi()` with `serde_json::to_string_pretty`;
    `UPDATE_OPENAPI=1` rewrites the file, otherwise the test asserts equality with the
    committed snapshot.
  - `api.models.ts` remains as a **thin alias/adaptor layer** (re-exports + renamed
    aliases) so existing import sites and the shapes shared with `pure.ts` are unchanged.
    Only the schema types are consumed, not the generated operation/`paths` types.
  - `api.service.ts` and `api-wire.ts` stay **hand-written**: the multipart `FormData`
    builder and the ADR-003 error mapping are custom and not expressible in generated
    code.
  - Contract documentation lives in **Rust doc comments** on the serde structs (utoipa →
    OpenAPI `description` → JSDoc in the generated file).
  - **`#[schema(required)]` rule**: fields serde always serializes as explicit `null`
    (and request keys the client contract always sends) are marked required in the schema,
    so generated types keep the required-nullable shape of the previous hand-written
    types; serde stays lenient on missing keys. utoipa's `chrono` feature maps
    `NaiveDate` natively (a previous `value_type` override had dropped nullability).
  - Freshness is enforced by **local gates** (no CI exists): the snapshot test in
    `cargo test` / `make test-api`, and `npm run check:api` (regenerate to a temp dir +
    `diff -r`, driver `client/scripts/gen-api.mjs`). Makefile targets `api-contract`
    (refresh both) and `api-contract-check` (verify both).
- Rationale: types-only codegen keeps the hand-written HTTP layer (HttpClient methods,
  multipart submit, error helpers) intact while making shape drift a compile error.
  A committed snapshot (vs. fetching a live server) is deterministic, reviewable as a
  git diff, and works offline. Alternatives rejected: hand-written types (status quo —
  runtime-only drift detection), swagger-codegen-cli (Java toolchain + generates an HTTP
  layer that would collide with the existing service), `openapi-typescript` (peer
  conflict with TS 6 + maintenance mode), full service generation (cannot express the
  custom multipart/error handling), live-fetch codegen (requires a running API,
  non-deterministic input). `paths` operation types deliberately not consumed: types-only
  generation removes no hand-written code and the spec under-describes the
  submit/delete/action request bodies — see `docs/011-openapi-codegen/` "Paths types —
  considered and deferred".
- Consequences:
  - New committed files: `api/openapi.json`, `client/src/app/core/api.gen/`,
    `client/openapi-ts.config.ts`, `client/scripts/gen-api.mjs`,
    `docs/adr/005-openapi-codegen.md`, `docs/011-openapi-codegen/`.
  - `api.models.ts` is an alias/adaptor layer; `api.service.ts` / `api-wire.ts` keep their
    structure with signatures referencing the aliased generated types.
  - Every API contract change follows: edit utoipa annotations → `make api-contract` →
    fix compile errors → commit all together (see `docs/011-openapi-codegen/`).
  - AGENTS.md §3/§4/§6, `docs/architecture.md`, `docs/003-client/responsibility-map.md`
    updated; the backlog item is removed.
