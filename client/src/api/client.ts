import { ApiError, type PageQuery, type ProblemDetail } from './types';

/**
 * REST API client.
 *
 * - Base URL: `VITE_API_BASE_URL` (default `/api/v1`).
 * - Auth: a Bearer token from the registered token provider.
 * - Errors: a non-OK response becomes an `ApiError`.
 * - Optimistic locking: `ifMatch` becomes an If-Match header; the `*WithMeta` calls expose the
 *   response ETag.
 */

const BASE_URL = import.meta.env.VITE_API_BASE_URL ?? '/api/v1';

type TokenProvider = () => string | null;
let tokenProvider: TokenProvider = () => null;

/**
 * Registers the auth token provider. The store registers it, which keeps this module free of a
 * store import cycle.
 */
export function setAuthTokenProvider(provider: TokenProvider): void {
  tokenProvider = provider;
}

let fleetTokenProvider: TokenProvider = () => null;

/** Registers the provider of the fleet's token; the store registers it, as for the access token. */
export function setFleetTokenProvider(provider: TokenProvider): void {
  fleetTokenProvider = provider;
}

/**
 * The token the fleet and the order simulator take, read at call time so a reconnect after a
 * refresh never reuses a stale one.
 *
 * Never the access token: the console reaches a fleet at an address master data names, and
 * Solution refuses this token, so whoever answers there gets nothing for Solution's API.
 * See ADR-029.
 */
export function currentFleetToken(): string | null {
  return fleetTokenProvider();
}

/**
 * Session expiry handlers.
 *
 * The access token lives 15 minutes by default. When nobody handled 401, an expired session
 * looked like an empty screen rather than an error: the fleet view reported no running live
 * solution while the database had one.
 *
 * So 401 is handled here, once: try one refresh with the refresh token, and close the session
 * if that fails. Leaving 401 to each caller guarantees that some of them quietly draw empty
 * lists.
 */
type SessionHandlers = {
  /** Obtains a new token pair and returns the new access token, or `null` on failure. */
  refresh: () => Promise<string | null>;
  /** The session cannot be recovered; log out. */
  expire: () => void;
};

let sessionHandlers: SessionHandlers | null = null;

export function setSessionHandlers(handlers: SessionHandlers | null): void {
  sessionHandlers = handlers;
}

/**
 * Concurrent 401s share the one refresh in flight instead of each starting their own, so the
 * store ends up with a single new token pair. The server does not revoke the old refresh token
 * yet (it stays valid until it expires), so parallel refreshes would not fail today; sharing keeps
 * this correct once server-side revocation lands.
 */
let refreshInFlight: Promise<string | null> | null = null;

async function refreshOnce(): Promise<string | null> {
  if (!sessionHandlers) return null;
  refreshInFlight ??= sessionHandlers.refresh().finally(() => {
    refreshInFlight = null;
  });
  return refreshInFlight;
}

/**
 * Whether this document is being left: a reload, or a navigation to another page.
 *
 * Leaving cuts off every request in flight, a refresh among them, and a refresh cut off that way
 * says nothing about the session. Ending the session then would clear the saved one before the
 * next page reads it, so a reload that met a refresh would land on the login screen. `pagehide`
 * comes before the cut-off requests settle; a page restored from the back-forward cache
 * (`pageshow`) is live again.
 */
let leavingPage = false;
if (typeof window !== 'undefined') {
  window.addEventListener('pagehide', () => {
    leavingPage = true;
  });
  window.addEventListener('pageshow', () => {
    leavingPage = false;
  });
}

/** Closes the session after a refresh failed, unless the page is being left. */
function expireSession(): void {
  if (!leavingPage) sessionHandlers?.expire();
}

/**
 * Session recovery for paths outside fetch (the Fleet WS and others).
 *
 * It shares the same single-flight refresh as REST 401s, so a socket reconnect and a REST retry
 * at the same moment use one refresh and one resulting token pair.
 *
 * @returns The new access token, or `null` if the session cannot be recovered (the session is
 * then closed as well).
 */
export async function recoverSession(): Promise<string | null> {
  const fresh = await refreshOnce();
  if (!fresh) expireSession();
  return fresh;
}

/**
 * {@link recoverSession} for the fleet's token: the same single refresh, which brings a new fleet
 * token with the pair.
 *
 * @returns The new fleet token, or `null` if the session cannot be recovered.
 */
export async function recoverFleetSession(): Promise<string | null> {
  return (await recoverSession()) ? currentFleetToken() : null;
}

export interface RequestOptions {
  signal?: AbortSignal;
  /** Optimistic locking: sent as If-Match on PUT/PATCH/DELETE. */
  ifMatch?: string;
  headers?: Record<string, string>;
  /** Internal: marks the retry after a token refresh so it cannot retry forever. */
  retriedAfterRefresh?: boolean;
  /**
   * A 401 on this request skips session recovery.
   *
   * `/auth/refresh` itself must set this: a refresh request that gets 401 and then waits for a
   * refresh **waits on its own promise** and never settles, leaving an ended session that never
   * logs out.
   */
  skipSessionRecovery?: boolean;
}

export interface ApiResponse<T> {
  data: T;
  etag: string | null;
}

/**
 * Builds the pagination, sort and filter query string
 * (`?page=0&page_size=20&sort=field:asc&filter[x]=y`; `page` is 0-based).
 */
