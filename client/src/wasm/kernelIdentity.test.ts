import { describe, expect, it } from 'vitest';

import baseline from '../../../core/probe-world/tests/kernel_identity.json';
import { kernelIdentity } from './probe-world/probe_world.js';

type Case = { name: string; bits: string };

/**
 * The kernel the console runs gives the same results as the servers' native build, bit for bit:
 * every identity case of the committed wasm module against the native baseline, by name and by the
 * f64's bits (16 hex digits). The vitest setup loads that module, as the app's start does. A
 * mismatch is listed in full (name, baseline, now), so one run shows every result that differs.
 * See ADR-112.
 */
describe('kernel identity, console against native', () => {
  const native = baseline as Case[];
  const wasm = kernelIdentity() as Case[];
  const nativeBits = new Map(native.map((c) => [c.name, c.bits]));
  const wasmBits = new Map(wasm.map((c) => [c.name, c.bits]));

  it('runs the same cases', () => {
    expect(wasm.length).toBe(native.length);
    expect(wasmBits.size).toBe(wasm.length);
    expect([...wasmBits.keys()].filter((name) => !nativeBits.has(name))).toEqual([]);
    expect([...nativeBits.keys()].filter((name) => !wasmBits.has(name))).toEqual([]);
  });

  it('gives the native bits in every case', () => {
    const differ = native
      .filter((c) => wasmBits.has(c.name) && wasmBits.get(c.name) !== c.bits)
      .map((c) => `${c.name}: baseline ${c.bits}, now ${wasmBits.get(c.name)}`);
    expect(differ, `${differ.length} of ${native.length} cases differ:\n${differ.join('\n')}`).toEqual([]);
  });
});
