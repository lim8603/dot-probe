import { useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';

type MapVersionSource = components['schemas']['MapVersionSource'];

export interface MapVersionSourceState {
  source: MapVersionSource | null;
  loading: boolean;
  /**
   * Raster (PNG) original: the document is the picture's frame (a pixel rectangle) and only
   * the calibration is editable.
   */
  raster: boolean;
  error: string | null;
}

interface Fetched {
  key: string;
  source: MapVersionSource | null;
  raster: boolean;
  error: string | null;
}

/**
 * Editor starting point: the version's vector document plus its CRS at publish time
 * (`GET /maps/{id}/versions/{v}/source`). For a DXF version the server parses the stored
 * file, a probe-vec version is returned as stored, and a PNG is the picture's frame.
 * When the key changes the previous result is discarded during render.
 */
export function useMapVersionSource(mapId: string | undefined, versionId: string | null): MapVersionSourceState {
  const key = mapId && versionId ? `${mapId}/${versionId}` : null;
  const [fetched, setFetched] = useState<Fetched | null>(null);
  const [prevKey, setPrevKey] = useState(key);

  if (key !== prevKey) {
    setPrevKey(key);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    if (!key || !mapId || !versionId) return undefined;
    let cancelled = false;
    void apiClient
      .get<MapVersionSource>(`/maps/${mapId}/versions/${versionId}/source`)
      .then((source) => {
        if (!cancelled) setFetched({ key, source, raster: source.source_format.toUpperCase() === 'PNG', error: null });
      })
      .catch((err: unknown) => {
        if (cancelled) return;
        setFetched({ key, source: null, raster: false, error: err instanceof Error ? err.message : String(err) });
      });
    return () => {
      cancelled = true;
    };
  }, [key, mapId, versionId]);

  const current = key && fetched?.key === key ? fetched : null;
  return {
    source: current?.source ?? null,
    loading: !!key && !current,
    raster: current?.raster ?? false,
    error: current?.error ?? null,
  };
}
