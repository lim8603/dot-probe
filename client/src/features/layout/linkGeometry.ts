/**
 * Drawing geometry for one link. A link has one direction (ADR-072).
 *
 * Only a link with a reverse partner is shifted to the right of its direction of travel, like road
 * lanes, so no legend is needed; otherwise the line joins the node centres. The arrowhead sits near
 * the arrival end, pulled back far enough not to hide under the node marker. Shift and pull-back
 * are screen pixels multiplied by the resolution into map units, so the lane gap stays the same
 * at every zoom.
 */

/** Distance a paired link is shifted, in screen px. */
export const PAIR_OFFSET_PX = 5;
/** Distance the arrowhead is pulled back from the arrival end, in screen px (at most half the link). */
export const ARROW_BACK_PX = 12;

export interface LinkDrawing {
  line: [[number, number], [number, number]];
  arrow: [number, number];
  /** Angle of from → to in map coordinates, counterclockwise radians. */
  angle: number;
}

export function linkDrawing(
  from: [number, number],
  to: [number, number],
  paired: boolean,
  resolution: number,
): LinkDrawing {
  const [x1, y1] = from;
  const [x2, y2] = to;
  const dx = x2 - x1;
  const dy = y2 - y1;
  const len = Math.hypot(dx, dy);
  const ux = len > 0 ? dx / len : 0;
  const uy = len > 0 ? dy / len : 0;
  const shift = paired ? PAIR_OFFSET_PX * resolution : 0;
  // Right-hand normal = direction rotated 90° clockwise: (uy, -ux), with map y pointing up.
  const ox = uy * shift;
  const oy = -ux * shift;
  const back = Math.min(ARROW_BACK_PX * resolution, len / 2);
  return {
    line: [
      [x1 + ox, y1 + oy],
      [x2 + ox, y2 + oy],
    ],
    arrow: [x2 + ox - ux * back, y2 + oy - uy * back],
    angle: Math.atan2(dy, dx),
  };
}
