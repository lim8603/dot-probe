import { useCallback, useEffect, useState } from 'react';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';

type MapVersion = components['schemas']['MapVersion'];

export interface MapVersionsState {
  versions: MapVersion[];
  loading: boolean;
  error: string | null;
  /** 서버 total 이 페이지 상한(100)을 넘어 목록이 잘렸는지. */
  truncated: boolean;
  /** 임포트 발행 직후처럼 계보를 다시 읽어야 할 때. */
  refresh: () => void;
}

interface Fetched {
  mapId: string;
  versions: MapVersion[];
  total: number;
  error: string | null;
}

/**
 * 배경의 **발행 버전(MapVersion)** 계보 훅 (ADR-028, TASK-059B).
 *
 * 월드팩([[useWorldPacks]])과는 다른 축이다 — 월드팩은 합성 IR 산출물이고,
 * 이건 배경 자체의 발행 단위(원본 + 레이어 매핑 + CRS + 타일)다. 편집기가
 * 바닥에 깔 배경과 뷰 extent 가 여기서 나온다.
 *
 * `useWorldPacks` 와 같은 키 전환 규율을 따른다: 배경이 바뀌면 이전 결과를
 * 렌더 중에 폐기해 stale 계보가 최신인 척 서빙되지 않게 한다(#093 Sage).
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
          // 최신 발행이 먼저 — 계보 패널과 편집기 배경 선택이 모두 최신 기준이다.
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