export function buildPageQuery(query: PageQuery): string {
  const params = new URLSearchParams();
  if (query.page !== undefined) params.set('page', String(query.page));
  if (query.pageSize !== undefined) params.set('page_size', String(query.pageSize));
  if (query.sort) params.set('sort', query.sort);
  for (const [key, value] of Object.entries(query.filters ?? {})) {
    params.set(`filter[${key}]`, String(value));
  }
  const qs = params.toString();
  return qs ? `?${qs}` : '';
}

async function parseBody(response: Response): Promise<unknown> {
  const text = await response.text();
  if (!text) return undefined;
  try {
    return JSON.parse(text);
  } catch {
    return text;
  }
}

async function toApiError(response: Response): Promise<ApiError> {
  const parsed = await parseBody(response).catch(() => undefined);
  const problem = parsed && typeof parsed === 'object' ? (parsed as ProblemDetail) : undefined;
  // Our servers send `{ error }`. Without reading it, the reason the server wrote collapses into
  // "422 Unprocessable Entity" and never reaches the user. The standard problem shape is checked
  // first, then ours.
  const message =
    problem?.detail ??
    problem?.title ??
    (typeof problem?.error === 'string' && problem.error ? problem.error : undefined) ??
    `${response.status} ${response.statusText}`;
  return new ApiError(response.status, message, problem);
}

/**
 * Sends one request and returns the successful response; the one path every call takes, so a
 * binary GET recovers an expired session exactly as a JSON request does.
 *
 * @param accept The `Accept` header, or `undefined` to leave it to the browser (binary bodies).
 */
async function send(
  method: string,
  path: string,
  body: unknown,
  options: RequestOptions,
  accept: string | undefined,
): Promise<Response> {
  const headers: Record<string, string> = { ...(accept ? { Accept: accept } : {}), ...options.headers };
  // An Authorization header passed by the caller wins; the provider token fills in otherwise.
  const token = tokenProvider();
  if (token && !headers.Authorization) headers.Authorization = `Bearer ${token}`;
  if (options.ifMatch) headers['If-Match'] = options.ifMatch;

  let payload: string | FormData | undefined;
  if (body instanceof FormData) {
    // The browser sets the multipart Content-Type together with its boundary.
    payload = body;
  } else if (body !== undefined) {
    headers['Content-Type'] = 'application/json';
    payload = JSON.stringify(body);
  }

  const url = path.startsWith('http') ? path : `${BASE_URL}${path}`;
  const response = await fetch(url, { method, headers, body: payload, signal: options.signal });

  // An expired access token gets one revival. Exactly one retry: a second 401 is a permission
  // problem or a session that really ended. Requests where the caller passed Authorization itself
  // (login, refresh) are left alone.
  if (
    response.status === 401 &&
    !options.retriedAfterRefresh &&
    !options.skipSessionRecovery &&
    !options.headers?.Authorization
  ) {
    const fresh = await refreshOnce();
    if (fresh) {
      return send(method, path, body, { ...options, retriedAfterRefresh: true }, accept);
    }
    expireSession();
  }

  if (!response.ok) throw await toApiError(response);
  return response;
}

async function request<T>(
  method: string,
  path: string,
  body?: unknown,
  options: RequestOptions = {},
): Promise<ApiResponse<T>> {
  const response = await send(method, path, body, options, 'application/json');
  const etag = response.headers.get('ETag');
  const data = (response.status === 204 ? undefined : await parseBody(response)) as T;
  return { data, etag };
}

async function requestData<T>(
  method: string,
  path: string,
  body?: unknown,
  options?: RequestOptions,
): Promise<T> {
  return (await request<T>(method, path, body, options)).data;
}

/** REST client. Most calls return only the data; use the `*WithMeta` calls when the ETag is needed. */
export const apiClient = {
  get: <T>(path: string, options?: RequestOptions) => requestData<T>('GET', path, undefined, options),
  post: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    requestData<T>('POST', path, body, options),
  /** multipart/form-data POST (for example a software upload). */
  postForm: <T>(path: string, form: FormData, options?: RequestOptions) =>
    requestData<T>('POST', path, form, options),
  put: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    requestData<T>('PUT', path, body, options),
  patch: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    requestData<T>('PATCH', path, body, options),
  del: <T>(path: string, options?: RequestOptions) => requestData<T>('DELETE', path, undefined, options),
  /** Returns the response data together with its ETag, for optimistic locking. */
  getWithMeta: <T>(path: string, options?: RequestOptions) => request<T>('GET', path, undefined, options),
  /** Returns the updated entity with its new ETag, so a successful save applies without a refetch. */
  putWithMeta: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    request<T>('PUT', path, body, options),
  /**
   * POST counterpart of putWithMeta for transition actions; the server sends an ETag on those
   * responses too.
   */
  postWithMeta: <T>(path: string, body?: unknown, options?: RequestOptions) =>
    request<T>('POST', path, body, options),
  /**
   * Binary GET, for non-JSON responses such as background tiles and previews.
   *
   * Tiles sit behind auth, so `<img src>` cannot fetch them (it cannot send headers). Callers
   * fetch the blob here and hand it on as an object URL.
   */
  getBlob: async (path: string, options: RequestOptions = {}): Promise<Blob> =>
    (await send('GET', path, undefined, options, undefined)).blob(),
};
