/**
 * 편집기 헤더가 보여주는 "무엇 위에서 편집 중인가" — 솔루션 이름 + 승격 축
 * 상태 + **핀한 배경(버전@해시)**.
 *
 * ADR-020 핀 통일: 솔루션은 Draft 부터 배경을 버전@해시로 핀한다. 편집기는 그
 * 핀을 읽기만 하고 바꾸지 않는다 — 재핀("배경 업데이트")은 솔루션 상세 소관.
 */
import { useEffect, useState } from 'react';

import { apiClient } from '../../api/client';
import type { components } from '../../api/generated';

type Solution = components['schemas']['Solution'];
type BackgroundMap = components['schemas']['Map'];

export interface SolutionPin {
  solutionName: string;
  lifecycle: string | null;
  /** 핀한 배경의 id — 발행된 배경 버전(타일·extent)을 여는 키(ADR-028). */
  mapId: string | null;
  /** 핀한 배경 **버전**(0045) — 편집기가 까는 타일·extent 는 이 버전이다. 없으면 발행 전 배경. */
  mapVersionId: string | null;
  mapName: string;
  shortHash: string;
  /** 소유 조직 — 설비 카드의 규약 카탈로그(표준 + 이 조직)를 거르는 키 (ADR-063). */
  organizationId: string | null;
  loading: boolean;
}

const EMPTY: SolutionPin = {
  solutionName: '',
  lifecycle: null,
  mapId: null,
  mapVersionId: null,
  mapName: '',
  shortHash: '',
  organizationId: null,
  loading: true,
};

export function useSolutionPin(solutionId: string | undefined): SolutionPin {
  const [pin, setPin] = useState<SolutionPin>(EMPTY);

  useEffect(() => {
    if (!solutionId) return undefined;
    const controller = new AbortController();
    const { signal } = controller;

    void (async () => {
      try {
        const solution = await apiClient.get<Solution>(`/solutions/${solutionId}`, { signal });
        if (signal.aborted) return;
        // 배경 이름은 부가 정보다 — 실패해도 편집을 막지 않는다.
        let mapName = '';
        try {
          const map = await apiClient.get<BackgroundMap>(`/maps/${solution.map_id}`, { signal });
          mapName = map.name;
        } catch {
          mapName = '';
        }
        if (signal.aborted) return;
        setPin({
          solutionName: solution.name,
          lifecycle: solution.lifecycle ?? null,
          mapId: solution.map_id,
          mapVersionId: solution.map_version_id ?? null,
          mapName,
          shortHash: (solution.world_pack_hash ?? '').slice(0, 8),
          organizationId: solution.organization_id ?? null,
          loading: false,
        });
      } catch {
        if (!signal.aborted) setPin((prev) => ({ ...prev, loading: false }));
      }
    })();

    return () => controller.abort();
  }, [solutionId]);

  return pin;
}
