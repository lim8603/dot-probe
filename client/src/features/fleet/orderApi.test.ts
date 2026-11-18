import { afterEach, describe, expect, it, vi } from 'vitest';

import { fleetHttpBase, submitOrder, submitSwUpdateOrder } from './orderApi';

const recoverFleetSession = vi.hoisted(() => vi.fn<() => Promise<string | null>>());
vi.mock('../../api/client', () => ({ recoverFleetSession }));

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

  // The generated receipt types absent fields as nullable; the dialog's receipt reads them as absent.
  it('reads null receipt fields as absent', async () => {
    vi.stubGlobal(
      'fetch',
      vi.fn().mockResolvedValue({
        ok: true,
        json: async () => ({ accepted: false, order_id: null, mission_count: null, rejection: 'NoRoute' }),
      }),
    );

    const receipt = await submitSwUpdateOrder({ releaseId: 'rel-1', robots: ['R-1'] }, 'tok');

    expect(receipt).toEqual({ accepted: false, orderId: undefined, missionCount: undefined, rejection: 'NoRoute' });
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

/** An expired token on `/orders` takes the same one revival as every other REST call. */
describe('submitOrder session expiry', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    recoverFleetSession.mockReset();
  });

  function stubSequence(responses: Array<Partial<Response>>) {
    const fn = vi.fn();
    responses.forEach((r) => fn.mockResolvedValueOnce(r));
    vi.stubGlobal('fetch', fn);
    return fn;
  }

  it('refreshes on 401 and posts the order again with the new token', async () => {
    recoverFleetSession.mockResolvedValue('fresh');
    const fetchMock = stubSequence([
      { ok: false, status: 401, text: async () => 'invalid token' },
      { ok: true, status: 200, json: async () => ({ accepted: true, order_id: 'o-9' }) },
    ]);

    const receipt = await submitOrder({ kind: 'move', destination: 'ZB' }, 'stale');

    expect(receipt.orderId).toBe('o-9');
    expect(recoverFleetSession).toHaveBeenCalledTimes(1);
    const auth = (call: number) =>
      ((fetchMock.mock.calls[call][1] as RequestInit).headers as Record<string, string>)
        .Authorization;
    expect(auth(0)).toBe('Bearer stale');
    expect(auth(1)).toBe('Bearer fresh');
  });

  it('gives up with the server reason when the session cannot be recovered', async () => {
    recoverFleetSession.mockResolvedValue(null);
    const fetchMock = stubSequence([{ ok: false, status: 401, text: async () => 'invalid token' }]);

    await expect(submitOrder({ kind: 'move', destination: 'ZB' }, 'stale')).rejects.toThrow(
      'invalid token',
    );
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });
});
