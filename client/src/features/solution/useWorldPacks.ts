import { useEffect, useState } from 'react';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';

type WorldPackRow = components['schemas']['WorldPackRow'];

export interface WorldPacksState {
  packs: WorldPackRow[];
  loading: boolean;
  error: string | null;
}

/** Keeps the key of the background the result belongs to; used only while it matches the current `mapId`. */
interface Fetched {
  mapId: string;
  packs: WorldPackRow[];
  error: string | null;
}

/**
 * Published world pack versions of a background (layout).
 *
 * - An empty `mapId` yields an empty list quietly, so callers can always run the hook.
 * - Sorted newest first (`created_at:desc`): every use is version picking or a timeline.
 * - When the key changes the previous result is discarded during render (React's "adjust
 *   state on prop change"), so even reselecting the same background shows loading until the
 *   refetch ends and a stale list never poses as current. The only cache is the completed
 *   fetch for the current key.
 * - Reads every page: the timeline and the "pinned here" mark need the full history.
 * - Errors are exposed as a string only; whether to show them is up to the caller.
 */
export function useWorldPacks(mapId: string | null | undefined): WorldPacksState {
  const [fetched, setFetched] = useState<Fetched | null>(null);
  const [prevMapId, setPrevMapId] = useState(mapId);

  if (mapId !== prevMapId) {
    setPrevMapId(mapId);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    if (!mapId) return;
    let cancelled = false;
    void fetchAllPages<WorldPackRow>(`/maps/${mapId}/world-packs`, { sort: 'created_at:desc' })
      .then((packs) => {
        if (!cancelled) setFetched({ mapId, packs, error: null });
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setFetched({
            mapId,
            packs: [],
            error: err instanceof Error ? err.message : String(err),
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [mapId]);

  const current = mapId && fetched?.mapId === mapId ? fetched : null;
  return {
    packs: current?.packs ?? [],
    loading: !!mapId && !current,
    error: current?.error ?? null,
  };
}
