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
import type { TFunction } from 'i18next';

import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';
import { pollEvery, timedOut } from '../../api/pollSignal';
import { ApiError } from '../../api/types';

export type SolutionOverride = components['schemas']['SolutionOverride'];
/** Whether the running Fleet acts on the saved overrides yet. */
export type OverrideDelivery = components['schemas']['OverrideDelivery'];

/**
 * How often the delivery state is re-read while Fleet is behind or the state is unknown; the
 * server retries as often.
 */
const DELIVERY_POLL_MS = 5000;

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

/** Reasons the server gives for a send that did not reach Fleet; anything else reads as "sending". */
const DELIVERY_FAILURES = ['unreachable', 'refused', 'no_fleet'] as const;
type DeliveryFailure = (typeof DELIVERY_FAILURES)[number];

/**
 * The `fleet` locale key that says why Fleet is behind, or `null` when it has the saved overrides.
 * Pending with no failure yet is a send in flight. `unknown` (the latest read failed) outranks the
 * last answer: a read that did not come back confirms nothing.
 */
export function deliveryReasonKey(
  delivery: OverrideDelivery | null,
  unknown = false,
): `override.delivery.${DeliveryFailure | 'sending' | 'unknown'}` | null {
  if (unknown) return 'override.delivery.unknown';
  if (!delivery?.pending) return null;
  const failure = DELIVERY_FAILURES.find((f) => f === delivery.failure);
  return failure ? `override.delivery.${failure}` : 'override.delivery.sending';
}

/** What the screen knows about delivery. */
export interface DeliveryRead {
  /** The last answer the server gave. */
  delivery: OverrideDelivery | null;
  /** The latest read failed, so whether Fleet has the saved overrides is not known. */
  unknown: boolean;
}

export const NO_DELIVERY_READ: DeliveryRead = { delivery: null, unknown: false };

/**
 * Folds one delivery read into the state; `undefined` means the read failed.
 *
 * A failed read becomes `unknown` rather than clearing the state: clearing would read as
 * "applied" and stop the re-reads, so a server that recovers would never be asked again while
 * robots may still run on the previous layer. Only an answer leaves `unknown`.
 */
export function nextDeliveryRead(
  prev: DeliveryRead,
  answer: OverrideDelivery | undefined,
): DeliveryRead {
  return answer ? { delivery: answer, unknown: false } : { delivery: prev.delivery, unknown: true };
}

/**
 * Whether the delivery state has to be re-read on a timer: while Fleet is behind, while the state
 * is unknown, and while a running solution's start has not finished, so the switch comes back once
 * Fleet has taken it. A stopped solution has no start to wait for. A layer Fleet already has
 * changes only through a write, which re-reads on its own.
 */
export function pollsDelivery(read: DeliveryRead): boolean {
  const starting = read.delivery?.running === true && read.delivery.fleet_ready === false;
  return read.unknown || read.delivery?.pending === true || starting;
}

/**
 * Whether Fleet takes overrides now: the solution runs and its start has finished (ADR-084). Only
 * an answer saying otherwise blocks; before the first answer the server is the guard.
 */
export function fleetReady(read: DeliveryRead): boolean {
  return read.delivery?.fleet_ready !== false;
}

/** The server refused a write because Fleet has not taken the solution's start (ADR-084). */
export function isFleetNotReady(error: unknown): boolean {
  return (
    error instanceof ApiError &&
    error.status === 409 &&
    error.problem?.reason_code === 'fleet_not_ready'
  );
}

/**
 * What to tell the user when an override write fails.
 *
 * The server takes a robot override only for a robot instance and answers 422 otherwise, which is
 * how a robot connected for development, unknown to master data, is refused.
 */
export function overrideErrorText(t: TFunction<'fleet'>, kind: OverrideKind, error: unknown): string {
  if (isFleetNotReady(error)) return t('override.waitingForFleet');
  if (kind === 'robot' && error instanceof ApiError && error.status === 422) {
    return t('override.robotNotRegistered');
  }
  return t('override.writeFailed', {
    detail: error instanceof Error ? error.message : String(error),
  });
}

/** Folds a `fleet_not_ready` refusal in: the switch waits until a read says Fleet is ready. */
export function withFleetNotReady(read: DeliveryRead): DeliveryRead {
  return {
    ...read,
    delivery: { ...(read.delivery ?? { pending: false, running: true }), fleet_ready: false },
  };
}

