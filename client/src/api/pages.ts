import { apiClient, buildPageQuery } from './client';
import type { PageQuery, Paged } from './types';

/**
 * The largest page the server returns. A bigger `page_size` is clamped to this, not rejected, so
 * asking for more silently yields a partial list.
 */
export const MAX_PAGE_SIZE = 100;

/**
 * Reads every page of a list endpoint and returns the rows in server order.
 *
 * For choice lists that must be complete (a missing row is an option the user never sees).
 * Stops at `total`, or at a short page if the list shrinks while it is being read.
 */
export async function fetchAllPages<T>(
  path: string,
  query: Omit<PageQuery, 'page' | 'pageSize'> = {},
  signal?: AbortSignal,
): Promise<T[]> {
  const rows: T[] = [];
  for (let page = 0; ; page += 1) {
    const paged = await apiClient.get<Paged<T>>(
      `${path}${buildPageQuery({ ...query, page, pageSize: MAX_PAGE_SIZE })}`,
      { signal },
    );
    rows.push(...paged.items);
    if (paged.items.length < MAX_PAGE_SIZE || rows.length >= paged.total) return rows;
  }
}
