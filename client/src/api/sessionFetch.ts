import { recoverFleetSession } from './client';

/**
 * A request whose headers are a plain record: the bearer is merged in by spreading, which would drop
 * every header held in a `Headers` instance or an entry list.
 */
export type SessionRequestInit = Omit<RequestInit, 'headers'> & { headers?: Record<string, string> };

/**
 * Per server origin, a token that server refused although it came fresh from a refresh. Refreshing
 * again would not mend that (the server does not trust this console's tokens), and each screen
 * polls several paths every few seconds, so without it every poll would rotate the session anew.
 */
const refusedFresh = new Map<string, string>();

/**
 * One request with the fleet's token to a server beside Solution (Fleet, order-sim), reviving an
 * expired one once through {@link recoverFleetSession}.
 *
 * It answers the raw response so each caller keeps its own error shape. A 401 whose refresh brings
 * no token is returned as is: the session has been closed if the server refused it, and is kept if
 * nothing answered, so the next call tries again. A 401 to a token the same server already refused
 * fresh is returned as is without refreshing; a token changed by other means is tried again.
 */
export async function fetchWithSession(
  url: string,
  token: string,
  init: SessionRequestInit = {},
): Promise<Response> {
  const call = (bearer: string) =>
    fetch(url, { ...init, headers: { ...init.headers, Authorization: `Bearer ${bearer}` } });
  const response = await call(token);
  if (response.status !== 401) return response;
  // Callers name servers by absolute URL; anything else is keyed as written.
  const origin = URL.canParse(url) ? new URL(url).origin : url;
  if (refusedFresh.get(origin) === token) return response;
  const fresh = await recoverFleetSession();
  if (!fresh) return response;
  const retried = await call(fresh);
  if (retried.status === 401) refusedFresh.set(origin, fresh);
  else refusedFresh.delete(origin);
  return retried;
}
