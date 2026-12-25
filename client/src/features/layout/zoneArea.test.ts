import { afterEach, describe, expect, it, vi } from 'vitest';

import * as kernel from '../../wasm/probe-world/probe_world.js';
import type { Vertex } from './overlayTypes';
import { outlineContains } from './zoneArea';

// Wraps the module the test setup loaded; automatic spying would import a second one, never loaded.
vi.mock('../../wasm/probe-world/probe_world.js', async (importOriginal) => {
  const loaded = await importOriginal<typeof kernel>();
  return { ...loaded, polygonContains: vi.fn(loaded.polygonContains) };
});

afterEach(() => vi.clearAllMocks());

/** An L: the square from (0, 0) to (10, 10) without its upper right quarter. */
const outline: Vertex[] = [
  [0, 0],
  [10, 0],
  [10, 5],
  [5, 5],
  [5, 10],
  [0, 10],
];

describe('outlineContains', () => {
  it('tells a point in the outline from one in its notch or outside it', () => {
    expect(outlineContains(outline, 2, 8)).toBe(true);
    expect(outlineContains(outline, 8, 2)).toBe(true);
    expect(outlineContains(outline, 8, 8)).toBe(false);
    expect(outlineContains(outline, -1, 2)).toBe(false);
  });

  it('puts a point on an edge on the side the fleet does: in at the low edges, out at the high ones', () => {
    expect(outlineContains(outline, 0, 2)).toBe(true);
    expect(outlineContains(outline, 2, 0)).toBe(true);
    expect(outlineContains(outline, 10, 2)).toBe(false);
    expect(outlineContains(outline, 2, 10)).toBe(false);
  });

  it('contains no point without corners', () => {
    expect(outlineContains([], 0, 0)).toBe(false);
  });

  it('flattens an outline once, and an edited one anew', () => {
    const contains = vi.mocked(kernel.polygonContains);
    outlineContains(outline, 1, 1);
    outlineContains(outline, 2, 2);
    expect(contains.mock.calls[1][0]).toBe(contains.mock.calls[0][0]);

    const moved = outline.map(([x, y]): Vertex => [x + 100, y]);
    expect(outlineContains(moved, 2, 8)).toBe(false);
    expect(outlineContains(moved, 102, 8)).toBe(true);
  });

  it('contains no point while the kernel is not loaded', () => {
    vi.mocked(kernel.polygonContains).mockImplementationOnce(() => {
      throw new TypeError('kernel not loaded');
    });
    expect(outlineContains(outline, 2, 2)).toBe(false);
  });
});
