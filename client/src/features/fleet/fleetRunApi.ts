import type { components } from '../../api/generatedFleet';
import type { SessionRequestInit } from '../../api/sessionFetch';
import { askFleetTogether, fleetRequest } from './fleetRest';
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
  init: SessionRequestInit = {},
): Promise<FleetRunStatus> {
  const base = wsUrl === undefined ? undefined : fleetHttpBase(wsUrl);
  return (await (await fleetRequest('/status', token, init, base)).json()) as FleetRunStatus;
}

const STANDBY_PHASES: ReadonlySet<FleetRunStatus['phase']> = new Set([
  'standby',
  'standby_incompatible',
  'standby_manual',
]);

/**
 * `GET /status` from a floor whose socket is not open: every address at once, the first in `urls`
 * order that answers.
 *
 * A standby answers `/status` and opens no socket, so it is the normal case here rather than a fault:
 * with the main down, asking the socket's last address alone would never reach the standby that says
 * why the floor takes no orders. See ADR-082.
 *
 * A fleet that runs the floor is preferred to a standby at any address: after a takeover the old main
 * comes back as the standby, and listed first it would otherwise speak for the backup that serves.
 *
 * @param urls - The floor's console WS URLs, main first.
 * @throws When no address answers: the first address's failure.
 */
export async function fetchAnyFleetRunStatus(
  token: string,
  urls: readonly string[],
  init: SessionRequestInit = {},
): Promise<FleetRunStatus> {
  const ask = async (base: string) =>
    (await (await fleetRequest('/status', token, init, base)).json()) as FleetRunStatus;
  return (await askFleetTogether(urls, ask, (status) => !STANDBY_PHASES.has(status.phase))).value;
}

/**
 * `POST /estop/release`: ends the fleet's hold on its emergency stop. Administrator.
 *
 * Only the fleet's hold ends; a robot whose own emergency stop is set stays stopped until it is
 * released at the vehicle. See ADR-088.
 *
 * @throws `FleetRequestError` with the server's reason.
 */
export async function releaseFleetEstop(token: string): Promise<void> {
  await fleetRequest('/estop/release', token, { method: 'POST' });
}
