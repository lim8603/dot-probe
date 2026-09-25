/**
 * Running live solutions, the data source of the live selector bar.
 *
 * A solution counts as live only when both axes agree: lifecycle `live` and execution state
 * `Running(...)`. Checking one axis alone would pull in promoted solutions that are not running,
 * or draft simulations. See ADR-020.
 *
 * There is one live solution per background map (ADR-022), so the list is in effect a list of
 * floors.
 */
import { useCallback, useEffect, useState } from 'react';

import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import type { components } from '../../api/generated';
import { isRunning } from '../solution/solutionMeta';

type Solution = components['schemas']['Solution'];

export interface LiveSolution {
  id: string;
  name: string;
  /** Pinned background map; the source of the monitoring map's tiles. */
  mapId: string;
  /** Pinned background map version; null falls back to the latest. */
  mapVersionId: string | null;
}

export interface LiveSolutionsState {
  lives: LiveSolution[];
  loading: boolean;
  error: string | null;
  reload: () => void;
}

/** Comfortably above the number of floors one screen can list, so there is no paging UI. */
const PAGE_SIZE = 100;

/** Loads the running live solutions; `reload` refetches. */
export function useLiveSolutions(): LiveSolutionsState {
  const [lives, setLives] = useState<LiveSolution[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);

  const reload = useCallback(() => setNonce((n) => n + 1), []);

  // State is set only inside this callback: calling setState directly in the effect body
  // cascades renders (react-hooks/set-state-in-effect) and splits the first load from reloads.
  const fetchLives = useCallback(async (signal: AbortSignal) => {
    setLoading(true);
    try {
      const paged = await apiClient.get<Paged<Solution>>(
        `/solutions${buildPageQuery({
          page: 0,
          pageSize: PAGE_SIZE,
          sort: 'name:asc',
          filters: { lifecycle: 'live' },
        })}`,
        { signal },
      );
      if (signal.aborted) return;
      setLives(
        paged.items
          .filter((s) => isRunning(String(s.state ?? '')))
          .map((s) => ({ id: s.id, name: s.name, mapId: s.map_id, mapVersionId: s.map_version_id ?? null })),
      );
      setError(null);
    } catch (err) {
      if (signal.aborted) return;
      setLives([]);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      if (!signal.aborted) setLoading(false);
    }
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    void fetchLives(controller.signal);
    return () => controller.abort();
  }, [fetchLives, nonce]);

  return { lives, loading, error, reload };
}
