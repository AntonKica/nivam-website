// Codegen config for the client wire types (docs/011-openapi-codegen).
// Input is the committed OpenAPI snapshot ../api/openapi.json (refresh with
// UPDATE_OPENAPI=1 cargo test openapi_snapshot, or make api-contract).
// Types-only: the HTTP layer stays hand-written in src/app/core/api.service.ts
// and api-wire.ts. Regenerate with `npm run gen:api`; verify freshness with
// `npm run check:api`.
import { defineConfig } from '@hey-api/openapi-ts';

export default defineConfig({
  input: '../api/openapi.json',
  output: 'src/app/core/api.gen',
  plugins: ['@hey-api/typescript'],
});
