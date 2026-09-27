import type { components } from '../../api/generatedFleet';
import { fleetRequest } from './fleetRest';
import { fleetHttpBase } from './orderApi';

/** Where a fleet run stands in its boot and stop sequence. */
export type FleetRunStatus = components['schemas']['FleetRunStatus'];

/**
 * `GET /status`.
 *
 * @param wsUrl - Console WS URL of the fleet to ask; defaults to the fleet the monitoring socket
 *   targets. Another floor's fleet is asked by its own URL.
 */
export async function fetchFleetRunStatus(
  token: string,
  wsUrl?: string,
  init: RequestInit = {},
): Promise<FleetRunStatus> {
  const base = wsUrl === undefined ? undefined : fleetHttpBase(wsUrl);
  return (await (await fleetRequest('/status', token, init, base)).json()) as FleetRunStatus;
}
