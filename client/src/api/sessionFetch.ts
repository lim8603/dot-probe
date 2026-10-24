import { recoverSession } from './client';

/**
 * One request with the bearer token to a server that takes this session's token beside Solution
 * (Fleet, order-sim), reviving an expired access token once through {@link recoverSession}.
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
  const fresh = await recoverSession();
  return fresh ? call(fresh) : response;
}
