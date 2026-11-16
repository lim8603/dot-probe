import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';
import { fetchWithSession } from '../../api/sessionFetch';
import type { SimSnapshot } from './orderSimTypes';

/**
 * The console's own order simulator, the runner's default binding
 * (`ORDER_SIM_HTTP_ADDR=0.0.0.0:21071`). A solution that chose no simulator install is served
 * by it, and with no simulation running the screen shows it.
 */
export const ORDER_SIM_URL: string =
  import.meta.env.VITE_ORDER_SIM_URL ?? 'http://127.0.0.1:21071';

type OrderSimConsole = components['schemas']['OrderSimConsole'];

/**
 * Where a solution's order simulator console is (`GET /solutions/{id}/order-sim-console`): its
 * install's address, or {@link ORDER_SIM_URL} when the solution chose none.
 *
 * @throws When Solution cannot say (an install carrying a socket address answers 409 with the
 *   reason); the caller must not fall back to the default, which may be another solution's.
 */
export async function fetchOrderSimConsole(solutionId: string, signal?: AbortSignal): Promise<string> {
  const answer = await apiClient.get<OrderSimConsole>(
    `/solutions/${encodeURIComponent(solutionId)}/order-sim-console`,
    { signal },
  );
  const url = answer.url?.trim();
  return url ? url.replace(/\/+$/, '') : ORDER_SIM_URL;
}

/**
 * One read is one snapshot. Fetching schedules, recent publications and the tally
 * separately would report the lag between them as a tally mismatch.
 *
 * @throws `orderSim:<status>`, so the caller can tell 401 (token) from anything else.
 */
export async function fetchSimState(url: string, token: string): Promise<SimSnapshot> {
  const response = await fetchWithSession(`${url}/state`, token);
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
  const response = await fetchWithSession(`${url}/control/${action}`, token, { method: 'POST' });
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
  const response = await fetchWithSession(`${url}/orders/${encodeURIComponent(externalId)}/cancel`, token, { method: 'POST' });
  if (!response.ok) {
    throw new Error(`orderSim:${response.status}`);
  }
}
