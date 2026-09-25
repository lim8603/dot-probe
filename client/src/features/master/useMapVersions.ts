import { useCallback, useEffect, useState } from 'react';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';

type MapVersion = components['schemas']['MapVersion'];

export interface MapVersionsState {
  versions: MapVersion[];
  loading: boolean;
  error: string | null;
  /** Whether the server total exceeds the page limit (100), so the list is cut short. */
  truncated: boolean;
  /** Re-reads the lineage, such as right after an import publishes. */
  refresh: () => void;
}

interface Fetched {
  mapId: string;
  versions: MapVersion[];
  total: number;
  error: string | null;
}

/**
 * Lineage of a background's published versions (`MapVersion`, see ADR-028).
 *
 * A different axis from world packs: a world pack is a compiled IR output, while a map version is
 * the background's own publication unit (source, layer mapping, CRS, tiles). The editor takes its
 * underlying background and view extent from here.
 *
 * When the background changes, the previous result is dropped during render so a stale lineage is
 * never served as current.
 */
export function useMapVersions(mapId: string | null | undefined): MapVersionsState {
  const [fetched, setFetched] = useState<Fetched | null>(null);
  const [prevMapId, setPrevMapId] = useState(mapId);
  const [reloadToken, setReloadToken] = useState(0);

  if (mapId !== prevMapId) {
    setPrevMapId(mapId);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    if (!mapId) return undefined;
    let cancelled = false;
    void apiClient
      .get<Paged<MapVersion>>(
        `/maps/${mapId}/versions${buildPageQuery({
          page: 0,
          pageSize: 100,
          // Newest first; both the lineage panel and the editor's background choice go by the latest.
          sort: 'version_no:desc',
          filters: {},
        })}`,
      )
      .then((paged) => {
        if (!cancelled) {
          setFetched({ mapId, versions: paged.items, total: paged.total, error: null });
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setFetched({
            mapId,
            versions: [],
            total: 0,
            error: err instanceof Error ? err.message : String(err),
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [mapId, reloadToken]);

  const refresh = useCallback(() => {
    setFetched(null);
    setReloadToken((token) => token + 1);
  }, []);

  const current = mapId && fetched?.mapId === mapId ? fetched : null;
  return {
    versions: current?.versions ?? [],
    loading: !!mapId && !current,
    error: current?.error ?? null,
    truncated: current ? current.versions.length < current.total : false,
    refresh,
  };
}
