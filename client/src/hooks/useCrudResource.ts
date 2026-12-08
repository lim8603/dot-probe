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
  /** Why the last list load failed, or `null`; the next load that succeeds clears it. */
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
 * Rows created in this view, kept for the list query they were created under. A person changing
 * the page, sort or filters moves the list to another query and lets them go.
 */
interface KeptRows<T> {
  query: CrudQuery;
  rows: T[];
}

/**
 * Whether a row still belongs to the list's scope: the filters a view sets at mount, which name a
 * parent or a state by its exact value (`type_id`, `payload_id`, `state`). A filter on a field the
 * row does not carry is not judged here.
 */
export function inScope(row: object, scope: Record<string, string>): boolean {
  return Object.entries(scope).every(([key, value]) => {
    const field = (row as Record<string, unknown>)[key];
    return field === undefined || field === null || String(field) === value;
  });
}

/**
 * The mount filters still in force: a mount filter a person changed or cleared (the user list's
 * state filter) no longer bounds the list, so it stops judging the kept rows too.
 */
export function scopeInEffect(scope: Record<string, string>, filters: Record<string, string>): Record<string, string> {
  return Object.fromEntries(Object.entries(scope).filter(([key, value]) => filters[key] === value));
}

/**
 * The page as shown: rows just created that the page does not hold go first, so a row created onto
 * another page stays in view with its detail open instead of seeming to vanish. A kept row the page
 * does hold shows from the page, which is the newer read, and one that left the scope (an instance
 * moved to another type) shows nowhere.
 */
export function withKeptRows<T extends { id: string }>(page: T[], kept: T[], scope: Record<string, string>): T[] {
  if (kept.length === 0) return page;
  const onPage = new Set(page.map((row) => row.id));
  const extra = kept.filter((row) => !onPage.has(row.id) && inScope(row, scope));
  return extra.length === 0 ? page : [...extra, ...page];
}

/** Puts `row` at the front of the kept rows, replacing an older copy. */
export function keepRow<T extends { id: string }>(kept: T[], row: T): T[] {
  return [row, ...kept.filter((r) => r.id !== row.id)];
}

/**
 * Swaps in the newer copy of a kept row and leaves any other row out. An edit does not start
 * keeping a row: a row on the page that an edit sorts onto another page leaves with it, as the
 * list is the server's.
 */
export function refreshKeptRow<T extends { id: string }>(kept: T[], row: T): T[] {
  return kept.some((r) => r.id === row.id) ? kept.map((r) => (r.id === row.id ? row : r)) : kept;
}

/**
 * Lays a reread of the kept rows over the kept rows as they are now.
 *
 * Every copy of a kept row carries the moment it was written (`writtenAt`): a keep or an edit in
 * this view, or the reread that brought it. The reread answers late, so it replaces only a copy
 * written before it began, or drops it when the server no longer has the row (`null`). A copy kept
 * or edited after it began is newer and stays, and a row removed meanwhile is not in `current` to
 * come back. Two rereads out at once settle on the one that began later, whichever answers first:
 * the earlier one's copies were written before the later one began.
 *
 * @param reread - The reread copy of each row it asked for, `null` for a row the server no longer has.
 * @param startedAt - The moment the reread began, on the same clock as `writtenAt`.
 * @param writtenAt - The moment a copy now kept was written.
 */
export function rereadKeptRows<T extends { id: string }>(
  current: T[],
  reread: ReadonlyMap<string, T | null>,
  startedAt: number,
  writtenAt: (row: T) => number,
): T[] {
  return current.flatMap((row) => {
    if (!reread.has(row.id) || writtenAt(row) > startedAt) return [row];
    const fresh = reread.get(row.id);
    return fresh ? [fresh] : [];
  });
}

/**
 * What a reread of each kept row answered, for {@link rereadKeptRows}: the fresh copy, or `null`
 * only when the server says the row is gone (404). A read that failed otherwise (the server down
 * for a moment, a timeout) says nothing of the row, so it has no entry and the row stays as it is
 * for a later reread to bring.
 */
export async function rereadAnswers<T>(
  reads: ReadonlyArray<readonly [string, Promise<T>]>,
): Promise<Map<string, T | null>> {
  const entries = await Promise.all(
    reads.map(([id, read]) =>
      read.then(
        (fresh): [string, T | null] | null => [id, fresh],
        (error: unknown): [string, T | null] | null =>
          error instanceof ApiError && error.status === 404 ? [id, null] : null,
      ),
    ),
  );
  return new Map(entries.filter((entry) => entry !== null));
}

const NO_ROWS: never[] = [];

const INITIAL_QUERY: CrudQuery = { page: 0, pageSize: 20, filters: {} };

