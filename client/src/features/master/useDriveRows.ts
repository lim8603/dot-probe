import { useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import type { components } from '../../api/types';

type PayloadTag = components['schemas']['PayloadTag'];
type RobotModel = components['schemas']['RobotModel'];
type Payload = components['schemas']['Payload'];
export type PayloadLimits = components['schemas']['PayloadLimits'];

/**
 * Rows read for `key`, read again whenever `key` or `refresh` changes; `null` until a read for
 * `key` succeeds, so not read yet is not taken for none. Rows read for another key are never shown
 * for this one; a failed read leaves the rows it had.
 */
function useRowsFor<T>(
  key: string | null,
  read: (key: string, signal: AbortSignal) => Promise<T[]>,
  refresh: unknown,
): T[] | null {
  const [held, setHeld] = useState<{ key: string; rows: T[] } | null>(null);
  useEffect(() => {
    if (!key) return;
    const controller = new AbortController();
    void read(key, controller.signal)
      .then((rows) => setHeld({ key, rows }))
      .catch(() => undefined);
    return () => controller.abort();
    // `read` is a module-level function per caller; only the key and the refresh count re-read.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, refresh]);
  return held && held.key === key ? held.rows : null;
}

/** The one empty list for rows not read yet, so it is the same from render to render. */
export const NO_ROWS: never[] = [];

const allRows = <T,>(path: string, signal: AbortSignal) => fetchAllPages<T>(path, { sort: 'name:asc' }, signal);

/** Every payload tag, for a payload's tag chips and the presets they bring. */
export function usePayloadTags(refresh?: unknown): PayloadTag[] {
  return useRowsFor<PayloadTag>('/payload-tags', allRows, refresh) ?? NO_ROWS;
}

/** Every robot model, for picking which model a payload's limits are previewed on. */
export function useRobotModels(refresh?: unknown): RobotModel[] {
  return useRowsFor<RobotModel>('/robot-models', allRows, refresh) ?? NO_ROWS;
}

/** Every payload type, for picking what a robot model's limits are previewed with. */
export function usePayloads(refresh?: unknown): Payload[] {
  return useRowsFor<Payload>('/payloads', allRows, refresh) ?? NO_ROWS;
}

const pairRows = (modelId: string, signal: AbortSignal) =>
  apiClient.get<PayloadLimits[]>(`/robot-models/${modelId}/payload-limits`, { signal });

/**
 * A robot model's overrides by payload; `null` without a model or before they are read. An editor
 * waits for them: a draft begun on none would delete every one on save.
 */
export function usePairLimits(modelId: string | null, refresh?: unknown): PayloadLimits[] | null {
  return useRowsFor<PayloadLimits>(modelId, pairRows, refresh);
}
