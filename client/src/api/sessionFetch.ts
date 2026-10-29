import { recoverFleetSession } from './client';

/**
 * A request whose headers are a plain record: the bearer is merged in by spreading, which would drop
 * every header held in a `Headers` instance or an entry list.
 */
export type SessionRequestInit = Omit<RequestInit, 'headers'> & { headers?: Record<string, string> };

/**
 * One request with the fleet's token to a server beside Solution (Fleet, order-sim), reviving an
 * expired one once through {@link recoverFleetSession}.
 *
 * It answers the raw response so each caller keeps its own error shape. A 401 whose refresh fails
 * is returned as is, after the session has been closed.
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
  const fresh = await recoverFleetSession();
  return fresh ? call(fresh) : response;
}
