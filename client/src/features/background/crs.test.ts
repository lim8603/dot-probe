import { describe, expect, it } from 'vitest';
import {
  applyCrs,
  bearing,
  crsChanges,
  type CrsParams,
  distance,
  invertCrs,
  moveOrigin,
  nearestAxis,
  normalizeDegrees,
  rescale,
  rotateTo,
  sameCrs,
} from './crs';

const MM: CrsParams = { unit_scale: 0.001, origin_x: 0, origin_y: 0, y_axis_down: false, rotation_deg: 0 };

function expectPoint(actual: { x: number; y: number }, x: number, y: number) {
  expect(actual.x).toBeCloseTo(x, 9);
  expect(actual.y).toBeCloseTo(y, 9);
}

describe('applyCrs matches the server CrsParams::apply', () => {
  it('applies unit, y axis, rotation, then origin', () => {
    // Same values as the server unit test in `cad/mod.rs`: 90° maps (x, y) to (-y, x).
    const crs: CrsParams = { unit_scale: 0.001, origin_x: 5, origin_y: 7, y_axis_down: false, rotation_deg: 90 };
    expectPoint(applyCrs(crs, 1000, 0), 5, 8);
    expectPoint(applyCrs(crs, 0, 2000), 3, 7);
  });

  it('flips a y-down drawing before rotating', () => {
    const crs: CrsParams = { ...MM, y_axis_down: true, rotation_deg: 90 };
    // (0, 1000) flips to (0, -1), then 90° gives (1, 0).
    expectPoint(applyCrs(crs, 0, 1000), 1, 0);
  });

  it('reads a missing rotation_deg on an older version as 0', () => {
    const legacy = { unit_scale: 1, origin_x: 2, origin_y: 3, y_axis_down: false } as CrsParams;
    expectPoint(applyCrs(legacy, 4, 5), 6, 8);
  });

  it('invertCrs reverses it', () => {
    const crs: CrsParams = { unit_scale: 0.0254, origin_x: -3.5, origin_y: 12, y_axis_down: true, rotation_deg: -37.5 };
    const site = applyCrs(crs, 1234.5, -678.9);
    expectPoint(invertCrs(crs, site), 1234.5, -678.9);
  });
});

describe('the three calibrations', () => {
  it('origin pick moves the picked point to (0, 0)', () => {
    const crs: CrsParams = { ...MM, origin_x: 2, origin_y: 1, rotation_deg: 30 };
    const source = { x: 4000, y: 3000 };
    const picked = applyCrs(crs, source.x, source.y);
    const next = moveOrigin(crs, picked);
    expectPoint(applyCrs(next, source.x, source.y), 0, 0);
    expect(next.unit_scale).toBe(crs.unit_scale);
    expect(next.rotation_deg).toBe(30);
  });

  it('two-point scale makes the distance the measured one and keeps the first point', () => {
    const crs: CrsParams = { ...MM, origin_x: 1, origin_y: 2, rotation_deg: 15 };
    const a = { x: 1000, y: 1000 };
    const b = { x: 9000, y: 1000 };
    const p1 = applyCrs(crs, a.x, a.y);
    const p2 = applyCrs(crs, b.x, b.y);
    const next = rescale(crs, p1, p2, 47);
    expect(next).not.toBeNull();
    if (!next) return;
    expectPoint(applyCrs(next, a.x, a.y), p1.x, p1.y);
    expect(distance(applyCrs(next, a.x, a.y), applyCrs(next, b.x, b.y))).toBeCloseTo(47, 9);
    expect(next.unit_scale).toBeCloseTo(0.001 * (47 / 8), 12);
  });

  it('two-point rotation turns the line to the target angle and keeps the first point', () => {
    const crs: CrsParams = { ...MM, origin_x: -4, origin_y: 6, y_axis_down: true };
    const a = { x: 2000, y: 500 };
    const b = { x: 7000, y: 640 };
    const p1 = applyCrs(crs, a.x, a.y);
    const p2 = applyCrs(crs, b.x, b.y);
    const next = rotateTo(crs, p1, p2, 0);
    expect(next).not.toBeNull();
    if (!next) return;
    const q1 = applyCrs(next, a.x, a.y);
    const q2 = applyCrs(next, b.x, b.y);
    expectPoint(q1, p1.x, p1.y);
    expect(bearing(q1, q2)).toBeCloseTo(0, 9);
    expect(distance(q1, q2)).toBeCloseTo(distance(p1, p2), 9);
  });

  it('changes nothing for a zero distance or a non-positive measurement', () => {
    const p = { x: 1, y: 1 };
    expect(rescale(MM, p, p, 10)).toBeNull();
    expect(rescale(MM, p, { x: 2, y: 1 }, 0)).toBeNull();
    expect(rescale(MM, p, { x: 2, y: 1 }, Number.NaN)).toBeNull();
    expect(rotateTo(MM, p, p, 90)).toBeNull();
  });
});

describe('angles', () => {
  it('folds into (-180, 180]', () => {
    expect(normalizeDegrees(358.6)).toBeCloseTo(-1.4, 9);
    expect(normalizeDegrees(-180)).toBe(180);
    expect(normalizeDegrees(540)).toBe(180);
    expect(normalizeDegrees(0)).toBe(0);
  });

  it('nearest site axis', () => {
    expect(nearestAxis(-1.4)).toBe(0);
    expect(nearestAxis(88)).toBe(90);
    expect(nearestAxis(-91)).toBe(-90);
    expect(nearestAxis(179)).toBe(180);
  });
});

describe('change counting', () => {
  it('counts only the changed components', () => {
    const next: CrsParams = { ...MM, rotation_deg: -1.4, origin_x: 0.5 };
    expect(crsChanges(MM, next).map((c) => c.kind)).toEqual(['origin', 'rotation']);
    expect(crsChanges(MM, { ...MM })).toEqual([]);
  });

  it('a calibration edited back is the same, ignoring floating-point residue', () => {
    const p1 = { x: 3, y: 4 };
    const p2 = { x: 9, y: 4 };
    const there = rotateTo({ ...MM, unit_scale: 1 }, p1, p2, 33);
    expect(there).not.toBeNull();
    if (!there) return;
    const back = rotateTo(there, p1, applyCrs(there, 9, 4), 0);
    expect(back).not.toBeNull();
    if (!back) return;
    expect(sameCrs(back, { ...MM, unit_scale: 1 })).toBe(true);
  });
});
