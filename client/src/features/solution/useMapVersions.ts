/**
 * 배경의 **발행 버전** 목록/한 건 (ADR-028 `MapVersion`) — 솔루션이 핀하는 단위다
 * (ADR-020 §4 `MapPin`, 0045). 생성 다이얼로그·재핀 다이얼로그가 목록을, 상세 머리와
 * 매니페스트가 한 건을 읽는다. 월드팩(`useWorldPacks`)과는 다른 축이다.
 */
import { useEffect, useState } from 'react';

import { apiClient, buildPageQuery } from '../../api/client';
import { type Paged, type components } from '../../api/types';

export type MapVersion = components['schemas']['MapVersion'];

export interface MapVersionsState {
  /** 최신(version_no 내림차순)이 먼저. */
  versions: MapVersion[];
  loading: boolean;
}

export function useMapVersions(mapId: string | null | undefined): MapVersionsState {
  const key = mapId ?? '';
  const [state, setState] = useState<{ versions: MapVersion[]; loadedFor: string }>({ versions: [], loadedFor: '' });

  useEffect(() => {
    if (!key) return undefined;
    let cancelled = false;
    void apiClient
      .get<Paged<MapVersion>>(
        `/maps/${key}/versions${buildPageQuery({ page: 0, pageSize: 100, sort: 'version_no:desc', filters: {} })}`,
      )
      .then((paged) => {
        if (!cancelled) setState({ versions: paged.items, loadedFor: key });
      })
      .catch(() => {
        if (!cancelled) setState({ versions: [], loadedFor: key });
      });
    return () => {
      cancelled = true;
    };
  }, [key]);

  const current = key !== '' && state.loadedFor === key;
  return { versions: current ? state.versions : [], loading: key !== '' && !current };
}

/** 핀한 버전 한 건 — 없으면(핀 없음·삭제됨) `null`. */
export function useMapVersion(mapId: string | null | undefined, versionId: string | null | undefined): MapVersion | null {
  // 주소는 `/maps/{map}/versions/{version}` 이다 — `/versions/` 가 빠진 채로 부르면
  // 404 가 돌아오고, 훅이 그것을 조용히 `null` 로 삼켜 **핀한 버전이 있는 솔루션도
  // 「발행 버전 없음」으로 보였다**(#198 실측: 승격 게이트 후보 줄 · 상세 매니페스트).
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
