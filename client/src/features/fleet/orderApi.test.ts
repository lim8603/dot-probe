import { afterEach, describe, expect, it, vi } from 'vitest';

import { fleetHttpBase, submitOrder, submitSwUpdateOrder } from './orderApi';

describe('fleetHttpBase', () => {
  it('derives http from a ws url (dev)', () => {
    expect(fleetHttpBase('ws://127.0.0.1:8081/ws')).toBe('http://127.0.0.1:8081');
  });

  // 한 env(VITE_FLEET_WS_URL)가 ws·rewind·orders 스킴을 함께 정한다 — wss 배포는
  // 이 POST 도 https 로 나간다 (Fleet /orders 가 /ws 와 같은 TLS-aware 표면이라서).
  it('derives https from a wss url', () => {
    expect(fleetHttpBase('wss://fleet.example.com/ws')).toBe('https://fleet.example.com');
  });
});

describe('submitSwUpdateOrder', () => {
  afterEach(() => vi.restoreAllMocks());

  it('posts software_update with the release and target serials, mapping the receipt', async () => {
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      json: async () => ({ accepted: true, order_id: 'o-1', mission_count: 2 }),
    });
    vi.stubGlobal('fetch', fetchMock);

    const receipt = await submitSwUpdateOrder({ releaseId: 'rel-1', robots: ['R-1', 'R-2'] }, 'tok');

    expect(receipt).toEqual({
      accepted: true,
      orderId: 'o-1',
      missionCount: 2,
      rejection: undefined,
    });
    const [url, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(url).toMatch(/\/orders$/);
    expect(init.method).toBe('POST');
    expect((init.headers as Record<string, string>).Authorization).toBe('Bearer tok');
    expect(JSON.parse(init.body as string)).toEqual({
      kind: 'software_update',
      release_id: 'rel-1',
      robots: ['R-1', 'R-2'],
    });
  });

  // 거부는 200(accepted:false) 로 온다 — 잘못된 요청이 아니라 세계의 판정이라
  // HTTP 오류가 아니다. 다이얼로그는 rejection 을 읽어 제자리에서 보여 준다.
  it('maps a rejection receipt (200, accepted false)', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({ accepted: false, rejection: 'NoServicePoint' }),
      }),
    );

    const receipt = await submitSwUpdateOrder({ releaseId: 'rel-1', robots: ['R-1'] }, 'tok');

    expect(receipt.accepted).toBe(false);
    expect(receipt.rejection).toBe('NoServicePoint');
  });

  // 작업양식 팔 — 고른 양식 id 와 자리 값을 그대로 전선에 싣는다(Fleet 이 접수 시 치환).
  it('posts job_template with the template id and bindings', async () => {
    const fetchMock = vi.fn().mockResolvedValue({
      ok: true,
      json: async () => ({ accepted: true, order_id: 'o-9', mission_count: 1 }),
    });
    vi.stubGlobal('fetch', fetchMock);

    const receipt = await submitOrder(
      { kind: 'job_template', template_id: 'jt-1', bindings: { station: 'STK-01' } },
      'tok',
    );

    expect(receipt.accepted).toBe(true);
    const [, init] = fetchMock.mock.calls[0] as [string, RequestInit];
    expect(JSON.parse(init.body as string)).toEqual({
      kind: 'job_template',
      template_id: 'jt-1',
      bindings: { station: 'STK-01' },
    });
  });

  it('throws with the server text on a non-ok status (wire validation)', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue({
        ok: false,
        status: 400,
        text: async () => 'release_id is required',
      }),
    );

    await expect(submitSwUpdateOrder({ releaseId: '', robots: [] }, 'tok')).rejects.toThrow(
      'release_id is required',
    );
  });
});
