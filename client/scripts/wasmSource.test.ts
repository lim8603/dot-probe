import { readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { expect, test } from 'vitest';

import { SOURCE_HASH_FILE, WASM_OUT, sourceHash } from './wasmSource.ts';

const root = fileURLToPath(new URL('../..', import.meta.url));

test('the committed wasm module was built from the kernel sources as they are now', () => {
  const built = readFileSync(join(root, WASM_OUT, SOURCE_HASH_FILE), 'utf8').trim();
  expect(built, 'the kernel changed since the module was built: run `npm run gen:wasm` and commit').toBe(
    sourceHash(root),
  );
});
