import { afterEach, describe, expect, it, vi } from 'vitest';

import { fleetHttpBase, submitOrder, submitSwUpdateOrder } from './orderApi';

describe('fleetHttpBase', () => {
  it('derives http from a ws url (dev)', () => {
    expect(fleetHttpBase('ws://127.0.0.1:8081/ws')).toBe('http://127.0.0.1:8081');
  });

  // One env var (VITE_FLEET_WS_URL) sets the scheme for ws, rewind and orders; a wss deployment
  // posts orders over https because Fleet serves /orders on the same TLS-aware surface as /ws.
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

  // A rejection arrives as 200 with accepted false: it is the world's verdict, not a bad request.
  // The dialog reads `rejection` and shows it in place.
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

  // Job template orders carry the template id and bindings as-is; Fleet substitutes them on admission.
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
