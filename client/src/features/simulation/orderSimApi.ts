import type { SimSnapshot } from './orderSimTypes';

/**
 * order-sim read surface (`GET /state`).
 *
 * The default is the runner's default binding (`ORDER_SIM_HTTP_ADDR=0.0.0.0:21071`). It is a
 * single constant, like the fleet view's `VITE_FLEET_WS_URL`, which is why only one
 * simulator shows up; listing several needs the Solution-to-Fleet lifecycle (`InitFleet`)
 * first.
 */
export const ORDER_SIM_URL: string =
  import.meta.env.VITE_ORDER_SIM_URL ?? 'http://127.0.0.1:21071';

/**
 * One read is one snapshot. Fetching schedules, recent publications and the tally
 * separately would report the lag between them as a tally mismatch.
 *
 * @throws `orderSim:<status>`, so the caller can tell 401 (token) from anything else.
 */
export async function fetchSimState(url: string, token: string): Promise<SimSnapshot> {
  const response = await fetch(`${url}/state`, {
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`orderSim:${response.status}`);
  }
  return (await response.json()) as SimSnapshot;
}

/** What the run bar can do; the same vocabulary as the server's `Control`. */
export type SimControl = 'start' | 'stop' | 'reset';

/**
 * Start, stop or reset from the run bar.
 *
 * The response only says the action was applied (204). The current state comes from
 * `/state`, which is already polled; returning a snapshot here would add a copy of the
 * same fact that goes stale immediately.
 *
 * @throws `orderSim:<status>`: 403 (permission), 404 (unknown action), 409 (no solution has
 * started the simulator) or other.
 */
export async function controlSim(
  url: string,
  token: string,
  action: SimControl,
): Promise<void> {
  const response = await fetch(`${url}/control/${action}`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`orderSim:${response.status}`);
  }
}

/**
 * Targeted cancel: withdraws one row of the recent publications.
 *
 * Success does not mean "cancelled". 202 means the fleet received the request; how far the
 * order had got (`cancel_kind`) is judged by the fleet on its tick and sent on the status
 * stream (ADR-034). So this returns nothing: the row is where the result shows.
 *
 * @throws `orderSim:<status>`, so the caller can tell 403 (permission), 409 (the fleet did
 * not take it) and 502 (fleet unreachable) apart.
 */
export async function cancelSimOrder(
  url: string,
  token: string,
  externalId: string,
): Promise<void> {
  const response = await fetch(`${url}/orders/${encodeURIComponent(externalId)}/cancel`, {
    method: 'POST',
    headers: { Authorization: `Bearer ${token}` },
  });
  if (!response.ok) {
    throw new Error(`orderSim:${response.status}`);
  }
}
