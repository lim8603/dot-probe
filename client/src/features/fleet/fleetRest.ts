import { recoverSession } from '../../api/client';
import { fleetHttpBase } from './orderApi';

/**
 * One request to Fleet's REST surface with the bearer token, reviving an expired access token once
 * through the refresh every REST call shares.
 *
 * @param base - Fleet HTTP base; defaults to the fleet the monitoring socket targets.
 * @throws `Error` carrying the server's text (or `HTTP <status>`) on a non-2xx status.
 */
export async function fleetRequest(
  path: string,
  token: string,
  init: RequestInit = {},
  base: string = fleetHttpBase(),
): Promise<Response> {
  const call = (bearer: string) =>
    fetch(`${base}${path}`, {
      ...init,
      headers: { ...init.headers, Authorization: `Bearer ${bearer}` },
    });
  let response = await call(token);
  if (response.status === 401) {
    const fresh = await recoverSession();
    if (fresh) response = await call(fresh);
  }
  if (!response.ok) {
    const detail = await response.text().catch(() => '');
    throw new Error(detail || `HTTP ${response.status}`);
  }
  return response;
}
