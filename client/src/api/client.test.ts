import { afterEach, describe, expect, it, vi } from 'vitest';
import i18n from '../i18n';
import { apiClient, buildPageQuery, setAuthTokenProvider, setSessionHandlers } from './client';
import { ApiError } from './types';

function stubFetch(response: Response) {
  const fn = vi.fn().mockResolvedValue(response);
  vi.stubGlobal('fetch', fn);
  return fn;
}

function jsonOk(body: unknown, init: ResponseInit = {}) {
  return new Response(JSON.stringify(body), {
    status: 200,
    headers: { 'Content-Type': 'application/json' },
    ...init,
  });
}

afterEach(() => {
  vi.unstubAllGlobals();
  setAuthTokenProvider(() => null);
});

describe('buildPageQuery', () => {
  it('serialises page/pageSize in snake_case', () => {
    expect(buildPageQuery({ page: 0, pageSize: 20 })).toBe('?page=0&page_size=20');
  });

  it('includes sort/filter parameters', () => {
    const qs = buildPageQuery({ sort: 'name:asc', filters: { status: 'active', tier: 2 } });
    const params = new URLSearchParams(qs.slice(1));
    expect(params.get('sort')).toBe('name:asc');
    expect(params.get('filter[status]')).toBe('active');
    expect(params.get('filter[tier]')).toBe('2');
  });

  it('an empty query is an empty string', () => {
    expect(buildPageQuery({})).toBe('');
  });
});

