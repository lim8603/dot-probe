/** Metres a robot disc stands for once the map is zoomed out past its full size. */
const ROBOT_DISC_METRES = 1;
/** Disc diameter in px at full size, as the mockup draws it. */
const ROBOT_DISC_PX = 21;
/** Least share of full size: smaller, the status colour and the heading stop reading. */
const ROBOT_MIN_SCALE = 0.6;

/**
 * How large robots are drawn at a map resolution (metres per px), as a share of full size.
 *
 * Zoomed in, a marker keeps its full size, which is larger than the robot. Zoomed out it shrinks
 * with the map, as a robot about a metre across, so a large site's robots stop covering the lanes
 * and one another; it stops shrinking at {@link ROBOT_MIN_SCALE}.
 */
export function robotMarkerScale(resolution: number): number {
  const fits = ROBOT_DISC_METRES / resolution / ROBOT_DISC_PX;
  return Math.min(1, Math.max(ROBOT_MIN_SCALE, fits));
}

/** Metres a node circle stands for once the map is zoomed out past its full size. */
const NODE_CIRCLE_METRES = 0.4;
/** Node circle diameter in px at full size. */
const NODE_CIRCLE_PX = 12;
/** Least share of full size: a circle of 3 px radius still shows a node apart from its links. */
const NODE_MIN_SCALE = 0.5;

/**
 * How large node circles are drawn at a map resolution (metres per px), as a share of full size.
 *
 * A site lays nodes under a metre apart along its lanes, so circles kept at full size zoomed out run
 * into one chain and hide the links they sit on. Shrinking with the map as a circle of
 * {@link NODE_CIRCLE_METRES} keeps neighbours apart; picking still works, as a click is judged
 * a few px around the mark.
 */
export function nodeMarkerScale(resolution: number): number {
  const fits = NODE_CIRCLE_METRES / resolution / NODE_CIRCLE_PX;
  return Math.min(1, Math.max(NODE_MIN_SCALE, fits));
}
