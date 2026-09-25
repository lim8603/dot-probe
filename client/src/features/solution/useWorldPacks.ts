import { useEffect, useState } from 'react';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';

type WorldPackRow = components['schemas']['WorldPackRow'];

export interface WorldPacksState {
  packs: WorldPackRow[];
  loading: boolean;
  error: string | null;
  /**
   * Whether the list was cut because the server total exceeds the page cap (100); the caller
   * decides whether to say so.
   */
  truncated: boolean;
}

/** Keeps the key of the background the result belongs to; used only while it matches the current `mapId`. */
interface Fetched {
  mapId: string;
  packs: WorldPackRow[];
  total: number;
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
 * - Fetches at most the newest 100; more is signalled through `truncated`.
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
    void apiClient
      .get<Paged<WorldPackRow>>(
        `/maps/${mapId}/world-packs${buildPageQuery({
          page: 0,
          pageSize: 100,
          sort: 'created_at:desc',
          filters: {},
        })}`,
      )
      .then((paged) => {
        if (!cancelled) {
          setFetched({ mapId, packs: paged.items, total: paged.total, error: null });
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setFetched({
            mapId,
            packs: [],
            total: 0,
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
    truncated: current ? current.packs.length < current.total : false,
  };
}
