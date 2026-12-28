import { readRefusal } from '../../api/problemText';
import { fetchWithSession, type SessionRequestInit } from '../../api/sessionFetch';
import type { ProblemDetail } from '../../api/types';
import i18n from '../../i18n';
import { fleetHttpBase } from './orderApi';

/**
 * A non-2xx answer from Fleet. The message is in the operator's language where the fleet gave a
 * code for it, and the server's sentence otherwise; `problem` is the error body. See ADR-076.
 */
export class FleetRequestError extends Error {
  readonly status: number;
  readonly problem?: ProblemDetail;

  constructor(message: string, status: number, problem?: ProblemDetail) {
    super(message);
    this.name = 'FleetRequestError';
    this.status = status;
    this.problem = problem;
  }
}

/**
 * How a fleet request failed, for a screen to word: the fleet's own reason, no answer at all, or
 * no fleet token to ask with.
 */
export type FleetFailure = { kind: 'refused'; detail: string } | { kind: 'noAnswer' } | { kind: 'noSession' };

/** Tells a fleet that said why from one that did not answer (`fetch` rejects with a `TypeError`). */
export function fleetFailureOf(error: unknown): FleetFailure {
  if (error instanceof TypeError || error instanceof DOMException) return { kind: 'noAnswer' };
  return { kind: 'refused', detail: error instanceof Error ? error.message : String(error) };
}

/**
 * One request to Fleet's REST surface with the bearer token, reviving an expired access token once
 * through the refresh every REST call shares.
 *
 * @param base - Fleet HTTP base; defaults to the fleet the monitoring socket targets.
 * @throws {@link FleetRequestError} on a non-2xx status.
 */
export async function fleetRequest(
  path: string,
  token: string,
  init: SessionRequestInit = {},
  base: string = fleetHttpBase(),
): Promise<Response> {
  const response = await fetchWithSession(`${base}${path}`, token, init);
  if (!response.ok) {
    const { message, problem } = await readRefusal(response, i18n.getFixedT(null, 'fleet'));
    throw new FleetRequestError(message, response.status, problem);
  }
  return response;
}

/** Whether a failed ask leaves the next address of the floor's fleet worth asking. */
function passesOn(error: unknown): boolean {
  if (error instanceof FleetRequestError) return error.status >= 500;
  // An aborted ask was called off by the screen, not failed by the fleet.
  return !(error instanceof DOMException && error.name === 'AbortError');
}

/**
 * Asks a floor's fleet at each of its addresses in turn, main first, and returns the first answer
 * with the HTTP base that gave it: a backup that took the floor over keeps serving after the main
 * fails. See ADR-082.
 *
 * An address that cannot be reached or answers 5xx passes the ask on; any other refusal ends it,
 * as the next address runs the same fleet. An answer `ours` rejects (a fleet holding another
 * solution, or none) passes it on too, and is returned when no address gives a better one.
 *
 * @param urls - The floor's console WS URLs, main first.
 * @throws When no address answers: the first failure a fleet answered with (a `503` says more
 *   than an unreachable backup), else the first failure. An abort at once.
 */
export async function askFleet<T>(
  urls: readonly string[],
  ask: (base: string) => Promise<T>,
  ours: (value: T) => boolean = () => true,
): Promise<{ value: T; base: string }> {
  let foreign: { value: T; base: string } | null = null;
  let firstError: unknown = null;
  for (const url of urls) {
    const base = fleetHttpBase(url);
    try {
      const value = await ask(base);
      if (ours(value)) return { value, base };
      foreign ??= { value, base };
    } catch (error) {
      if (!passesOn(error)) throw error;
      const answered = error instanceof FleetRequestError;
      if (firstError === null || (answered && !(firstError instanceof FleetRequestError))) firstError = error;
    }
  }
  if (foreign) return foreign;
  throw firstError ?? new Error('no fleet address');
}

/**
 * Asks a floor's fleet at all of its addresses at once and returns the first answer, in `urls`
 * order, that `preferred` accepts, else the first answer at all. Unlike {@link askFleet} no address
 * waits on the one before it, so a main that hangs until the caller's deadline does not hide its
 * backup's answer.
 *
 * @param urls - The floor's console WS URLs, main first.
 * @throws When no address answers: the first address's failure.
 */
export async function askFleetTogether<T>(
  urls: readonly string[],
  ask: (base: string) => Promise<T>,
  preferred: (value: T) => boolean = () => true,
): Promise<{ value: T; base: string }> {
  const answers = await Promise.allSettled(urls.map((url) => ask(fleetHttpBase(url))));
  const answered = answers.flatMap((answer, i) =>
    answer.status === 'fulfilled' ? [{ value: answer.value, base: fleetHttpBase(urls[i]) }] : [],
  );
  const chosen = answered.find((a) => preferred(a.value)) ?? answered[0];
  if (chosen) return chosen;
  throw answers.length > 0 ? (answers[0] as PromiseRejectedResult).reason : new Error('no fleet address');
}