/**
 * The `fleet` locale key saying why the override switch cannot be used, or `null`.
 *
 * Permission comes first: a seat that may never toggle is told so, not that Fleet is starting.
 * Waiting for Fleet is a state, not a permission, so the switch stays visible and disabled.
 */
export function overrideBlockKey(
  canOverride: boolean,
  ready: boolean,
): 'override.needManager' | 'override.waitingForFleet' | null {
  if (!canOverride) return 'override.needManager';
  if (!ready) return 'override.waitingForFleet';
  return null;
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
  /**
   * Whether Fleet has the saved overrides. While `pending`, the map draws what was saved but robots
   * still run on the previous layer, so the screen has to say so.
   */
  delivery: OverrideDelivery | null;
  /** The latest delivery read failed; the screen must not read `delivery` as current. */
  deliveryUnknown: boolean;
  /** Why the latest delivery read failed; null when it answered. */
  deliveryError: string | null;
  /**
   * Fleet takes overrides now (ADR-084). Until then the switch is disabled, saying it waits for
   * Fleet, and a write the server refuses for it turns this off.
   */
  fleetReady: boolean;
  /** Creates or updates an override. */
  set: (kind: OverrideKind, objectId: string, enabled: boolean, reason?: string) => Promise<boolean>;
  /** Deletes the override, which is how the design value returns (there is no separate verb). */
  clear: (kind: OverrideKind, objectId: string) => Promise<boolean>;
  reload: () => Promise<void>;
}

/**
 * Loads a solution's runtime overrides and exposes set / clear; `undefined` yields no rows.
 *
 * A caller that writes must pass `onWriteFailed` and tell the user: a refused write changes nothing
 * on screen, so the switch would only fall back. Keep it stable between renders.
 */
export function useSolutionOverrides(
  solutionId: string | undefined,
  onWriteFailed?: (kind: OverrideKind, error: unknown) => void,
): SolutionOverridesState {
  const [rows, setRows] = useState<readonly SolutionOverride[]>([]);
  const [loading, setLoading] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());
  const [deliveryRead, setDeliveryRead] = useState<DeliveryRead>(NO_DELIVERY_READ);
  const [deliveryError, setDeliveryError] = useState<string | null>(null);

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

  const fetchDelivery = useCallback(
    async (signal?: AbortSignal) => {
      if (!solutionId) {
        setDeliveryRead(NO_DELIVERY_READ);
        setDeliveryError(null);
        return;
      }
      let answer: OverrideDelivery | undefined;
      let failure: string | null = null;
      try {
        answer = await apiClient.get<OverrideDelivery>(
          `/solutions/${solutionId}/overrides/delivery`,
          { signal },
        );
      } catch (err) {
        if (signal?.aborted && !timedOut(signal)) return;
        failure = err instanceof Error ? err.message : String(err);
      }
      setDeliveryError(failure);
      setDeliveryRead((prev) => nextDeliveryRead(prev, answer));
    },
    [solutionId],
  );

  useEffect(() => {
    const controller = new AbortController();
    void fetchDelivery(controller.signal);
    return () => controller.abort();
  }, [fetchDelivery]);

  const polls = pollsDelivery(deliveryRead);
  useEffect(() => {
    if (!polls) return;
    const left = new AbortController();
    pollEvery(DELIVERY_POLL_MS, left.signal, fetchDelivery, { now: false });
    return () => left.abort();
  }, [polls, fetchDelivery]);

  /** Wraps one write: locks only that object, then switches to the server's rows. */
  const write = useCallback(
    async (kind: OverrideKind, objectId: string, run: () => Promise<void>): Promise<boolean> => {
      if (!solutionId) return false;
      const key = keyOf(kind, objectId);
      setPending((current) => new Set(current).add(key));
      try {
        await run();
        // Reload everything; splicing one row in would mean imitating the server's who / when and
        // its ordering here.
        await Promise.all([fetchRows(), fetchDelivery()]);
        return true;
      } catch (e) {
        onWriteFailed?.(kind, e);
        if (isFleetNotReady(e)) {
          setDeliveryRead(withFleetNotReady);
          void fetchDelivery();
        }
        return false;
      } finally {
        setPending((current) => {
          const next = new Set(current);
          next.delete(key);
          return next;
        });
      }
    },
    [solutionId, fetchRows, fetchDelivery, onWriteFailed],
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
    delivery: deliveryRead.delivery,
    deliveryUnknown: deliveryRead.unknown,
    deliveryError,
    fleetReady: fleetReady(deliveryRead),
    set,
    clear,
    reload: useCallback(() => fetchRows(), [fetchRows]),
  };
}
