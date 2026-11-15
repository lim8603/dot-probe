import { describe, expect, it } from 'vitest';

import { framedExtent, paddedExtent, planFit } from './mapProjection';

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

describe('framedExtent', () => {
  it('is the padded site when every robot stands inside it', () => {
    expect(framedExtent([0, 0, 10, 6], [[2, 3], [9, 5]], 0.1)).toEqual(paddedExtent([0, 0, 10, 6], 0.1));
  });

  it('widens to a robot off the drawing, keeping the same margin around it', () => {
    const [minX, minY, maxX, maxY] = framedExtent([0, 0, 10, 6], [[-5, 4]], 0.1);
    expect(minX).toBeCloseTo(-6);
    expect([minY, maxX, maxY]).toEqual([-1, 11, 7]);
  });

  it('ignores a robot without a finite position', () => {
    expect(framedExtent([0, 0, 10, 6], [[Number.NaN, 0], [0, Infinity]], 0.1)).toEqual(
      paddedExtent([0, 0, 10, 6], 0.1),
    );
  });
});

describe('planFit', () => {
  // A 100 x 50 m site in a 400 x 200 px area: 0.25 m/px, the site fills the area exactly.
  const site = (): [number, number, number, number] => [0, 0, 100, 50];
  const area = { left: 0, top: 0, right: 400, bottom: 200 };
  // A minimap in the bottom-left corner.
  const cover = { left: 0, top: 150, right: 80, bottom: 200 };

  it('is the plain fit when no point would sit under the cover', () => {
    const plan = planFit(site(), [[50, 25]], area, cover, 0);
    expect(plan.resolution).toBeCloseTo(0.25);
    expect(plan.center).toEqual([50, 25]);
  });

  it('is the plain fit when there is no cover', () => {
    expect(planFit(site(), [[2, 2]], area, null, 0).resolution).toBeCloseTo(0.25);
  });

  it('moves the site beside or above the cover when a point would be hidden, whichever is larger', () => {
    // (2, 2) m lands at (8, 192) px, under the cover.
    const plan = planFit(site(), [[2, 2]], area, cover, 0);
    // Beside: 320 px wide gives 100 / 320 = 0.3125; above: 150 px tall gives 50 / 150 = 0.333.
    expect(plan.resolution).toBeCloseTo(0.3125);
    // The site's left edge now starts where the cover ends.
    expect(200 + (0 - plan.center[0]) / plan.resolution).toBeCloseTo(80);
  });

  it('counts the clearance around the cover', () => {
    // (25, 12) m lands at (100, 152) px: clear of the cover, but within 24 px of its right edge.
    expect(planFit(site(), [[25, 12]], area, cover, 0).resolution).toBeCloseTo(0.25);
    expect(planFit(site(), [[25, 12]], area, cover, 24).resolution).toBeGreaterThan(0.25);
  });
});
