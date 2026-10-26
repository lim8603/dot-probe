import { describe, expect, it } from 'vitest';

import {
  ARROW_BACK_PX,
  ARROW_MIN_RADIUS_PX,
  ARROW_RADIUS_PX,
  PAIR_OFFSET_PX,
  arrowRadius,
  linkDrawing,
} from './linkGeometry';

describe('linkDrawing', () => {
  it('joins the node centres when the link has no reverse partner', () => {
    const d = linkDrawing([[0, 0], [100, 0]], false, 1);
    expect(d.line).toEqual([
      [0, 0],
      [100, 0],
    ]);
    // The arrowhead is pulled back from the arrival end so the node marker does not hide it.
    expect(d.arrow).toEqual([100 - ARROW_BACK_PX, 0]);
    expect(d.angle).toBe(0);
  });

  it('moves a paired link to the right of its direction, so a pair separates', () => {
    const east = linkDrawing([[0, 0], [100, 0]], true, 1);
    const west = linkDrawing([[100, 0], [0, 0]], true, 1);
    expect(east.line).toEqual([
      [0, -PAIR_OFFSET_PX],
      [100, -PAIR_OFFSET_PX],
    ]);
    expect(west.line[0][1]).toBeCloseTo(PAIR_OFFSET_PX);
    expect(west.line[1][1]).toBeCloseTo(PAIR_OFFSET_PX);
  });

  it('keeps the offset constant on screen by scaling with the resolution', () => {
    const zoomedOut = linkDrawing([[0, 0], [0, 100]], true, 2);
    // The right of a northbound link is east (+x).
    expect(zoomedOut.line[0][0]).toBeCloseTo(PAIR_OFFSET_PX * 2);
  });

  it('never pulls the arrow back past the middle of a short link', () => {
    const d = linkDrawing([[0, 0], [10, 0]], false, 1);
    expect(d.arrow).toEqual([5, 0]);
  });

  it('follows a curve: its pair shifts along the bend and the arrow sits on it', () => {
    // A quarter circle of radius 100 round the origin, from (100, 0) to (0, 100), as 91 points.
    const arc: [number, number][] = Array.from({ length: 91 }, (_, i) => {
      const a = (i * Math.PI) / 180;
      return [100 * Math.cos(a), 100 * Math.sin(a)];
    });
    const d = linkDrawing(arc, true, 1);
    // Counterclockwise travel: the right of the direction is outward, so every point moves out.
    for (const [x, y] of d.line) expect(Math.hypot(x, y)).toBeCloseTo(100 + PAIR_OFFSET_PX, 1);
    // The arrow sits ARROW_BACK_PX back along the arc from (0, 100), on the shifted lane.
    const back = ARROW_BACK_PX / 100;
    expect(Math.hypot(...d.arrow)).toBeCloseTo(100 + PAIR_OFFSET_PX, 0);
    expect(Math.atan2(d.arrow[1], d.arrow[0])).toBeCloseTo(Math.PI / 2 - back, 2);
    expect(d.angle).toBeCloseTo(Math.PI - back, 1);
  });
});

describe('arrowRadius', () => {
  it('grows with the link on screen up to the largest head', () => {
    expect(arrowRadius(30)).toBeCloseTo(5);
    expect(arrowRadius(600)).toBe(ARROW_RADIUS_PX);
  });

  it('draws no head on a link too short on screen to show a direction', () => {
    expect(arrowRadius(ARROW_MIN_RADIUS_PX * 6 - 1)).toBeNull();
    expect(arrowRadius(0)).toBeNull();
  });

  it('reads the link length on screen from the resolution', () => {
    // A 4 m link seen at 0.25 m/px is 16 px: too short for a head. Zoomed to 0.05 m/px it has one.
    expect(arrowRadius(linkDrawing([[0, 0], [4, 0]], false, 0.25).screenLength)).toBeNull();
    expect(arrowRadius(linkDrawing([[0, 0], [4, 0]], false, 0.05).screenLength)).toBe(ARROW_RADIUS_PX);
  });
});
