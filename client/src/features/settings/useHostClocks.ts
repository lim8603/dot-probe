import { useCallback, useEffect, useMemo, useState } from 'react';
import { apiClient } from '../../api/client';
import { pollEvery } from '../../api/pollSignal';
import type { components } from '../../api/types';

export type HostClocks = components['schemas']['HostClocks'];

/** How often the screen reads the clocks again; the server measures every minute. */
const HOST_CLOCKS_POLL_MS = 30_000;

export interface HostClocksLookup {
  /** The last answer; kept when a later read fails, so a lost read does not blank the screen. */
  clocks: HostClocks | null;
  /** Why the last read failed; `null` once a read succeeds again. */
  error: string | null;
  refresh: () => void;
}

/**
 * `GET /host-clocks`: every host's clock reading with the tolerance it is judged by and how the
 * server keeps time (ADR-080). Read on open and every half minute, and again on `refresh`.
 */
export function useHostClocks(): HostClocksLookup {
  const [clocks, setClocks] = useState<HostClocks | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [tick, setTick] = useState(0);

  useEffect(() => {
    const left = new AbortController();
    const read = (signal: AbortSignal) =>
      apiClient
        .get<HostClocks>('/host-clocks', { signal })
        .then((answer) => {
          if (left.signal.aborted) return;
          setClocks(answer);
          setError(null);
        })
        .catch((reason: unknown) => {
          if (!left.signal.aborted) setError(reason instanceof Error ? reason.message : String(reason));
        });
    pollEvery(HOST_CLOCKS_POLL_MS, left.signal, read);
    return () => left.abort();
  }, [tick]);

  const refresh = useCallback(() => setTick((n) => n + 1), []);
  return useMemo(() => ({ clocks, error, refresh }), [clocks, error, refresh]);
}
