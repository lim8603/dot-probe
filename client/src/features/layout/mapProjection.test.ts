import { describe, expect, it } from 'vitest';

import { paddedExtent } from './mapProjection';

describe('paddedExtent', () => {
  it('adds a margin so items on the boundary are not cropped', () => {
    const padded = paddedExtent([0, 0, 10, 6]);
    expect(padded[0]).toBeLessThan(0);
    expect(padded[1]).toBeLessThan(0);
    expect(padded[2]).toBeGreaterThan(10);
    expect(padded[3]).toBeGreaterThan(6);
  });

  it('bases the margin on the longer side, so both axes grow by the same amount', () => {
    const [minX, minY, maxX, maxY] = paddedExtent([0, 0, 10, 6], 0.1);
    expect(maxX - 10).toBeCloseTo(-minX);
    expect(maxY - 6).toBeCloseTo(-minY);
    expect(-minX).toBeCloseTo(1);
  });
});
