import { afterEach, describe, expect, it, vi } from 'vitest';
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
      new Response(JSON.stringify({ error: '시뮬레이션 모드로 시작하려면 오더 시뮬레이터 를 지정해야 합니다' }), {
        status: 422,
        statusText: 'Unprocessable Entity',
        headers: { 'Content-Type': 'application/json' },
      }),
    );
    await expect(apiClient.get('/solutions/1')).rejects.toMatchObject({
      name: 'ApiError',
      status: 422,
      message: '시뮬레이션 모드로 시작하려면 오더 시뮬레이터 를 지정해야 합니다',
    });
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

  it('on 401 refreshes once and retries the same request', async () => {
    setAuthTokenProvider(() => 'stale');
    const refresh = vi.fn().mockResolvedValue('fresh');
    const expire = vi.fn();
    setSessionHandlers({ refresh, expire });
    const fetchMock = stubSequence([
      new Response('', { status: 401 }),
      jsonOk({ items: [1] }),
    ]);

    await expect(apiClient.get('/solutions')).resolves.toEqual({ items: [1] });
    expect(refresh).toHaveBeenCalledTimes(1);
    expect(expire).not.toHaveBeenCalled();
    expect(fetchMock).toHaveBeenCalledTimes(2);
  });

  /** A failed refresh closes the session; otherwise the screen just looks empty. */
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
