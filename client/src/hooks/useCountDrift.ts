import { useEffect, useRef } from 'react';

/** What a sub-list knows about its own count at one render. */
export interface CountDriftState {
  /** Rows the sub-list's own query returned. */
  total: number;
  loading: boolean;
  /** A person narrowed the sub-list with a filter, so `total` is no longer the whole set. */
  narrowed: boolean;
  /** The last read failed; `total` is stale. */
  failed: boolean;
  /** The count the parent shows for the same set (tab badge, list column). */
  known: number | undefined;
}

/**
 * Whether the parent should re-read its list: the sub-list's whole-set count differs from the count
 * the parent shows, and this value has not been reported yet (one re-read per new count, so a parent
 * that counts differently cannot loop).
 */
export function shouldReportDrift(state: CountDriftState, lastReported: number | null): boolean {
  if (state.loading || state.narrowed || state.failed || state.known === undefined) return false;
  return state.total !== state.known && state.total !== lastReported;
}

/**
 * Keeps a parent's count in step with a sub-list whose count it alone shows. A detail card names a
 * sub-list in its tab with a count from the parent's list; after the sub-list adds, deletes or moves
 * rows, this asks the parent to re-read so the tab and the list column show the new count.
 */
export function useCountDrift(state: CountDriftState, onDrift: (() => void) | undefined): void {
  const lastReported = useRef<number | null>(null);
  const { total, loading, narrowed, failed, known } = state;
  useEffect(() => {
    if (!onDrift) return;
    if (!shouldReportDrift({ total, loading, narrowed, failed, known }, lastReported.current)) return;
    lastReported.current = total;
    onDrift();
  }, [total, loading, narrowed, failed, known, onDrift]);
}
