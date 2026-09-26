import type { components } from '../../api/generatedFleet';
import { fleetRequest } from './fleetRest';

/** Where a fleet run stands in its boot and stop sequence (TASK-193). */
export type FleetRunStatus = components['schemas']['FleetRunStatus'];

/** `GET /status`. */
export async function fetchFleetRunStatus(token: string): Promise<FleetRunStatus> {
  return (await (await fleetRequest('/status', token)).json()) as FleetRunStatus;
}
