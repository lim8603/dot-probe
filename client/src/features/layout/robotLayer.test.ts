import Feature from 'ol/Feature';
import { describe, expect, it } from 'vitest';

import { outlineBoxes, type FrameView } from './robotLayer';

const VIEW: FrameView = { pixelRatio: 2, size: [800, 600], center: [50, 20], resolution: 0.1, rotation: 0 };

describe('outlineBoxes', () => {
  const feature = new Feature();

  it('stands around the robot in canvas pixels, north up', () => {
    const [centred, away] = outlineBoxes(
      [
        { feature, at: [50, 20], reach: 10 },
        { feature, at: [60, 25], reach: 10 },
      ],
      VIEW,
    );
    // The canvas is 1600 by 1200 at two pixels a CSS px.
    expect(centred).toEqual({ minX: 780, minY: 580, maxX: 820, maxY: 620, value: feature });
    // Ten metres east is 100 CSS px right, five north 50 up.
    expect(away).toEqual({ minX: 980, minY: 480, maxX: 1020, maxY: 520, value: feature });
  });

  it('grows with the turn of the view, as an upright square does on a turned canvas', () => {
    const [box] = outlineBoxes([{ feature, at: [50, 20], reach: 10 }], { ...VIEW, rotation: Math.PI / 4 });
    expect((box.maxX - box.minX) / 2).toBeCloseTo(20 * Math.SQRT2);
    expect((box.maxY + box.minY) / 2).toBeCloseTo(600);
  });
});
