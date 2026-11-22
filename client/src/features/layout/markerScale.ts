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