describe('apiClient', () => {
  it('injects Authorization from the token provider and returns data', async () => {
    setAuthTokenProvider(() => 'tok123');
    const fetchFn = stubFetch(jsonOk({ id: '1' }));
    const data = await apiClient.get<{ id: string }>('/users/1');
    expect(data).toEqual({ id: '1' });
    const [url, init] = fetchFn.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v1/users/1');
    expect((init.headers as Record<string, string>).Authorization).toBe('Bearer tok123');
  });

  it('sends If-Match and a JSON body on a mutation', async () => {
    const fetchFn = stubFetch(jsonOk({ ok: true }));
    await apiClient.put('/users/1', { name: 'a' }, { ifMatch: 'W/"5"' });
    const init = fetchFn.mock.calls[0][1] as RequestInit;
    const headers = init.headers as Record<string, string>;
    expect(headers['If-Match']).toBe('W/"5"');
    expect(headers['Content-Type']).toBe('application/json');
    expect(init.body).toBe(JSON.stringify({ name: 'a' }));
  });

  it('normalises a non-OK response into an ApiError with the problem detail', async () => {
    stubFetch(
      new Response(JSON.stringify({ title: 'Conflict', detail: 'stale', status: 409 }), {
        status: 409,
        statusText: 'Conflict',
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    await expect(apiClient.get('/users/1')).rejects.toMatchObject({
      name: 'ApiError',
      status: 409,
      message: 'stale',
    });
  });

  // The shape our server really sends; without reading it the screen shows a status code instead of the reason.
  it('reads the server error body `{ error }` as the message', async () => {
    stubFetch(
      new Response(JSON.stringify({ error: 'serial number is required' }), {
        status: 422,
        statusText: 'Unprocessable Entity',
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    await expect(apiClient.get('/solutions/1')).rejects.toMatchObject({
      name: 'ApiError',
      status: 422,
      message: 'serial number is required',
    });
  });

  it('words a coded server error in the console language', async () => {
    const coded = () =>
      new Response(
        JSON.stringify({ error: 'choose the simulators', reason_code: 'solution.simulators_missing', reason_params: {} }),
        { status: 422, headers: { 'Content-Type': 'application/json' } },
      );
    stubFetch(coded());
    await expect(apiClient.get('/solutions/1')).rejects.toMatchObject({
      status: 422,
      message: i18n.getFixedT('ko', 'solution')('server.solution.simulators_missing'),
      problem: { error: 'choose the simulators' },
    });
    await i18n.changeLanguage('en');
    try {
      stubFetch(coded());
      await expect(apiClient.get('/solutions/1')).rejects.toMatchObject({
        message: i18n.getFixedT('en', 'solution')('server.solution.simulators_missing'),
      });
    } finally {
      await i18n.changeLanguage('ko');
    }
  });

  it('returns undefined on 204 No Content', async () => {
    stubFetch(new Response(null, { status: 204 }));
    await expect(apiClient.del('/users/1')).resolves.toBeUndefined();
  });

  it('getWithMeta returns the ETag with the data', async () => {
    stubFetch(jsonOk({ id: '1' }, { headers: { 'Content-Type': 'application/json', ETag: 'W/"7"' } }));
    const res = await apiClient.getWithMeta<{ id: string }>('/users/1');
    expect(res.data).toEqual({ id: '1' });
    expect(res.etag).toBe('W/"7"');
  });
});

describe('session expiry (401) handling', () => {
  afterEach(() => setSessionHandlers(null));

  function stubSequence(responses: Response[]) {
    const fn = vi.fn();
    responses.forEach((r) => fn.mockResolvedValueOnce(r));
    vi.stubGlobal('fetch', fn);
    return fn;
  }

  /** The store's refresh handler replaces the token; the double does the same. */
  function rotatingSession() {
    let token = 'stale';
    setAuthTokenProvider(() => token);
    const refresh = vi.fn(async () => {
      token = 'fresh';
      return token;
    });
    const expire = vi.fn();
    setSessionHandlers({ refresh, expire });
    return { refresh, expire };
  }

  function authorizationOf(fetchMock: ReturnType<typeof vi.fn>, call: number) {
    const init = fetchMock.mock.calls[call][1] as RequestInit;
    return (init.headers as Record<string, string>).Authorization;
  }

  it('on 401 refreshes once and retries the same request with the new token', async () => {
    const { refresh, expire } = rotatingSession();
    const fetchMock = stubSequence([
      new Response('', { status: 401 }),
      jsonOk({ items: [1] }),
    ]);

    await expect(apiClient.get('/solutions')).resolves.toEqual({ items: [1] });
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(expire).not.toHaveBeenCalled();
    expect(fetchMock).toHaveBeenCalledTimes(2);
    expect(authorizationOf(fetchMock, 0)).toBe('Bearer stale');
    expect(authorizationOf(fetchMock, 1)).toBe('Bearer fresh');
  });

  /** Tiles, previews and reference sheets take the same recovery as JSON requests. */
  it('a binary GET refreshes on 401 and retries with the new token', async () => {
    const { refresh, expire } = rotatingSession();
    const fetchMock = stubSequence([
      new Response('', { status: 401 }),
      new Response(new Blob(['png']), { status: 200 }),
    ]);

    const blob = await apiClient.getBlob('/maps/m/versions/v/tiles/0/0/0');
    expect(await blob.text()).toBe('png');
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(expire).not.toHaveBeenCalled();
    expect(authorizationOf(fetchMock, 1)).toBe('Bearer fresh');
    const init = fetchMock.mock.calls[1][1] as RequestInit;
    expect((init.headers as Record<string, string>).Accept).toBeUndefined();
  });

  it('a binary GET expires the session when the refresh fails', async () => {
    setAuthTokenProvider(() => 'stale');
    const expire = vi.fn();
    setSessionHandlers({ refresh: vi.fn().mockResolvedValue(null), expire });
    stubSequence([new Response('', { status: 401 })]);

    await expect(apiClient.getBlob('/maps/m/preview')).rejects.toBeInstanceOf(ApiError);
    expect(expire).toHaveBeenCalledTimes(1);
  });

  /** A refused refresh closes the session; otherwise the screen just looks empty. */
  it('expires the session when the refresh fails', async () => {
    setAuthTokenProvider(() => 'stale');
    const expire = vi.fn();
    setSessionHandlers({ refresh: vi.fn().mockResolvedValue(null), expire });
    stubSequence([new Response('', { status: 401 })]);

    await expect(apiClient.get('/solutions')).rejects.toBeInstanceOf(ApiError);
    expect(expire).toHaveBeenCalledTimes(1);
  });

  /** A second 401 on the retry is a permission problem, not a token one: no endless retries. */
  it('does not refresh again on a 401 after the retry', async () => {
    setAuthTokenProvider(() => 'stale');
    const refresh = vi.fn().mockResolvedValue('fresh');
    setSessionHandlers({ refresh, expire: vi.fn() });
    const fetchMock = stubSequence([
      new Response('', { status: 401 }),
      new Response('', { status: 401 }),
    ]);

    await expect(apiClient.get('/solutions')).rejects.toBeInstanceOf(ApiError);
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  /** `/auth/refresh` itself must not go through recovery (it would wait on itself and deadlock). */
  it('a skipSessionRecovery request never calls refresh', async () => {
    const refresh = vi.fn();
    const expire = vi.fn();
    setSessionHandlers({ refresh, expire });
    stubSequence([new Response('', { status: 401 })]);

    await expect(
      apiClient.post('/auth/refresh', {}, { skipSessionRecovery: true }),
    ).rejects.toBeInstanceOf(ApiError);
    expect(refresh).not.toHaveBeenCalled();
    expect(expire).not.toHaveBeenCalled();
  });
});

/** The whole path: the client, the store's refresh and what `fetch` does to the refresh request. */
describe('a refresh through the store', () => {
  afterEach(() => setSessionHandlers(null));

  const tokens = {
    access_token: 'fresh',
    refresh_token: 'ref-2',
    fleet_token: 'flt-2',
    user_id: 'u1',
    role: 'Operator',
    language: null,
  };

  /** A signed-in console whose access token has expired, with `refresh` answering the renewal. */
  async function expiredConsole(refresh: () => Promise<Response>) {
    vi.resetModules();
    const { store } = await import('../app/store');
    const client = await import('./client');
    const { login } = await import('../features/auth/authSlice');
    const user = { id: 'u1', name: 'u1', role: 'operator' };
    store.dispatch({
      type: login.fulfilled.type,
      payload: { token: 'stale', refreshToken: 'ref', fleetToken: 'flt', user },
    });
    const server = { refresh };
    vi.stubGlobal(
      'fetch',
      vi.fn(async (url: string, init: RequestInit) => {
        if (url.endsWith('/auth/refresh')) return server.refresh();
        const { Authorization } = init.headers as Record<string, string>;
        return Authorization === 'Bearer fresh' ? jsonOk({ items: [] }) : new Response('', { status: 401 });
      }),
    );
    return { store, client, server };
  }

  const status = (code: number) => async () => new Response('', { status: code });
  const thrown = (error: Error) => async (): Promise<Response> => {
    throw error;
  };

  it.each([
    ['no connection, or a request cut off by leaving the page', thrown(new TypeError('Failed to fetch'))],
    ['a request still open at its deadline', thrown(new DOMException('timed out', 'TimeoutError'))],
    ['a proxy whose server is down', status(502)],
    ['a server error', status(500)],
    ['an answer that is not a token pair', async () => new Response('<html></html>', { status: 200 })],
  ])('keeps the session on %s, fails the request and renews on the next try', async (_name, unanswered) => {
    const { store, client, server } = await expiredConsole(unanswered);

    const failed = await client.apiClient.get('/solutions').catch((error: unknown) => error);
    expect(failed).toBeInstanceOf(Error);
    // The request failed for want of an answer, not because the server refused the session.
    expect(failed).not.toHaveProperty('status', 401);
    expect(store.getState().auth.token).toBe('stale');
    await expect(client.recoverSession()).resolves.toBeNull();
    expect(store.getState().auth.token).toBe('stale');

    server.refresh = async () => jsonOk(tokens);
    await expect(client.apiClient.get('/solutions')).resolves.toEqual({ items: [] });
    expect(store.getState().auth.refreshToken).toBe('ref-2');
  });

  /** One refresh is shared by every recovery, so one that never settles would hold them all. */
  it('puts a deadline on the refresh request', async () => {
    const { client } = await expiredConsole(async () => jsonOk(tokens));

    await client.recoverSession();
    const [url, init] = vi.mocked(fetch).mock.calls[0] as [string, RequestInit];
    expect(url).toContain('/auth/refresh');
    expect(init.signal).toBeInstanceOf(AbortSignal);
  });

  it.each([
    ['an invalid or expired refresh token', 401],
    ['a locked account', 423],
  ])('ends the session when the server refuses %s', async (_name, code) => {
    const { store, client } = await expiredConsole(status(code));

    await expect(client.apiClient.get('/solutions')).rejects.toHaveProperty('status', 401);
    expect(store.getState().auth.token).toBeNull();
  });
});
