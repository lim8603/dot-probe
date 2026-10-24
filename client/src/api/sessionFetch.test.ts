import { afterEach, describe, expect, it, vi } from 'vitest';

import { fetchWithSession } from './sessionFetch';

const recoverSession = vi.hoisted(() => vi.fn<() => Promise<string | null>>());
vi.mock('./client', () => ({ recoverSession }));

const answer = (status: number) => ({ ok: status < 300, status }) as Response;

describe('fetchWithSession', () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    recoverSession.mockReset();
  });

  it('sends the bearer beside the caller headers and asks for no refresh on a 2xx', async () => {
    const fetchMock = vi.fn().mockResolvedValue(answer(200));
    vi.stubGlobal('fetch', fetchMock);

    const response = await fetchWithSession('http://fleet/config/comms', 'tok', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
    });

    expect(response.status).toBe(200);
    expect(fetchMock).toHaveBeenCalledWith('http://fleet/config/comms', {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json', Authorization: 'Bearer tok' },
    });
    expect(recoverSession).not.toHaveBeenCalled();
  });

  it('retries a 401 once with the refreshed token', async () => {
    const fetchMock = vi.fn().mockResolvedValueOnce(answer(401)).mockResolvedValueOnce(answer(200));
    vi.stubGlobal('fetch', fetchMock);
    recoverSession.mockResolvedValue('fresh');

    const response = await fetchWithSession('http://sim/state', 'old');

    expect(response.status).toBe(200);
    expect(fetchMock).toHaveBeenLastCalledWith('http://sim/state', {
      headers: { Authorization: 'Bearer fresh' },
    });
  });

  // recoverSession has already closed the session; the caller still sees the 401 as its error.
  it('returns the 401 when the session cannot be recovered', async () => {
    const fetchMock = vi.fn().mockResolvedValue(answer(401));
    vi.stubGlobal('fetch', fetchMock);
    recoverSession.mockResolvedValue(null);

    const response = await fetchWithSession('http://fleet/rewind/manifest', 'old');

    expect(response.status).toBe(401);
    expect(fetchMock).toHaveBeenCalledTimes(1);
  });
});
