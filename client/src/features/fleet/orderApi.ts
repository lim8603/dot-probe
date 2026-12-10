import type { components } from '../../api/generatedFleet';
import { fetchWithSession } from '../../api/sessionFetch';
import { activeFleetWsUrl } from './fleetSocket';

type SubmitOrderBody = components['schemas']['SubmitOrderBody'];
type WireReceipt = components['schemas']['SubmitOrderReceipt'];
type OrderKind = components['schemas']['ConsoleOrderKind'];
/** The named fields of the wire body, made required: the ones a kind cannot go without. */
type Needs<K extends keyof SubmitOrderBody> = Required<Pick<SubmitOrderBody, K>>;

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
 * Wire body of `POST /orders`, one variant per kind, built from the generated `SubmitOrderBody`.
 *
 * The server reads one shape for all four kinds with every field optional; `kind` tells it which
 * to read. Each variant here requires the fields its kind needs and sends only those, so a dialog
 * tab cannot post a kind without them. A `job_template` order fills the template's placeholders
 * (`{…}`) through `bindings`, and Fleet substitutes them on admission to expand the missions.
 */
export type ConsoleOrderBody =
  | ({ kind: Extract<OrderKind, 'software_update'> } & Needs<'release_id' | 'robots'>)
  | ({ kind: Extract<OrderKind, 'transport'> } & Needs<'origin' | 'destination' | 'payload_type'> & Pick<SubmitOrderBody, 'robot'>)
  | ({ kind: Extract<OrderKind, 'move'> } & Needs<'destination'> & Pick<SubmitOrderBody, 'robot'>)
  | ({ kind: Extract<OrderKind, 'job_template'> } & Needs<'template_id' | 'bindings'> & Pick<SubmitOrderBody, 'robot'>);

/** `POST /orders` response: the server's verdict on the order, in the dialog's terms. */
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
  const wire: SubmitOrderBody = body;
  const response = await fetchWithSession(`${fleetHttpBase()}/orders`, token, {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(wire),
  });
  if (!response.ok) {
    const detail = await response.text().catch(() => '');
    throw new Error(detail || `HTTP ${response.status}`);
  }
  const raw = (await response.json()) as WireReceipt;
  return {
    accepted: raw.accepted,
    orderId: raw.order_id ?? undefined,
    missionCount: raw.mission_count ?? undefined,
    rejection: raw.rejection ?? undefined,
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
