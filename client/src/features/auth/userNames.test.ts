import { afterEach, describe, expect, it, vi } from 'vitest';

import { fetchUserName, forgetUserNames } from './userNames';

function json(status: number, body: unknown) {
  return new Response(JSON.stringify(body), { status, headers: { 'Content-Type': 'application/json' } });
}

const USER = { id: 'u-1', username: 'kim', state: 'Active' };

afterEach(() => {
  vi.unstubAllGlobals();
  forgetUserNames();
});

describe('fetchUserName', () => {
  it('reads the username once and answers later asks from what it read', async () => {
    const fetchFn = vi.fn().mockResolvedValue(json(200, USER));
    vi.stubGlobal('fetch', fetchFn);
    expect(await fetchUserName('u-1')).toBe('kim');
    expect(await fetchUserName('u-1')).toBe('kim');
    expect(fetchFn).toHaveBeenCalledTimes(1);
    expect(String(fetchFn.mock.calls[0][0])).toContain('/users/u-1');
  });

  it('reads a missing, malformed or deleted account as an unknown user', async () => {
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(json(404, { error: 'not_found', message: 'none' })));
    expect(await fetchUserName('gone')).toBeNull();
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(json(400, { error: 'bad_request', message: 'id' })));
    expect(await fetchUserName('not-a-uuid')).toBeNull();
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(json(200, { ...USER, id: 'u-2', state: 'Deleted' })));
    expect(await fetchUserName('u-2')).toBeNull();
  });

  it('does not keep a read the server could not answer, so the next ask tries again', async () => {
    vi.stubGlobal('fetch', vi.fn().mockRejectedValue(new TypeError('network')));
    await expect(fetchUserName('u-1')).rejects.toThrow();
    vi.stubGlobal('fetch', vi.fn().mockResolvedValue(json(200, USER)));
    expect(await fetchUserName('u-1')).toBe('kim');
  });
});
