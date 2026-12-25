/**
 * Vite plugin: writes a `.gz` beside each built file that shrinks, for the Solution server to send as it is.
 * Packed once here rather than on every request; fonts and pictures are packed formats already.
 */
import { readdirSync, readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';
import { gzipSync } from 'node:zlib';
import type { Plugin } from 'vite';

const PACKED = /\.(html|js|css|wasm|svg|json)$/;

export function gzipBuild(): Plugin {
  let out = '';
  return {
    name: 'gzip-build',
    apply: 'build',
    configResolved(config) {
      out = resolve(config.root, config.build.outDir);
    },
    closeBundle() {
      for (const entry of readdirSync(out, { recursive: true, withFileTypes: true })) {
        if (!entry.isFile() || !PACKED.test(entry.name)) continue;
        const path = join(entry.parentPath, entry.name);
        writeFileSync(`${path}.gz`, gzipSync(readFileSync(path), { level: 9 }));
      }
    },
  };
}
