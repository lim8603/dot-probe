import { describe, expect, it } from 'vitest';

import { robotMarkerScale } from './robotMarkerScale';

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
