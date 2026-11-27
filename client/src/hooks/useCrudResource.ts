import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useTranslation } from 'react-i18next';
import { useAppDispatch } from '../app/hooks';
import { notificationEnqueued } from '../features/ui/uiSlice';
import { apiClient, buildPageQuery } from '../api/client';
import type { CrudResource } from '../api/resources';
import { ApiError, type Paged } from '../api/types';

export interface CrudQuery {
  page: number;
  pageSize: number;
  /** `field:asc` or `field:desc`. */
  sort?: string;
  filters: Record<string, string>;
}

export interface UseCrudResourceResult<T, TUpsert> {
  /** The page, led by rows just written in this view that the page does not hold. */
  items: T[];
  total: number;
  loading: boolean;
  /** List load failure message; showing it is up to the view. */
  listError: string | null;
  query: CrudQuery;
  /**
   * Whether a person narrowed the list with a filter. The default filters set at mount (such as a
   * type id) do not count. Picks the empty-list message.
   */
  narrowed: boolean;
  setPage: (page: number) => void;
  setPageSize: (pageSize: number) => void;
  setSort: (sort: string | undefined) => void;
  /**
   * Accepts a functional update, so a debounced callback's stale closure cannot drop filters.
   * An updater that returns the previous object is a no-op (no reload, no page reset).
   */
  setFilters: (
    filters: Record<string, string> | ((prev: Record<string, string>) => Record<string, string>),
  ) => void;
  /**
   * Merges one filter key: an empty value removes the key, an unchanged value is a no-op. Other
   * filters are kept.
   */
  patchFilter: (key: string, value: string) => void;
  refresh: () => void;
  /** Single fetch for opening an edit; returns the ETag too, for optimistic locking. */
  getForEdit: (id: string) => Promise<{ data: T; etag: string | null }>;
  create: (body: TUpsert) => Promise<T>;
  /** Conditional update with If-Match when `etag` is given; the caller handles 412. */
  update: (id: string, body: TUpsert, etag?: string | null) => Promise<T>;
  /** Conditional delete with If-Match when `etag` is given; the caller handles 412. */
  remove: (id: string, etag?: string | null) => Promise<void>;
  /**
   * Fetches one row and keeps it in `items` as a row just written (see {@link withKeptRows}), for a
   * row made outside `create`, such as by an import wizard, that the view opens next.
   */
  reveal: (id: string) => Promise<void>;
}

/**
 * Rows written in this view, kept for the list query they were written under. A person changing
 * the page, sort or filters moves the list to another query and lets them go.
 */
interface KeptRows<T> {
  query: CrudQuery;
  rows: T[];
}

/**
 * The page as shown: rows just written that the page does not hold go first, so a row created or
 * renamed onto another page stays in view with its detail open instead of seeming to vanish. A
 * kept row the page does hold shows from the page, which is the newer read.
 */
export function withKeptRows<T extends { id: string }>(page: T[], kept: T[]): T[] {
  if (kept.length === 0) return page;
  const onPage = new Set(page.map((row) => row.id));
  const extra = kept.filter((row) => !onPage.has(row.id));
  return extra.length === 0 ? page : [...extra, ...page];
}

/** Puts `row` at the front of the kept rows, replacing an older copy. */
export function keepRow<T extends { id: string }>(kept: T[], row: T): T[] {
  return [row, ...kept.filter((r) => r.id !== row.id)];
}

const NO_ROWS: never[] = [];

const INITIAL_QUERY: CrudQuery = { page: 0, pageSize: 20, filters: {} };

function patchedFilters(
  prev: Record<string, string>,
  key: string,
  value: string,
): Record<string, string> {
  if ((prev[key] ?? '') === value) return prev;
  const next = { ...prev };
  if (value) next[key] = value;
  else delete next[key];
  return next;
}

/**
 * Shared CRUD hook for master data.
 *
 * Combines the server list contract (`?page&page_size&sort&filter[..]` returning `Paged<T>`,
 * `page` 0-based) with optimistic locking (ETag / If-Match). A change in list state (page, sort,
 * filters) reloads the list; a write action shows a success toast and then reloads.
 *
 * - A 412 (edit conflict) is rethrown without a toast; the form dialog shows it as the conflict
 *   banner.
 * - Any other write failure shows an error toast and is rethrown.
 * - A row created or updated here stays in `items` until the list query changes, even when it
 *   sorts onto another page, so the detail a view opens on it does not close by itself.
 */
