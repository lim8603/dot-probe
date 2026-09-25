import { afterEach, describe, expect, it, vi } from 'vitest';

import { MAX_PAGE_SIZE } from '../../api/pages';
import { fetchProtocols } from './useProtocols';

/** Serves `total` protocol rows with pages clamped to the server cap. */
function stubServer(total: number) {
  const fn = vi.fn(async (input: string | URL | Request) => {
    const url = new URL(String(input), 'http://localhost');
    const page = Number(url.searchParams.get('page') ?? 0);
    const pageSize = Math.min(Number(url.searchParams.get('page_size') ?? 20), MAX_PAGE_SIZE);
    const start = page * pageSize;
    const items = Array.from({ length: Math.max(0, Math.min(pageSize, total - start)) }, (_, i) => ({
      id: `p${start + i}`,
    }));
    return new Response(JSON.stringify({ items, page, page_size: pageSize, total }), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    });
  });
  vi.stubGlobal('fetch', fn);
  return fn;
}

afterEach(() => {
  vi.unstubAllGlobals();
});

describe('fetchProtocols', () => {
  it('offers every protocol of an organization, not just the first server page', async () => {
    const fetchFn = stubServer(130);
    const rows = await fetchProtocols({ organization_id: 'org-1' });
    expect(rows).toHaveLength(130);
    const second = new URL(String(fetchFn.mock.calls[1][0]), 'http://localhost');
    expect(second.searchParams.get('page')).toBe('1');
    expect(second.searchParams.get('filter[organization_id]')).toBe('org-1');
  });
});
