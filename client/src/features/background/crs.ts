import type { components } from '../../api/types';

export type CrsParams = components['schemas']['CrsParams'];

/** A point in site metres or in drawing units; the function name says which. */
export interface Point {
  x: number;
  y: number;
}

/** Older versions have no `rotation_deg`; read it as 0, as the server does. */
export function rotationOf(crs: CrsParams): number {
  return crs.rotation_deg ?? 0;
}

/**
 * Drawing coordinates to site metres. Must match the server's `CrsParams::apply` (unit
 * scale, then y axis, then rotation, then origin; see ADR-064): if the preview drifts from
 * the tiles rendered after publishing, the calibration lies.
 */
export function applyCrs(crs: CrsParams, x: number, y: number): Point {
  const sx = x * crs.unit_scale;
  const sy = (crs.y_axis_down ? -y : y) * crs.unit_scale;
  const theta = (rotationOf(crs) * Math.PI) / 180;
  const cos = Math.cos(theta);
  const sin = Math.sin(theta);
  return { x: sx * cos - sy * sin + crs.origin_x, y: sx * sin + sy * cos + crs.origin_y };
}

/**
 * Site metres to drawing coordinates. Holding a picked point in drawing coordinates keeps
 * it on the same spot when the calibration changes.
 */
export function invertCrs(crs: CrsParams, site: Point): Point {
  const dx = site.x - crs.origin_x;
  const dy = site.y - crs.origin_y;
  const theta = (-rotationOf(crs) * Math.PI) / 180;
  const cos = Math.cos(theta);
  const sin = Math.sin(theta);
  const sx = dx * cos - dy * sin;
  const sy = dx * sin + dy * cos;
  return { x: sx / crs.unit_scale, y: (crs.y_axis_down ? -sy : sy) / crs.unit_scale };
}

/** Folds into (-180, 180]. The server accepts any finite value, but people read -1.4°, not 358.6°. */
export function normalizeDegrees(deg: number): number {
  const wrapped = ((deg % 360) + 360) % 360;
  return wrapped > 180 ? wrapped - 360 : wrapped;
}

export function distance(a: Point, b: Point): number {
  return Math.hypot(b.x - a.x, b.y - a.y);
}

/** Direction from a to b in degrees, counter-clockwise positive; 0 for the same point. */
export function bearing(a: Point, b: Point): number {
  if (a.x === b.x && a.y === b.y) return 0;
  return (Math.atan2(b.y - a.y, b.x - a.x) * 180) / Math.PI;
}

/**
 * Default target angle after picking two points: site axes are usually orthogonal, so the
 * nearest multiple of 90°.
 */
export function nearestAxis(deg: number): number {
  return normalizeDegrees(Math.round(deg / 90) * 90);
}

/** Origin pick: shifts only the offset so the picked site point lands on `target` (default 0,0). */
export function moveOrigin(crs: CrsParams, picked: Point, target: Point = { x: 0, y: 0 }): CrsParams {
  return {
    ...crs,
    origin_x: crs.origin_x + (target.x - picked.x),
    origin_y: crs.origin_y + (target.y - picked.y),
  };
}

/**
 * Two-point scale: changes the scale so the two site points are `realMeters` apart. The
 * first point stays put; scaling alone would stretch about the drawing origin and move the
 * origin just set.
 */
export function rescale(crs: CrsParams, p1: Point, p2: Point, realMeters: number): CrsParams | null {
  const current = distance(p1, p2);
  if (!(current > 0) || !(realMeters > 0) || !Number.isFinite(realMeters)) return null;
  const k = realMeters / current;
  return {
    ...crs,
    unit_scale: crs.unit_scale * k,
    origin_x: p1.x - k * (p1.x - crs.origin_x),
    origin_y: p1.y - k * (p1.y - crs.origin_y),
  };
}

/**
 * Two-point rotation: turns so the line between the two site points faces `targetDeg`. The
 * first point stays put.
 */
export function rotateTo(crs: CrsParams, p1: Point, p2: Point, targetDeg: number): CrsParams | null {
  if (!Number.isFinite(targetDeg) || distance(p1, p2) === 0) return null;
  return rotateAbout(crs, p1, targetDeg - bearing(p1, p2));
}

/** Rotates a further `deltaDeg` about `pivot` (site metres). */
export function rotateAbout(crs: CrsParams, pivot: Point, deltaDeg: number): CrsParams {
  const delta = (deltaDeg * Math.PI) / 180;
  const cos = Math.cos(delta);
  const sin = Math.sin(delta);
  const dx = pivot.x - crs.origin_x;
  const dy = pivot.y - crs.origin_y;
  return {
    ...crs,
    rotation_deg: normalizeDegrees(rotationOf(crs) + deltaDeg),
    origin_x: pivot.x - (dx * cos - dy * sin),
    origin_y: pivot.y - (dx * sin + dy * cos),
  };
}

/** Number for people: trailing zeros dropped (0.001, 0.0254, 47). */
export function fmt(value: number, digits = 3): string {
  const text = value.toFixed(digits).replace(/\.?0+$/, '');
  return text === '-0' ? '0' : text;
}

const EPSILON = 1e-9;

function near(a: number, b: number): boolean {
  return Math.abs(a - b) <= EPSILON * Math.max(1, Math.abs(a), Math.abs(b));
}

export function sameCrs(a: CrsParams, b: CrsParams): boolean {
  return (
    near(a.unit_scale, b.unit_scale) &&
    near(a.origin_x, b.origin_x) &&
    near(a.origin_y, b.origin_y) &&
    near(rotationOf(a), rotationOf(b)) &&
    a.y_axis_down === b.y_axis_down
  );
}

/** Calibration changes counted by the save and close confirmations; one line per component. */
export type CrsChange =
  | { kind: 'origin'; from: Point; to: Point }
  | { kind: 'scale'; from: number; to: number }
  | { kind: 'rotation'; from: number; to: number };

export function crsChanges(from: CrsParams, to: CrsParams): CrsChange[] {
  const changes: CrsChange[] = [];
  if (!near(from.origin_x, to.origin_x) || !near(from.origin_y, to.origin_y)) {
    changes.push({ kind: 'origin', from: { x: from.origin_x, y: from.origin_y }, to: { x: to.origin_x, y: to.origin_y } });
  }
  if (!near(from.unit_scale, to.unit_scale)) {
    changes.push({ kind: 'scale', from: from.unit_scale, to: to.unit_scale });
  }
  if (!near(rotationOf(from), rotationOf(to))) {
    changes.push({ kind: 'rotation', from: rotationOf(from), to: rotationOf(to) });
  }
  return changes;
}
