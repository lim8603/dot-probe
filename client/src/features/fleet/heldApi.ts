import type { components } from '../../api/generatedFleet';
import type { SessionRequestInit } from '../../api/sessionFetch';
import { fleetRequest as send } from './fleetRest';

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

/** The missions held right now. */
export async function fetchHeldMissions(token: string, init: SessionRequestInit = {}): Promise<HeldMission[]> {
  return (await (await send('/missions/held', token, init)).json()) as HeldMission[];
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

/**
 * The payload is still aboard and goes to another place: the same robot drives there. On arrival
 * the order completes if that is its own destination; anywhere else it ends as it would have when
 * it was held, with the payload at that place.
 *
 * @throws `Error` with the server's reason: 400 for a place the running world does not have, 409
 *   when more than one drive is left (settle it instead), 404 once it is no longer held.
 */
export async function redirectHeldMission(missionId: string, place: string, token: string): Promise<void> {
  await send(`/missions/${encodeURIComponent(missionId)}/redirect`, token, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ place }),
  });
}

/**
 * `GET /orders/unreadable` row: an unfinished order whose record this fleet version cannot read, so
 * nobody drives it. A fleet version that reads it drives it again on its own; otherwise a person
 * settles it from what they find on site, since there is no robot, leg or payload to judge by.
 */
export type UnreadableOrder = components['schemas']['UnreadableOrder'];

/** The alarm the fleet raises while it holds orders it cannot read; its row opens the held list. */
export const UNREADABLE_ORDERS_CODE = 'fleet_unreadable_orders';

/** The orders this fleet cannot read, oldest first; empty without an order ledger. */
export async function fetchUnreadableOrders(token: string, init: SessionRequestInit = {}): Promise<UnreadableOrder[]> {
  return (await (await send('/orders/unreadable', token, init)).json()) as UnreadableOrder[];
}

/**
 * Ends an unreadable order the way a person found the payload: `delivered` completes it, anything
 * else fails it with the reason that its record was unreadable.
 *
 * @throws `Error` with the server's reason: 400 for `elsewhere` without a place, 404 once it is no
 *   longer unreadable (a fleet that reads it took it back).
 */
export async function settleUnreadableOrder(
  orderId: string,
  outcome: SettleOutcome,
  place: string | null,
  token: string,
): Promise<void> {
  await send(`/orders/${encodeURIComponent(orderId)}/settle-unreadable`, token, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(outcome === 'elsewhere' ? { outcome, place } : { outcome }),
  });
}

/** `GET /orders/endings`: how orders ended over the last `days`, from the order ledger. */
export type OrderEndingTally = components['schemas']['OrderEndingTally'];

/**
 * How orders ended over the last `days` (state × end reason × cancel stage × payload place) and
 * people's acts on held orders by what held them.
 *
 * @throws `Error` with the server's reason: 503 while the order ledger is not reached.
 */
export async function fetchOrderEndings(days: number, token: string): Promise<OrderEndingTally> {
  return (await (await send(`/orders/endings?days=${days}`, token)).json()) as OrderEndingTally;
}