export function useCrudResource<T extends { id: string }, TUpsert = Partial<T>>(
  /**
   * Resource path segment (`equipments` becomes `/api/v1/equipments`); the union catches typos at
   * compile time.
   */
  resource: CrudResource,
  /** Initial list state override (such as a default filter); read once at mount. */
  initialQuery?: Partial<CrudQuery>,
): UseCrudResourceResult<T, TUpsert> {
  const { t } = useTranslation('common');
  const dispatch = useAppDispatch();
  const [pageItems, setItems] = useState<T[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [listError, setListError] = useState<string | null>(null);
  const [query, setQuery] = useState<CrudQuery>({ ...INITIAL_QUERY, ...initialQuery });
  const [kept, setKept] = useState<KeptRows<T>>(() => ({ query, rows: NO_ROWS }));
  const keptRows = kept.query === query ? kept.rows : NO_ROWS;
  const items = useMemo(() => withKeptRows(pageItems, keptRows), [pageItems, keptRows]);
  const keep = useCallback(
    (row: T) =>
      setKept((prev) => ({ query, rows: keepRow(prev.query === query ? prev.rows : NO_ROWS, row) })),
    [query],
  );
  // The default filters are fixed at mount; anything different means a person narrowed the list.
  const [baseFilters] = useState(() => JSON.stringify(initialQuery?.filters ?? {}));
  const narrowed = JSON.stringify(query.filters) !== baseFilters;
  // Only the latest request updates state, so out-of-order responses are dropped.
  const requestSeq = useRef(0);

  const base = `/${resource}`;

  const load = useCallback(async () => {
    const seq = ++requestSeq.current;
    setLoading(true);
    try {
      const qs = buildPageQuery({
        page: query.page,
        pageSize: query.pageSize,
        sort: query.sort,
        filters: query.filters,
      });
      const paged = await apiClient.get<Paged<T>>(`${base}${qs}`);
      if (seq !== requestSeq.current) return;
      // A page past the end (for example after deleting the last row of the last page) falls back to
      // the last valid page; setQuery triggers the reload.
      const lastPage = Math.max(0, Math.ceil(paged.total / query.pageSize) - 1);
      if (query.page > lastPage) {
        setQuery((q) => ({ ...q, page: lastPage }));
        return;
      }
      setItems(paged.items);
      setTotal(paged.total);
      setListError(null);
    } catch (error) {
      if (seq !== requestSeq.current) return;
      setListError(error instanceof Error ? error.message : String(error));
    } finally {
      if (seq === requestSeq.current) setLoading(false);
    }
  }, [base, query]);

  useEffect(() => {
    void load();
  }, [load]);

  const toast = useCallback(
    (message: string, severity: 'success' | 'error') => {
      dispatch(notificationEnqueued(message, severity));
    },
    [dispatch],
  );

  /** Shared write wrapper: success toast and list reload; failures other than 412 get an error toast. */
  const write = useCallback(
    async <R,>(action: () => Promise<R>, successMessage: string): Promise<R> => {
      try {
        const result = await action();
        toast(successMessage, 'success');
        void load();
        return result;
      } catch (error) {
        const conflict = error instanceof ApiError && error.status === 412;
        if (!conflict) {
          const detail = error instanceof Error ? error.message : String(error);
          toast(t('crud.failed', { detail }), 'error');
        }
        throw error;
      }
    },
    [load, t, toast],
  );

  return {
    items,
    total,
    loading,
    listError,
    query,
    narrowed,
    setPage: useCallback((page: number) => setQuery((q) => ({ ...q, page })), []),
    setPageSize: useCallback(
      (pageSize: number) => setQuery((q) => ({ ...q, pageSize, page: 0 })),
      [],
    ),
    setSort: useCallback(
      (sort: string | undefined) => setQuery((q) => ({ ...q, sort, page: 0 })),
      [],
    ),
    setFilters: useCallback(
      (
        filters:
          | Record<string, string>
          | ((prev: Record<string, string>) => Record<string, string>),
      ) =>
        setQuery((q) => {
          const next = typeof filters === 'function' ? filters(q.filters) : filters;
          // Unchanged (same reference): no reload, no page reset.
          if (next === q.filters) return q;
          return { ...q, filters: next, page: 0 };
        }),
      [],
    ),
    patchFilter: useCallback(
      (key: string, value: string) =>
        setQuery((q) => {
          const next = patchedFilters(q.filters, key, value);
          if (next === q.filters) return q;
          return { ...q, filters: next, page: 0 };
        }),
      [],
    ),
    refresh: useCallback(() => void load(), [load]),
    getForEdit: useCallback(
      (id: string) => apiClient.getWithMeta<T>(`${base}/${id}`),
      [base],
    ),
    create: useCallback(
      async (body: TUpsert) => {
        const row = await write(() => apiClient.post<T>(base, body), t('crud.created'));
        keep(row);
        return row;
      },
      [base, keep, t, write],
    ),
    update: useCallback(
      async (id: string, body: TUpsert, etag?: string | null) => {
        const row = await write(
          () => apiClient.put<T>(`${base}/${id}`, body, etag ? { ifMatch: etag } : undefined),
          t('crud.updated'),
        );
        keep(row);
        return row;
      },
      [base, keep, t, write],
    ),
    remove: useCallback(
      async (id: string, etag?: string | null) => {
        await write(
          () => apiClient.del<void>(`${base}/${id}`, etag ? { ifMatch: etag } : undefined),
          t('crud.deleted'),
        );
        setKept((prev) => ({ ...prev, rows: prev.rows.filter((row) => row.id !== id) }));
      },
      [base, t, write],
    ),
    reveal: useCallback(
      async (id: string) => {
        // A failed read leaves the list as it is; the row still shows on its own page.
        const row = await apiClient.get<T>(`${base}/${id}`).catch(() => null);
        if (row) keep(row);
      },
      [base, keep],
    ),
  };
}
