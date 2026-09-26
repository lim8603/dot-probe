import { recoverSession } from '../../api/client';
import type { components } from '../../api/generatedFleet';
import { fleetHttpBase } from './orderApi';

/**
 * Held missions (TASK-169): a mission whose robot may carry its payload stops without ending its
 * order, and a person either resumes it on the same robot or settles it by saying where the
 * payload is. Fleet owns both acts, so the console calls Fleet directly, like orders.
 */

/** `GET /missions/held` row. */
export type HeldMission = components['schemas']['HeldMission'];

/** How a person found the payload (`POST /missions/{id}/settle` `outcome`). */
export type SettleOutcome = 'delivered' | 'returned_to_origin' | 'elsewhere' | 'unknown';

/** A held mission with no robot bound: held across a restart before any robot took it. */
export const NIL_ROBOT = '00000000-0000-0000-0000-000000000000';

/** Sends one request, reviving an expired access token once through the shared refresh. */
async function send(path: string, token: string, init: RequestInit = {}): Promise<Response> {
  const call = (bearer: string) =>
    fetch(`${fleetHttpBase()}${path}`, {
      ...init,
      headers: { ...init.headers, Authorization: `Bearer ${bearer}` },
    });
  let response = await call(token);
  if (response.status === 401) {
    const fresh = await recoverSession();
    if (fresh) response = await call(fresh);
  }
  if (!response.ok) {
    const detail = await response.text().catch(() => '');
    throw new Error(detail || `HTTP ${response.status}`);
  }
  return response;
}

/** The missions held right now. */
export async function fetchHeldMissions(token: string): Promise<HeldMission[]> {
  return (await (await send('/missions/held', token)).json()) as HeldMission[];
}

/**
 * The payload is still aboard: the same robot carries on from the leg that stopped.
 *
 * @throws `Error` with the server's reason: 409 for a mission of a withdrawn or overdue order
 *   (settle it instead), 404 once it is no longer held.
 */
export async function resumeHeldMission(missionId: string, token: string): Promise<void> {
  await send(`/missions/${encodeURIComponent(missionId)}/resume`, token, { method: 'POST' });
}

/**
 * Ends the mission's order the way a person found the payload.
 *
 * @throws `Error` with the server's reason (400 for `elsewhere` without a place, 404 once it is no
 *   longer held).
 */
export async function settleHeldMission(
  missionId: string,
  outcome: SettleOutcome,
  place: string | null,
  token: string,
): Promise<void> {
  await send(`/missions/${encodeURIComponent(missionId)}/settle`, token, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(outcome === 'elsewhere' ? { outcome, place } : { outcome }),
  });
}