/**
 * Initial list state at mount. `filters` are the list's default filters and its scope (a parent or
 * a state by exact value). `search` holds filters a person had set, restored at mount (a name search
 * kept across a trip to an editor): they narrow the list as the search box does, so they count as
 * narrowed and never judge the kept rows, as the server matches a name by part, not by its exact
 * value.
 */
export type InitialListQuery = Partial<CrudQuery> & { search?: Record<string, string> };

/**
 * Splits the mount state into the first query, the scope and the default filters that do not count
 * as narrowing (kept as JSON to compare against the query's filters).
 */
export function initialListState(initial: InitialListQuery = {}): {
  query: CrudQuery;
  scope: Record<string, string>;
  baseFilters: string;
} {
  const { search, ...rest } = initial;
  const scope = rest.filters ?? {};
  return {
    query: { ...INITIAL_QUERY, ...rest, filters: { ...scope, ...search } },
    scope,
    baseFilters: JSON.stringify(scope),
  };
}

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
 * - A row created here (or shown through `reveal`) stays in `items` until the list query changes,
 *   even when it sorts onto another page, so the detail a view opens on it does not close by
 *   itself. `refresh` reads the kept rows again with the page.
 */
export function useCrudResource<T extends { id: string }, TUpsert = Partial<T>>(
  /**
   * Resource path segment (`equipments` becomes `/api/v1/equipments`); the union catches typos at
   * compile time.
   */
  resource: CrudResource,
  /** Initial list state (see {@link InitialListQuery}); read once at mount. */
  initialQuery?: InitialListQuery,
): UseCrudResourceResult<T, TUpsert> {
  const { t } = useTranslation('common');
  const dispatch = useAppDispatch();
  const [pageItems, setItems] = useState<T[]>([]);
  const [total, setTotal] = useState(0);
  const [loading, setLoading] = useState(true);
  const [listError, setListError] = useState<string | null>(null);
  const [initial] = useState(() => initialListState(initialQuery));
  const { scope, baseFilters } = initial;
  const [query, setQuery] = useState<CrudQuery>(initial.query);
  const [kept, setKept] = useState<KeptRows<T>>(() => ({ query, rows: NO_ROWS }));
  const keptRows = kept.query === query ? kept.rows : NO_ROWS;
  const effectiveScope = useMemo(() => scopeInEffect(scope, query.filters), [scope, query.filters]);
  const items = useMemo(
    () => withKeptRows(pageItems, keptRows, effectiveScope),
    [pageItems, keptRows, effectiveScope],
  );
  // When each kept copy was written, on a clock that only counts up (see `rereadKeptRows`). A copy is
  // stamped once, as it is made, so an updater React runs twice stamps nothing.
  const writeClock = useRef(0);
  const writtenAt = useRef(new WeakMap<T, number>());
  const stamp = useCallback((row: T, at = ++writeClock.current) => {
    writtenAt.current.set(row, at);
  }, []);
  const keep = useCallback(
    (row: T) => {
      stamp(row);
      setKept((prev) => ({ query, rows: keepRow(prev.query === query ? prev.rows : NO_ROWS, row) }));
    },
    [query, stamp],
  );
  // The default filters are fixed at mount; anything different means a person narrowed the list.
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

  // A reload after a write or a `refresh` reads the list under the query as it is when it runs. A
  // `load` called from a write that began a render earlier would fetch the query of that render and,
  // being the latest request, drop the answer to a filter set while the write was out: the search box
  // would read a name while the list showed every row.
  const [reloads, setReloads] = useState(0);
  const reload = useCallback(() => setReloads((n) => n + 1), []);
  useEffect(() => {
    void load();
  }, [load, reloads]);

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
        reload();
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
    [reload, t, toast],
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
    // A view refreshes after a change made outside this hook (a type swap, a version restore), so the
    // kept rows are read again too: a deleted one goes, and one moved out of scope stops showing.
    refresh: useCallback(() => {
      reload();
      const readFrom = keptRows;
      if (readFrom.length === 0) return;
      const startedAt = ++writeClock.current;
      void rereadAnswers(readFrom.map((row) => [row.id, apiClient.get<T>(`${base}/${row.id}`)] as const)).then((reread) => {
        for (const fresh of reread.values()) if (fresh) stamp(fresh, startedAt);
        const at = (row: T) => writtenAt.current.get(row) ?? 0;
        setKept((prev) => (prev.query === query ? { query, rows: rereadKeptRows(prev.rows, reread, startedAt, at) } : prev));
      });
    }, [base, keptRows, query, reload, stamp]),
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
        stamp(row);
        setKept((prev) => {
          const rows = refreshKeptRow(prev.rows, row);
          return rows === prev.rows ? prev : { ...prev, rows };
        });
        return row;
      },
      [base, stamp, t, write],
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
