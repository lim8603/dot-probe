import { useCallback, useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';

export type MapVersion = components['schemas']['MapVersion'];

export interface MapVersionsState {
  /** Every published version, newest first (`version_no` descending). */
  versions: MapVersion[];
  loading: boolean;
  /** Why the last read failed, or `null`; a failed read leaves `versions` empty. */
  error: string | null;
  /** Re-reads the lineage, such as right after an import publishes. */
  refresh: () => void;
}

interface Fetched {
  mapId: string;
  versions: MapVersion[];
  error: string | null;
}

/**
 * Lineage of a background's published versions (`MapVersion`, see ADR-028), the unit a solution
 * pins (ADR-020).
 *
 * A different axis from world packs: a world pack is a compiled IR output, while a map version is
 * the background's own publication unit (source, layer mapping, CRS, tiles). The editor takes its
 * underlying background and view extent from here.
 *
 * Every page is read, so a pick list never misses an old version. When the background changes, the
 * previous result is dropped during render so a stale lineage is never served as current.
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
    // Newest first; the lineage panel, the editor's background choice and a new pin go by the latest.
    void fetchAllPages<MapVersion>(`/maps/${mapId}/versions`, { sort: 'version_no:desc' })
      .then((versions) => {
        if (!cancelled) setFetched({ mapId, versions, error: null });
      })
      .catch((err: unknown) => {
        if (!cancelled) setFetched({ mapId, versions: [], error: err instanceof Error ? err.message : String(err) });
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
    refresh,
  };
}

/** One pinned version; `null` when there is no pin or it was deleted. */
export function useMapVersion(mapId: string | null | undefined, versionId: string | null | undefined): MapVersion | null {
  // The path is `/maps/{map}/versions/{version}`. Without `/versions/` the server answers 404,
  // which this hook swallows as `null`, so a solution with a pinned version would look as if
  // it had none.
  const key = mapId && versionId ? `${mapId}/versions/${versionId}` : '';
  const [state, setState] = useState<{ version: MapVersion | null; loadedFor: string }>({ version: null, loadedFor: '' });

  useEffect(() => {
    if (!key) return undefined;
    let cancelled = false;
    void apiClient
      .get<MapVersion>(`/maps/${key}`)
      .then((version) => {
        if (!cancelled) setState({ version, loadedFor: key });
      })
      .catch(() => {
        if (!cancelled) setState({ version: null, loadedFor: key });
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  return key !== '' && state.loadedFor === key ? state.version : null;
}
