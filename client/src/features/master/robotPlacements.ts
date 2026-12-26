import { ApiError } from '../../api/types';

/** A robot's row, whose contract leaves the shape of its placements open. */
interface Placed {
  placements?: unknown;
}

/** A solution whose robot assignments name the robot. */
export interface Placement {
  solution_id: string;
  solution_name: string;
  lifecycle: string;
}

/** The solutions a robot is assigned in. */
export function placementsOf(row: Placed): Placement[] {
  return Array.isArray(row.placements)
    ? (row.placements as unknown[]).filter(
        (p): p is Placement => typeof p === 'object' && p !== null && typeof (p as Placement).solution_id === 'string',
      )
    : [];
}

/**
 * The solutions that are known to keep a robot from being deleted. The row says which are live, and
 * not which of the others are running: those are known only from a refused delete.
 */
export function livePlacements(row: Placed): Placement[] {
  return placementsOf(row).filter((p) => p.lifecycle === 'live');
}

/**
 * The solutions a refused delete names, found among the robot's own so that each can be opened.
 * `null` when the delete was refused for something else.
 */
export function placementsRefusing(error: unknown, row: Placed): Placement[] | null {
  if (!(error instanceof ApiError) || error.problem?.reason_code !== 'robot_instance.assigned') return null;
  const params = error.problem.reason_params as Record<string, unknown> | undefined;
  // One string holds them all, and a name may hold a comma itself.
  const names = `, ${String(params?.names ?? '')}, `;
  return placementsOf(row).filter((p) => p.lifecycle !== 'retired' && names.includes(`, ${p.solution_name}, `));
}
