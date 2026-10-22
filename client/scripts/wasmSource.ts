/**
 * The Rust sources the console's wasm module is built from, and their hash.
 *
 * The module is committed rather than built where the console is built (ADR-096), so `gen:wasm`
 * writes this hash beside it and a test recomputes it: a kernel change committed without a rebuild
 * fails there instead of shipping a console that measures curves the old way. Line ends are
 * normalised first, so a Windows checkout and a Linux one agree. Test files are left out: they do
 * not reach the module, and editing one should not ask for a rebuild.
 */
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

/** The crates compiled into the module, from the repository root. */
export const WASM_CRATES = ['core/probe-world', 'core/probe-math', 'core/probe-motion'];
/** Where `gen:wasm` puts the module, from the repository root. */
export const WASM_OUT = 'client/src/wasm/probe-world';
/** The hash file inside {@link WASM_OUT}. */
export const SOURCE_HASH_FILE = 'SOURCE_HASH';

function sourceFiles(root: string, dir: string): string[] {
  return readdirSync(join(root, dir), { withFileTypes: true }).flatMap((entry) => {
    const path = `${dir}/${entry.name}`;
    if (entry.isDirectory()) return entry.name === 'tests' ? [] : sourceFiles(root, path);
    return entry.name.endsWith('.rs') && entry.name !== 'tests.rs' ? [path] : [];
  });
}

/** The hash of the sources under `repoRoot` that the module is built from, hex SHA-256. */
export function sourceHash(repoRoot: string): string {
  const paths = WASM_CRATES.flatMap((crate) => [`${crate}/Cargo.toml`, ...sourceFiles(repoRoot, `${crate}/src`)]).sort();
  const hash = createHash('sha256');
  for (const path of paths) {
    const text = readFileSync(join(repoRoot, path), 'utf8').replace(/\r\n/g, '\n');
    hash.update(`${path}\0${text}\0`);
  }
  return hash.digest('hex');
}
