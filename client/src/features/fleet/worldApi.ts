import type { components } from '../../api/generatedFleet';
import type { SessionRequestInit } from '../../api/sessionFetch';
import { fleetRequest } from './fleetRest';

/**
 * A world swap reserved while the fleet runs (ADR-039 Amendment 4): Fleet keeps the current world
 * until the missions, charge cycles and moves under way on it finish.
 */
export type WorldSwapStatus = components['schemas']['WorldSwapStatus'];

/** The world the fleet runs on and the one reserved to replace it. */
export async function fetchWorldStatus(token: string, init: SessionRequestInit = {}): Promise<WorldSwapStatus> {
  return (await (await fleetRequest('/world', token, init)).json()) as WorldSwapStatus;
}

/** Drops the reserved world; the fleet keeps the current one (Administrator and above). */
export async function withdrawWorld(token: string): Promise<void> {
  await fleetRequest('/world/withdraw', token, { method: 'POST' });
}
