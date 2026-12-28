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
/** Largest arrowhead radius, in screen px: a link long on screen. */
export const ARROW_RADIUS_PX = 7;
/** Smallest arrowhead radius worth drawing, in screen px; a shorter link draws none. */
export const ARROW_MIN_RADIUS_PX = 3.5;
/** Screen length of a link per px of arrowhead radius. */
const LINK_PX_PER_ARROW_PX = 6;

export interface LinkDrawing {
  /** The drawn line: the link's points, shifted when it has a reverse partner. */
  line: [number, number][];
  arrow: [number, number];
  /** Angle of travel where the arrowhead sits, in map coordinates, counterclockwise radians. */
  angle: number;
  /** Link length on screen, px. */
  screenLength: number;
}

/**
 * Arrowhead radius for a link `screenLength` px long on screen, or `null` for none.
 *
 * The head grows with the link up to {@link ARROW_RADIUS_PX}: a fixed head on a site seen whole
 * covers links a few px long and turns the graph into a field of triangles. Below
 * {@link ARROW_MIN_RADIUS_PX} a head is too small to show a direction, so a link that short draws
 * none until the map is zoomed in.
 */
export function arrowRadius(screenLength: number): number | null {
  const radius = Math.min(ARROW_RADIUS_PX, screenLength / LINK_PX_PER_ARROW_PX);
  return radius < ARROW_MIN_RADIUS_PX ? null : radius;
}

/**
 * `points` = the link from its `from` node to its `to` node: the two node centres for a straight
 * link, the curve's polyline for a curved one (ADR-096). A curve's pair shifts along its own
 * normal at every point, so the two lanes stay apart round the bend, and the arrowhead sits on the
 * curve at the pull-back distance measured along it.
 */
export function linkDrawing(points: [number, number][], paired: boolean, resolution: number): LinkDrawing {
  // Direction of each piece; a piece of no length takes its neighbour's.
  const pieces: { ux: number; uy: number; len: number }[] = [];
  for (let i = 0; i + 1 < points.length; i++) {
    const dx = points[i + 1][0] - points[i][0];
    const dy = points[i + 1][1] - points[i][1];
    const len = Math.hypot(dx, dy);
    pieces.push(len > 0 ? { ux: dx / len, uy: dy / len, len } : { ux: 0, uy: 0, len: 0 });
  }
  const shift = paired ? PAIR_OFFSET_PX * resolution : 0;
  // Right-hand normal = direction rotated 90° clockwise: (uy, -ux), with map y pointing up.
  const offset = (ux: number, uy: number): [number, number] => [uy * shift, -ux * shift];
  const line = points.map(([x, y], i): [number, number] => {
    const before = pieces[i - 1];
    const after = pieces[i];
    let ux = (before?.ux ?? 0) + (after?.ux ?? 0);
    let uy = (before?.uy ?? 0) + (after?.uy ?? 0);
    const norm = Math.hypot(ux, uy);
    if (norm > 0) {
      ux /= norm;
      uy /= norm;
    }
    const [ox, oy] = offset(ux, uy);
    return [x + ox, y + oy];
  });

  const total = pieces.reduce((sum, p) => sum + p.len, 0);
  const screenLength = resolution > 0 ? total / resolution : 0;
  let back = Math.min(ARROW_BACK_PX * resolution, total / 2);
  for (let i = pieces.length - 1; i >= 0; i--) {
    const piece = pieces[i];
    if (piece.len === 0) continue;
    if (back <= piece.len || i === 0) {
      const [ex, ey] = points[i + 1];
      const [ox, oy] = offset(piece.ux, piece.uy);
      const along = Math.min(back, piece.len);
      return {
        line,
        arrow: [ex - piece.ux * along + ox, ey - piece.uy * along + oy],
        angle: Math.atan2(piece.uy, piece.ux),
        screenLength,
      };
    }
    back -= piece.len;
  }
  const end = points[points.length - 1] ?? [0, 0];
  return { line, arrow: [end[0], end[1]], angle: 0, screenLength };
}
