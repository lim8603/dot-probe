/**
 * 편집기가 바닥에 깔 **발행된 배경 버전** (ADR-028, TASK-059B 스트림 B).
 *
 * 편집기의 현장 범위(extent)는 그동안 클라 상수(`DEFAULT_SITE_EXTENT`,
 * 800×600 m)였다. 이제 범위는 임포트 산출물이다 — 배경 버전의 CRS + 도면
 * 바운딩 박스에서 **서버가** 산출한 값을 그대로 쓴다.
 *
 * 발행된 버전이 없는 배경(임포트 전)에서는 `null` 을 돌려주고, 호출부가 종전
 * 상수 + 플레이스홀더로 폴백한다 — 임포트 전에도 편집기가 열려야 한다.
 *
 * **어느 버전인가**: 솔루션이 핀한 버전(`versionId`, ADR-020 §4 · 0045)이 있으면 그것
 * 하나를 읽는다 — 새 버전이 발행돼도 이 화면은 움직이지 않는다. 핀이 없을 때만(발행 전
 * 배경 · 솔루션 밖에서 배경만 보는 자리) 최신 버전으로 폴백한다.
 */
import { useEffect, useState } from 'react';
import type { Extent } from 'ol/extent';

import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';

type MapVersion = components['schemas']['MapVersion'];

export interface MapBackground {
  version: MapVersion;
  /** 서버 유래 현장 범위 — OL `Extent` 순서 `[minX, minY, maxX, maxY]`. */
  extent: Extent;
}

export interface MapBackgroundState {
  background: MapBackground | null;
  loading: boolean;
}

export function useMapBackground(
  mapId: string | null | undefined,
  versionId?: string | null,
): MapBackgroundState {
  const key = mapId ? `${mapId}/${versionId ?? ''}` : '';
  const [state, setState] = useState<MapBackgroundState>({ background: null, loading: !!mapId });
  const [prevKey, setPrevKey] = useState(key);

  if (key !== prevKey) {
    setPrevKey(key);
    // 배경이 바뀌면 이전 extent 를 즉시 폐기한다 — stale 범위 위에 오버레이를
    // 그리면 좌표가 어긋난 채로 보인다(#093 키 전환 규율).
    setState({ background: null, loading: !!mapId });
  }

  useEffect(() => {
    // 키 전환 블록이 이미 `{ background: null, loading: !!mapId }` 로 맞춰 두므로
    // 여기서 빈 키를 다시 setState 할 필요가 없다(연쇄 렌더 방지).
    if (!mapId) return undefined;
    const controller = new AbortController();
    const request: Promise<MapVersion | undefined> = versionId
      ? apiClient.get<MapVersion>(`/maps/${mapId}/versions/${versionId}`, { signal: controller.signal })
      : apiClient
          .get<Paged<MapVersion>>(
            `/maps/${mapId}/versions${buildPageQuery({
              page: 0,
              pageSize: 1,
              sort: 'version_no:desc',
              filters: {},
            })}`,
            { signal: controller.signal },
          )
          .then((paged) => paged.items[0]);
    void request
      .then((version) => {
        if (controller.signal.aborted) return;
        setState({
          background: version
            ? {
                version,
                extent: [
                  version.extent.min_x,
                  version.extent.min_y,
                  version.extent.max_x,
                  version.extent.max_y,
                ],
              }
            : null,
          loading: false,
        });
      })
      .catch(() => {
        // 배경 타일은 부가 정보다 — 실패해도 편집을 막지 않고 폴백한다.
        if (!controller.signal.aborted) setState({ background: null, loading: false });
      });
    return () => controller.abort();
  }, [mapId, versionId]);

  return mapId ? state : { background: null, loading: false };
}
