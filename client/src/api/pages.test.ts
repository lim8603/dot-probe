import { afterEach, describe, expect, it, vi } from 'vitest';
import { fetchAllPages } from './pages';
import { stubPagedServer } from './pagedServerStub';

/** Serves `total` rows the way the server does: pages clamped to `MAX_PAGE_SIZE`. */
const stubServer = (total: number) => stubPagedServer(total, (n) => ({ n }));

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('fetchAllPages', () => {
  it('reads past the server page cap until every row is in', async () => {
    const fetchFn = stubServer(250);
    const rows = await fetchAllPages<{ n: number }>('/sw-instances', { sort: 'host_name:asc' });
    expect(rows.map((r) => r.n)).toEqual(Array.from({ length: 250 }, (_, i) => i));
    expect(fetchFn).toHaveBeenCalledTimes(3);
    const second = new URL(String(fetchFn.mock.calls[1][0]), 'http://localhost');
    expect(second.searchParams.get('page')).toBe('1');
    expect(second.searchParams.get('sort')).toBe('host_name:asc');
  });

  it('stops after one request when the first page holds everything', async () => {
    const fetchFn = stubServer(3);
    expect(await fetchAllPages('/equipments')).toHaveLength(3);
    expect(fetchFn).toHaveBeenCalledTimes(1);
  });

  it('does not ask for an empty page when the total is an exact multiple of the cap', async () => {
    const fetchFn = stubServer(200);
    expect(await fetchAllPages('/robot-instances')).toHaveLength(200);
    expect(fetchFn).toHaveBeenCalledTimes(2);
  });

  it('an empty list is one request and no rows', async () => {
    const fetchFn = stubServer(0);
    expect(await fetchAllPages('/robot-instances')).toEqual([]);
    expect(fetchFn).toHaveBeenCalledTimes(1);
  });
});
