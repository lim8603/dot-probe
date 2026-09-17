import { useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';

type MapVersionSource = components['schemas']['MapVersionSource'];

export interface MapVersionSourceState {
  source: MapVersionSource | null;
  loading: boolean;
  /** 래스터(PNG) 원본 — 서버가 422 로 답한다. 선분이 없어 이 편집기가 열 수 없다. */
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
 * 편집기의 출발점 — 그 버전의 벡터 문서 + 발행 때의 CRS(`GET /maps/{id}/versions/{v}/source`).
 * DXF 버전은 서버가 저장본을 파싱해 주고 probe-vec 는 저장본 그대로다. 키가 바뀌면 이전 결과를
 * 렌더 중에 폐기한다(`useMapVersions` 와 같은 규율).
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
        if (!cancelled) setFetched({ key, source, raster: false, error: null });
      })
      .catch((err: unknown) => {
        if (cancelled) return;
        const raster = err instanceof ApiError && err.status === 422;
        setFetched({ key, source: null, raster, error: err instanceof Error ? err.message : String(err) });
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
