import { recoverSession } from '../../api/client';
import { activeFleetWsUrl } from './fleetSocket';

/**
 * Order submission from the console to Fleet.
 *
 * Orders go to Fleet's `POST /orders`, which sits on the same TLS-aware surface as `/ws` and
 * `/rewind` (ADR-041), so the scheme follows them and authentication is the same bearer token
 * (ADR-029: the browser surface requires no client certificate). They go to Fleet directly rather
 * than through Solution's `/api/v1` because admission and rejection are Fleet's decisions, and the
 * verdict must come back in this response for the dialog to show a rejection in place.
 */

/**
 * Derives the Fleet REST base from the WS URL (`ws://host/ws` becomes `http://host`).
 *
 * One env var (`VITE_FLEET_WS_URL`) sets the scheme for ws, rewind and orders, so a `wss`
 * deployment posts over `https` automatically. The default is the fleet the socket last reached.
 */
export function fleetHttpBase(wsUrl: string = activeFleetWsUrl()): string {
  return wsUrl.replace(/^ws(s?):\/\//, 'http$1://').replace(/\/ws$/, '');
}

/** Software update order as the dialog builds it, before conversion to the wire body. */
export interface SwUpdateOrderRequest {
  /** The single release to install; the screen picks a line and then a version, yielding this id. */
  releaseId: string;
  /** Serial numbers of the target robots (the master data join key); at least one. */
  robots: string[];
}

/**
 * Wire body of `POST /orders`; one shape carries all four kinds (server `SubmitOrderBody`).
 *
 * `kind` tells the server which fields to read, so each kind sends only its own fields. A
 * `job_template` order fills the template's placeholders (`{…}`) through `bindings`, and Fleet
 * substitutes them on admission to expand the missions.
 */
export type ConsoleOrderBody =
  | { kind: 'software_update'; release_id: string; robots: string[] }
  | { kind: 'transport'; origin: string; destination: string; payload_type: string }
  | { kind: 'move'; destination: string; robot?: string }
  | { kind: 'job_template'; template_id: string; bindings: Record<string, string>; robot?: string };

/** `POST /orders` response: the server's verdict on the order. */
export interface SubmitOrderReceipt {
  /** `true` = order admitted (missions created), `false` = rejected. */
  accepted: boolean;
  /** Probe-issued order id, when admitted. */
  orderId?: string;
  /** Number of missions created, when admitted. */
  missionCount?: number;
  /** Rejection reason name (`UnknownRobot`, `NoServicePoint`, ...), when rejected. */
  rejection?: string;
}

/** Server response in snake_case, before mapping to {@link SubmitOrderReceipt}. */
interface RawReceipt {
  accepted: boolean;
  order_id?: string;
  mission_count?: number;
  rejection?: string;
}

/**
 * Submits a console order to Fleet.
 *
 * @throws `Error` carrying the response text on a network failure or a non-2xx status (a 401
 *   only once the session could not be recovered).
 *   A 200 covers both admission and rejection: a rejection is the world's verdict, not a bad
 *   request (ADR-034), so it is read from `accepted` / `rejection`.
 */
export async function submitOrder(
  body: ConsoleOrderBody,
  token: string,
): Promise<SubmitOrderReceipt> {
  const post = (bearer: string) =>
    fetch(`${fleetHttpBase()}/orders`, {
      method: 'POST',
      headers: {
        Authorization: `Bearer ${bearer}`,
        'Content-Type': 'application/json',
      },
      body: JSON.stringify(body),
    });
  let response = await post(token);
  // An expired access token gets one revival through the refresh every REST call shares; a
  // failed refresh ends the session there.
  if (response.status === 401) {
    const fresh = await recoverSession();
    if (fresh) response = await post(fresh);
  }
  if (!response.ok) {
    const detail = await response.text().catch(() => '');
    throw new Error(detail || `HTTP ${response.status}`);
  }
  const raw = (await response.json()) as RawReceipt;
  return {
    accepted: raw.accepted,
    orderId: raw.order_id,
    missionCount: raw.mission_count,
    rejection: raw.rejection,
  };
}

/** Submits a software update order; a thin wrapper over {@link submitOrder}. */
export async function submitSwUpdateOrder(
  body: SwUpdateOrderRequest,
  token: string,
): Promise<SubmitOrderReceipt> {
  return submitOrder(
    { kind: 'software_update', release_id: body.releaseId, robots: body.robots },
    token,
  );
}
