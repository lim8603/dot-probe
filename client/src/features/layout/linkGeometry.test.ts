import { describe, expect, it } from 'vitest';

import { ARROW_BACK_PX, PAIR_OFFSET_PX, linkDrawing } from './linkGeometry';

describe('linkDrawing', () => {
  it('joins the node centres when the link has no reverse partner', () => {
    const d = linkDrawing([0, 0], [100, 0], false, 1);
    expect(d.line).toEqual([
      [0, 0],
      [100, 0],
    ]);
    // The arrowhead is pulled back from the arrival end so the node marker does not hide it.
    expect(d.arrow).toEqual([100 - ARROW_BACK_PX, 0]);
    expect(d.angle).toBe(0);
  });

  it('moves a paired link to the right of its direction, so a pair separates', () => {
    const east = linkDrawing([0, 0], [100, 0], true, 1);
    const west = linkDrawing([100, 0], [0, 0], true, 1);
    expect(east.line).toEqual([
      [0, -PAIR_OFFSET_PX],
      [100, -PAIR_OFFSET_PX],
    ]);
    expect(west.line[0][1]).toBeCloseTo(PAIR_OFFSET_PX);
    expect(west.line[1][1]).toBeCloseTo(PAIR_OFFSET_PX);
  });

  it('keeps the offset constant on screen by scaling with the resolution', () => {
    const zoomedOut = linkDrawing([0, 0], [0, 100], true, 2);
    // The right of a northbound link is east (+x).
    expect(zoomedOut.line[0][0]).toBeCloseTo(PAIR_OFFSET_PX * 2);
  });

  it('never pulls the arrow back past the middle of a short link', () => {
    const d = linkDrawing([0, 0], [10, 0], false, 1);
    expect(d.arrow).toEqual([5, 0]);
  });
});
