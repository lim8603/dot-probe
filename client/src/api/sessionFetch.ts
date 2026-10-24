import { recoverFleetSession } from './client';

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
  init: RequestInit = {},
): Promise<Response> {
  const call = (bearer: string) =>
    fetch(url, { ...init, headers: { ...init.headers, Authorization: `Bearer ${bearer}` } });
  const response = await call(token);
  if (response.status !== 401) return response;
  const fresh = await recoverFleetSession();
  return fresh ? call(fresh) : response;
}
