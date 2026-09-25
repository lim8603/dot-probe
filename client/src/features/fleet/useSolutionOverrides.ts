/**
 * Runtime overrides of a live solution: what is disabled right now. See ADR-068.
 *
 * `enabled` lives in two layers. The **design value** travels in the overlay and changes only on
 * promotion; the **runtime override** is set from the monitoring map and takes effect immediately.
 * {@link effectiveEnabled} alone decides the effective value.
 *
 * This is state, not a paged list, so it does not fit `useCrudResource` (which assumes paging and
 * filters) and calls `apiClient` directly.
 *
 * Writes are not optimistic. The rows come back from the server because they carry **who and
 * when**, and the server notifies monitoring only after the write commits.
 */
import { useCallback, useEffect, useMemo, useState } from 'react';

import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';

export type SolutionOverride = components['schemas']['SolutionOverride'];

/**
 * The six object kinds an override can target. The server's CHECK constraint, the REST paths and
 * Fleet use the same six strings.
 */
export const OVERRIDE_KINDS = ['zone', 'node', 'link', 'port', 'equipment', 'robot'] as const;
export type OverrideKind = (typeof OVERRIDE_KINDS)[number];

/**
 * Joins kind and id into one key, so a zone and a node sharing an id stay apart.
 *
 * The colon is safe because the kind is one of six fixed words: the **first colon is always the
 * separator**, and a colon inside the id cannot produce another (kind, id) pair's key.
 */
const keyOf = (kind: OverrideKind, objectId: string): string => `${kind}:${objectId}`;

/** Overrides keyed for lookup; the row list keeps the order, this map answers queries. */
export type OverrideMap = ReadonlyMap<string, SolutionOverride>;

/** Builds the lookup map from override rows. */
export function toOverrideMap(rows: readonly SolutionOverride[]): OverrideMap {
  const map = new Map<string, SolutionOverride>();
  for (const row of rows) {
    // An unknown kind drops only that row; failing the whole list on one row would turn a
    // forward-compatible server extension into an outage.
    if ((OVERRIDE_KINDS as readonly string[]).includes(row.kind)) {
      map.set(keyOf(row.kind as OverrideKind, row.object_id), row);
    }
  }
  return map;
}

/**
 * Effective enabled state: **the override if present, otherwise the design value**.
 *
 * Must match `Overrides::effective` in `servers/fleet/src/overrides.rs`. Robots have no design
 * layer, so pass `true` as `design` for them.
 */
export function effectiveEnabled(
  overrides: OverrideMap,
  kind: OverrideKind,
  objectId: string,
  design: boolean,
): boolean {
  return overrides.get(keyOf(kind, objectId))?.enabled ?? design;
}

/** Whether a write for this object is in flight, so only its toggle is locked. */
export function isOverridePending(
  pending: ReadonlySet<string>,
  kind: OverrideKind,
  objectId: string,
): boolean {
  return pending.has(keyOf(kind, objectId));
}

/** The object's override row, carrying reason, author and time. */
export function overrideOf(
  overrides: OverrideMap,
  kind: OverrideKind,
  objectId: string,
): SolutionOverride | undefined {
  return overrides.get(keyOf(kind, objectId));
}

/** Overrides of one solution plus their write operations. */
export interface SolutionOverridesState {
  /** Rows in server order (most recently changed first). */
  rows: readonly SolutionOverride[];
  /** Lookup map for queries. */
  map: OverrideMap;
  /** Objects disabled right now; re-enabling overrides are not counted. */
  offCount: number;
  loading: boolean;
  loadError: string | null;
  /** Keys of objects with a write in flight; only their toggles are disabled. */
  pending: ReadonlySet<string>;
  /** Last write failure; cleared by the next write attempt. */
  writeError: string | null;
  /** Creates or updates an override. */
  set: (kind: OverrideKind, objectId: string, enabled: boolean, reason?: string) => Promise<boolean>;
  /** Deletes the override, which is how the design value returns (there is no separate verb). */
  clear: (kind: OverrideKind, objectId: string) => Promise<boolean>;
  reload: () => Promise<void>;
}

/** Loads a solution's runtime overrides and exposes set / clear; `undefined` yields no rows. */
export function useSolutionOverrides(solutionId: string | undefined): SolutionOverridesState {
  const [rows, setRows] = useState<readonly SolutionOverride[]>([]);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());
  const [writeError, setWriteError] = useState<string | null>(null);

  const fetchRows = useCallback(
    async (signal?: AbortSignal) => {
      if (!solutionId) {
        setRows([]);
        return;
      }
      setLoading(true);
      setLoadError(null);
      try {
        const data = await apiClient.get<SolutionOverride[]>(
          `/solutions/${solutionId}/overrides`,
          { signal },
        );
        setRows(Array.isArray(data) ? data : []);
      } catch (e) {
        if (signal?.aborted) return;
        setLoadError(e instanceof Error ? e.message : String(e));
      } finally {
        if (!signal?.aborted) setLoading(false);
      }
    },
    [solutionId],
  );

  useEffect(() => {
    const controller = new AbortController();
    void fetchRows(controller.signal);
    return () => controller.abort();
  }, [fetchRows]);

  /** Wraps one write: locks only that object, then switches to the server's rows. */
  const write = useCallback(
    async (kind: OverrideKind, objectId: string, run: () => Promise<void>): Promise<boolean> => {
      if (!solutionId) return false;
      const key = keyOf(kind, objectId);
      setWriteError(null);
      setPending((current) => new Set(current).add(key));
      try {
        await run();
        // Reload everything; splicing one row in would mean imitating the server's who / when and
        // its ordering here.
        await fetchRows();
        return true;
      } catch (e) {
        setWriteError(e instanceof Error ? e.message : String(e));
        return false;
      } finally {
        setPending((current) => {
          const next = new Set(current);
          next.delete(key);
          return next;
        });
      }
    },
    [solutionId, fetchRows],
  );

  const set = useCallback(
    (kind: OverrideKind, objectId: string, enabled: boolean, reason?: string) =>
      write(kind, objectId, async () => {
        const trimmed = reason?.trim();
        await apiClient.put(
          `/solutions/${solutionId}/overrides/${kind}/${encodeURIComponent(objectId)}`,
          { enabled, reason: trimmed ? trimmed : null },
        );
      }),
    [solutionId, write],
  );

  const clear = useCallback(
    (kind: OverrideKind, objectId: string) =>
      write(kind, objectId, async () => {
        await apiClient.del(
          `/solutions/${solutionId}/overrides/${kind}/${encodeURIComponent(objectId)}`,
        );
      }),
    [solutionId, write],
  );

  const map = useMemo(() => toOverrideMap(rows), [rows]);
  // Count only disabled objects: overrides also re-enable objects disabled in the design, and
  // counting those would make "1 disabled" point at something that is on.
  const offCount = useMemo(() => rows.filter((r) => !r.enabled).length, [rows]);

  return {
    rows,
    map,
    offCount,
    loading,
    loadError,
    pending,
    writeError,
    set,
    clear,
    reload: useCallback(() => fetchRows(), [fetchRows]),
  };
}
