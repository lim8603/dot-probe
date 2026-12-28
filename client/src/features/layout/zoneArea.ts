/**
 * Whether a point lies in a zone, by the kernel test the fleet puts a node in a zone by
 * (`Polygon::contains_point` of `probe-world` built to wasm), so a node on a zone's edge falls on
 * the side the fleet puts it. No copy of the test lives in the console.
 */
import { polygonContains } from '../../wasm/probe-world/probe_world.js';
import type { Vertex } from './overlayTypes';

/**
 * Each outline as the kernel takes it, flattened once: a large map asks for every node of every
 * zone. Keyed by the array itself, which holds because an outline is replaced when it is edited,
 * never changed in place.
 */
const flattened = new WeakMap<readonly Vertex[], Float64Array>();

function flatOutline(outline: readonly Vertex[]): Float64Array {
  let flat = flattened.get(outline);
  if (!flat) {
    flat = Float64Array.from(outline.flat());
    flattened.set(outline, flat);
  }
  return flat;
}

/**
 * Whether the point `x`, `y` (metres, map frame) lies in `outline`. An outline with no corners
 * contains no point, and neither does any outline while the kernel is not loaded: the fleet still
 * refuses a place it will not take.
 */
export function outlineContains(outline: readonly Vertex[], x: number, y: number): boolean {
  const flat = flatOutline(outline);
  try {
    return polygonContains(flat, x, y);
  } catch {
    return false;
  }
}
