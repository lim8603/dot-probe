import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';
import { readRefusal } from '../../api/problemText';
import { fetchWithSession, type SessionRequestInit } from '../../api/sessionFetch';
import type { ProblemDetail } from '../../api/types';
import i18n from '../../i18n';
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
 * A non-2xx answer from the order simulator. The message is in the operator's language where the
 * simulator gave a code for it, and the server's sentence otherwise; `problem` is the error body.
 * See ADR-076.
 */
export class OrderSimRequestError extends Error {
  readonly status: number;
  readonly problem?: ProblemDetail;

  constructor(message: string, status: number, problem?: ProblemDetail) {
    super(message);
    this.name = 'OrderSimRequestError';
    this.status = status;
    this.problem = problem;
  }
}

/** One request to the order simulator; a non-2xx status is thrown as {@link OrderSimRequestError}. */
async function simRequest(url: string, token: string, init?: SessionRequestInit): Promise<Response> {
  const response = await fetchWithSession(url, token, init);
  if (!response.ok) {
    const { message, problem } = await readRefusal(response, i18n.getFixedT(null, 'simulation'));
    throw new OrderSimRequestError(message, response.status, problem);
  }
  return response;
}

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
 * @throws {@link OrderSimRequestError}, whose status tells 401 (token) from anything else.
 */
export async function fetchSimState(url: string, token: string): Promise<SimSnapshot> {
  const response = await simRequest(`${url}/state`, token);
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
 * @throws {@link OrderSimRequestError}: 403 (permission), 404 (unknown action), 409 (no solution has
 * started the simulator) or other.
 */
export async function controlSim(
  url: string,
  token: string,
  action: SimControl,
): Promise<void> {
  await simRequest(`${url}/control/${action}`, token, { method: 'POST' });
}

/**
 * Targeted cancel: withdraws one row of the recent publications.
 *
 * Success does not mean "cancelled". 202 means the fleet received the request; how far the
 * order had got (`cancel_kind`) is judged by the fleet on its tick and sent on the status
 * stream (ADR-034). So this returns nothing: the row is where the result shows.
 *
 * @throws {@link OrderSimRequestError}, whose status tells 403 (permission), 409 (the fleet did
 * not take it) and 502 (fleet unreachable) apart.
 */
export async function cancelSimOrder(
  url: string,
  token: string,
  externalId: string,
): Promise<void> {
  await simRequest(`${url}/orders/${encodeURIComponent(externalId)}/cancel`, token, { method: 'POST' });
}
