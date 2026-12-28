import { describe, expect, it } from 'vitest';

import { nodeMarkerScale, robotMarkerScale } from './markerScale';

describe('robotMarkerScale', () => {
  it('keeps full size while a metre takes the full disc or more', () => {
    expect(robotMarkerScale(1 / 21)).toBe(1);
    expect(robotMarkerScale(0.01)).toBe(1);
  });

  it('shrinks with the map past that, as a robot about a metre across', () => {
    // 0.07 m/px, about a fifty-robot site fitted to the screen: a metre is 14.3 px of 21.
    expect(robotMarkerScale(0.07)).toBeCloseTo(1 / 0.07 / 21, 5);
  });

  it('stops shrinking where status colour and heading would stop reading', () => {
    expect(robotMarkerScale(0.5)).toBe(0.6);
    expect(robotMarkerScale(10)).toBe(0.6);
  });
});

describe('nodeMarkerScale', () => {
  it('keeps full size zoomed in', () => {
    expect(nodeMarkerScale(0.4 / 12)).toBe(1);
    expect(nodeMarkerScale(0.01)).toBe(1);
  });

  it('shrinks so neighbours under a metre apart stay apart, down to half size', () => {
    // 0.065 m/px, a fifty-robot site fitted to the editor: nodes 0.8 m apart are 12 px apart, and
    // full-size circles (12 px across) would touch.
    const k = nodeMarkerScale(0.065);
    expect(k).toBeCloseTo(0.4 / 0.065 / 12, 5);
    expect(12 * k).toBeLessThan(0.8 / 0.065);
    expect(nodeMarkerScale(1)).toBe(0.5);
  });
});
