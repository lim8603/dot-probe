import { vi } from 'vitest';
import { MAX_PAGE_SIZE } from './pages';

/**
 * Stands in for a paged list on the server: `total` rows made by `row`, in pages clamped to
 * `MAX_PAGE_SIZE` as the server clamps them. It is installed as `fetch`; a test undoes it with
 * `vi.unstubAllGlobals()`.
 */
export function stubPagedServer(total: number, row: (n: number) => Record<string, unknown>) {
  const fn = vi.fn(async (input: string | URL | Request) => {
    const url = new URL(String(input), 'http://localhost');
    const page = Number(url.searchParams.get('page') ?? 0);
    const pageSize = Math.min(Number(url.searchParams.get('page_size') ?? 20), MAX_PAGE_SIZE);
    const start = page * pageSize;
    const items = Array.from({ length: Math.max(0, Math.min(pageSize, total - start)) }, (_, i) => row(start + i));
    return new Response(JSON.stringify({ items, page, page_size: pageSize, total }), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    });
  });
  vi.stubGlobal('fetch', fn);
  return fn;
}
