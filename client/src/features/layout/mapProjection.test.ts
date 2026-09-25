import { describe, expect, it } from 'vitest';

import { fitResolution, paddedExtent, pyramidResolutions } from './mapProjection';

/**
 * Initial view calculation.
 *
 * The one property guarded here is that the whole site fits on screen. Breaking it fails quietly:
 * the map draws and the robot features are in the source, but robots near the origin stay off
 * screen and the fleet view looks like an empty site.
 */
describe('fitResolution', () => {
  const extent = [0, 0, 10, 6];

  it('picks a step that fits the whole site, never rounding toward cropping', () => {
    const size = [834, 675];
    const resolution = fitResolution(extent, size);
    // Fits = both axes inside the viewport.
    expect((extent[2] - extent[0]) / resolution).toBeLessThanOrEqual(size[0]);
    expect((extent[3] - extent[1]) / resolution).toBeLessThanOrEqual(size[1]);
  });

  it('lands on a pyramid step, since the view snaps back onto the steps', () => {
    const resolution = fitResolution(extent, [834, 675]);
    expect(pyramidResolutions(extent)).toContain(resolution);
  });

  it('picks the most zoomed-in step that still fits', () => {
    const size = [834, 675];
    const resolution = fitResolution(extent, size);
    const steps = pyramidResolutions(extent);
    const tighter = steps.filter((r) => r < resolution);
    // One step tighter must crop, so the chosen step is the most zoomed in.
    for (const step of tighter) {
      const fits =
        (extent[2] - extent[0]) / step <= size[0] && (extent[3] - extent[1]) / step <= size[1];
      expect(fits).toBe(false);
    }
  });

  it('still fits when the viewport is narrower than one tile and no step fits', () => {
    const size = [80, 60];
    const resolution = fitResolution(extent, size);
    expect((extent[2] - extent[0]) / resolution).toBeLessThanOrEqual(size[0]);
  });
});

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
