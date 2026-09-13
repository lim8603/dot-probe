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
  it('page/pageSize 를 스네이크케이스로 직렬화', () => {
    expect(buildPageQuery({ page: 0, pageSize: 20 })).toBe('?page=0&page_size=20');
  });

  it('sort/filter 파라미터 포함', () => {
    const qs = buildPageQuery({ sort: 'name:asc', filters: { status: 'active', tier: 2 } });
    const params = new URLSearchParams(qs.slice(1));
    expect(params.get('sort')).toBe('name:asc');
    expect(params.get('filter[status]')).toBe('active');
    expect(params.get('filter[tier]')).toBe('2');
  });

  it('빈 질의는 빈 문자열', () => {
    expect(buildPageQuery({})).toBe('');
  });
});

describe('apiClient', () => {
  it('토큰 공급자에서 Authorization 을 주입하고 data 를 반환', async () => {
    setAuthTokenProvider(() => 'tok123');
    const fetchFn = stubFetch(jsonOk({ id: '1' }));
    const data = await apiClient.get<{ id: string }>('/users/1');
    expect(data).toEqual({ id: '1' });
    const [url, init] = fetchFn.mock.calls[0] as [string, RequestInit];
    expect(url).toBe('/api/v1/users/1');
    expect((init.headers as Record<string, string>).Authorization).toBe('Bearer tok123');
  });

  it('mutation 에서 If-Match + JSON 본문 전송', async () => {
    const fetchFn = stubFetch(jsonOk({ ok: true }));
    await apiClient.put('/users/1', { name: 'a' }, { ifMatch: 'W/"5"' });
    const init = fetchFn.mock.calls[0][1] as RequestInit;
    const headers = init.headers as Record<string, string>;
    expect(headers['If-Match']).toBe('W/"5"');
    expect(headers['Content-Type']).toBe('application/json');
    expect(init.body).toBe(JSON.stringify({ name: 'a' }));
  });

  it('비정상 응답을 ApiError(problem detail)로 정규화', async () => {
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

  // 우리 서버가 실제로 내는 모양 — 이것을 읽지 못하면 화면이 사유 대신 상태 코드를 보인다.
  it('서버 오류 본문 `{ error }` 를 메시지로 읽는다', async () => {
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

  it('204 No Content 는 undefined 반환', async () => {
    stubFetch(new Response(null, { status: 204 }));
    await expect(apiClient.del('/users/1')).resolves.toBeUndefined();
  });

  it('getWithMeta 는 ETag 를 함께 반환', async () => {
    stubFetch(jsonOk({ id: '1' }, { headers: { 'Content-Type': 'application/json', ETag: 'W/"7"' } }));
    const res = await apiClient.getWithMeta<{ id: string }>('/users/1');
    expect(res.data).toEqual({ id: '1' });
    expect(res.etag).toBe('W/"7"');
  });
});

describe('세션 만료(401) 처리', () => {
  afterEach(() => setSessionHandlers(null));

  function stubSequence(responses: Response[]) {
    const fn = vi.fn();
    responses.forEach((r) => fn.mockResolvedValueOnce(r));
    vi.stubGlobal('fetch', fn);
    return fn;
  }

  it('401 이면 한 번 재발급하고 같은 요청을 재시도한다', async () => {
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

  /** 재발급이 실패하면 세션을 접는다 — 이걸 안 하면 화면이 "데이터 없음"으로 보인다. */
  it('재발급이 실패하면 세션을 만료시킨다', async () => {
    setAuthTokenProvider(() => 'stale');
    const expire = vi.fn();
    setSessionHandlers({ refresh: vi.fn().mockResolvedValue(null), expire });
    stubSequence([new Response('', { status: 401 })]);

    await expect(apiClient.get('/solutions')).rejects.toBeInstanceOf(ApiError);
    expect(expire).toHaveBeenCalledTimes(1);
  });

  /** 재시도분이 또 401 이면 그건 토큰이 아니라 권한 문제다 — 무한 재시도 금지. */
  it('재시도 후의 401 은 다시 재발급하지 않는다', async () => {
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

  /** `/auth/refresh` 자신은 복구 절차를 타면 안 된다(자기 대기 → 교착). */
  it('skipSessionRecovery 요청은 재발급을 부르지 않는다', async () => {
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
