/**
 * `npm run gen:wasm`: builds the curve kernel's wasm module into `src/wasm/probe-world` and writes
 * the hash of the sources it was built from. Both are committed (ADR-096). Needs `wasm-pack` and
 * the `wasm32-unknown-unknown` target.
 */
import { execFileSync } from 'node:child_process';
import { rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { SOURCE_HASH_FILE, WASM_OUT, sourceHash } from './wasmSource.ts';

const root = fileURLToPath(new URL('../..', import.meta.url));
const out = join(root, WASM_OUT);

execFileSync(
  'wasm-pack',
  ['build', 'core/probe-world', '--target', 'web', '--release', '--no-pack', '--out-dir', out, '--out-name', 'probe_world', '--features', 'wasm'],
  { cwd: root, stdio: 'inherit' },
);
// wasm-pack ignores its whole output by default; this output is committed.
rmSync(join(out, '.gitignore'), { force: true });
writeFileSync(join(out, SOURCE_HASH_FILE), `${sourceHash(root)}\n`);
