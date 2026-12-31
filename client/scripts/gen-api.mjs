// Generates src/app/core/api.gen/ from the committed OpenAPI snapshot
// ../api/openapi.json via @hey-api/openapi-ts (docs/011-openapi-codegen,
// config: openapi-ts.config.ts). Do not edit src/app/core/api.gen/* by hand.
//
//   node scripts/gen-api.mjs          # regenerate the committed output (npm run gen:api)
//   node scripts/gen-api.mjs --check  # regenerate to a temp dir and diff against the
//                                     # committed output; fails when stale (npm run check:api)
//
// Refresh the snapshot first after utoipa annotation changes:
//   UPDATE_OPENAPI=1 cargo test openapi_snapshot   (or make api-contract)
import { execFileSync } from 'node:child_process';
import { rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const check = process.argv.includes('--check');
const out = check
  ? join(tmpdir(), `nivam-api-gen-${process.pid}`)
  : join(root, 'src/app/core/api.gen');
const cli = join(root, 'node_modules/@hey-api/openapi-ts/bin/run.js');

try {
  execFileSync(
    process.execPath,
    [cli, '-f', join(root, 'openapi-ts.config.ts'), '-o', out, '--no-log-file'],
    { cwd: root, stdio: 'inherit' },
  );
  if (check) {
    // diff exits 1 on differences -> execFileSync throws -> non-zero exit
    execFileSync('diff', ['-r', join(root, 'src/app/core/api.gen'), out], {
      cwd: root,
      stdio: 'inherit',
    });
    console.log('src/app/core/api.gen is up to date with ../api/openapi.json');
  } else {
    console.log('regenerated src/app/core/api.gen');
  }
} finally {
  if (check) {
    rmSync(out, { recursive: true, force: true });
  }
}
