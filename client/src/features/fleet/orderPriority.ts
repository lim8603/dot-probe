import type { components } from '../../api/generatedFleet';
import { fleetRequest } from './fleetRest';
import type { OrderLive } from './fleetTypes';

type ChangeOrderPriorityBody = components['schemas']['ChangeOrderPriorityBody'];

/** How urgent an order is, least first: low, normal, high, urgent. */
export const PRIORITY_LEVELS = [0, 1, 2, 3] as const;
export type PriorityLevel = (typeof PRIORITY_LEVELS)[number];

/** The level a frame's number names, or `null` for a number that is none of the four. */
export function priorityLevel(priority: number): PriorityLevel | null {
  return PRIORITY_LEVELS.find((level) => level === priority) ?? null;
}

/**
 * Orders waiting for a robot in the order the fleet offers them work: the most urgent first, and of
 * two alike the one received first, as the frame lists them. See ADR-114.
 */
export function inAssignmentOrder(orders: readonly OrderLive[]): OrderLive[] {
  return [...orders].sort((a, b) => b.priority - a.priority);
}

/** `changed` = in effect and recorded · `unrecorded` = in effect, the ledger's record follows. */
export type PriorityChangeResult = 'changed' | 'unrecorded';

/**
 * Changes how urgent an order waiting for a robot is. Asking for the level it already has succeeds
 * too, so a request sent again after its answer was lost does not fail.
 *
 * @throws `Error` with the server's reason: 409 when a robot took the order meanwhile or it ended,
 *   404 when the fleet holds no such order, 403 below Manager.
 */
export async function changeOrderPriority(
  orderId: string,
  priority: PriorityLevel,
  token: string,
): Promise<PriorityChangeResult> {
  const response = await fleetRequest(`/orders/${encodeURIComponent(orderId)}/priority`, token, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ priority } satisfies ChangeOrderPriorityBody),
  });
  return response.status === 202 ? 'unrecorded' : 'changed';
}
