/**
 * A link's curve as the console draws, measures and moves it, through the same kernel the server's
 * save and the robot use (`probe-math` built to wasm), never a TypeScript copy: the bends the editor
 * shows are the bends the promotion gate judges. See ADR-096.
 *
 * The module loads once as the app starts (`loadCurveKernel`). Before it has, or if it failed, every
 * call here answers as for a curve it cannot read, and the editor draws the link straight.
 */
import initKernel, {
  curveBendableLine,
  curveFacts,
  curveHeadings,
  curveJoining,
  curvePolyline,
  curveReversed,
  curveRoundedCorner,
  curveWithEnds,
} from '../../wasm/probe-world/probe_world.js';
import type { OverlayTrajectory } from './overlayTypes';

/** How far the drawn line may stray from the curve, metres: under a pixel at any working zoom. */
const DRAW_TOLERANCE_M = 0.005;

/** Loads the kernel module. The app renders once it has settled, loaded or not. */
export async function loadCurveKernel(): Promise<void> {
  await initKernel();
}

/** The curve as the points of a line within 5 mm of it, from start to end; `null` when it is not one a link may have. */
export function curvePoints(trajectory: OverlayTrajectory): [number, number][] | null {
  try {
    const flat = curvePolyline(trajectory, DRAW_TOLERANCE_M);
    const points: [number, number][] = [];
    for (let i = 0; i + 1 < flat.length; i += 2) points.push([flat[i], flat[i + 1]]);
    return points.length >= 2 ? points : null;
  } catch {
    return null;
  }
}

/** What the link card shows of a curve, metres. */
export type CurveFacts =
  | { ok: true; length: number; minRadius: number | null }
  /** The rule the curve breaks, in the kernel's words. */
  | { ok: false; reason: string };

export function curveFactsOf(trajectory: OverlayTrajectory): CurveFacts {
  try {
    const facts = curveFacts(trajectory) as { length: number; minRadius: number | null };
    return { ok: true, length: facts.length, minRadius: facts.minRadius ?? null };
  } catch (error) {
    return { ok: false, reason: error instanceof Error ? error.message : String(error) };
  }
}

/**
 * The curve moved, turned and scaled as one onto new ends, as when a node it joins moves; `null`
 * when it cannot follow (its ends, or the new ones, are one point) or the kernel is not loaded.
 */
export function curveOnEnds(
  trajectory: OverlayTrajectory,
  from: { x: number; y: number },
  to: { x: number; y: number },
): OverlayTrajectory | null {
  try {
    return (curveWithEnds(trajectory, from.x, from.y, to.x, to.y) as OverlayTrajectory | undefined) ?? null;
  } catch {
    return null;
  }
}

/** The headings a curve leaves its start and arrives at its end with, radians; `null` when it is not one a link may have. */
export function curveHeadingsOf(trajectory: OverlayTrajectory): { start: number; end: number } | null {
  try {
    return curveHeadings(trajectory) as { start: number; end: number };
  } catch {
    return null;
  }
}

/** The same curve driven the other way, the shape of a link's reverse twin; `null` when the kernel is not loaded. */
export function reversedCurve(trajectory: OverlayTrajectory): OverlayTrajectory | null {
  try {
    return curveReversed(trajectory) as OverlayTrajectory;
  } catch {
    return null;
  }
}

/**
 * The curve from `from`, leaving with `startHeading`, to `to`, arriving with `endHeading` (radians),
 * straight at both ends: a lane change between parallel lanes. `null` when the kernel is not loaded.
 */
export function joiningCurve(
  from: { x: number; y: number },
  startHeading: number,
  to: { x: number; y: number },
  endHeading: number,
): OverlayTrajectory | null {
  try {
    return curveJoining(from.x, from.y, startHeading, to.x, to.y, endHeading) as OverlayTrajectory;
  } catch {
    return null;
  }
}

/**
 * The curve that rounds off a corner where a link arriving with `headingIn` turns onto one leaving with
 * `headingOut` (radians), bending no tighter than `radius`, its curvature growing from zero over
 * `transition` metres at each end (0 = an exact arc); with how far from the corner it meets each link,
 * metres. `null` when the links do not turn or turn back, or the kernel is not loaded.
 */
export function roundedCorner(
  corner: { x: number; y: number },
  headingIn: number,
  headingOut: number,
  radius: number,
  transition: number,
): { trajectory: OverlayTrajectory; setback: number } | null {
  try {
    return (
      (curveRoundedCorner(corner.x, corner.y, headingIn, headingOut, radius, transition) as
        | { trajectory: OverlayTrajectory; setback: number }
        | undefined) ?? null
    );
  } catch {
    return null;
  }
}

/** The straight line from `from` to `to` as a cubic whose inner control points can be dragged; `null` when the kernel is not loaded. */
export function bendableLine(from: { x: number; y: number }, to: { x: number; y: number }): OverlayTrajectory | null {
  try {
    return curveBendableLine(from.x, from.y, to.x, to.y) as OverlayTrajectory;
  } catch {
    return null;
  }
}
