/**
 * 실행 모드와 시뮬레이터 — 순수 계산과 후보 조회 (ADR-070 결정 2).
 *
 * 컴포넌트 파일([`RunModeFields.tsx`](./RunModeFields.tsx))에서 분리 —
 * react-refresh/only-export-components (`softwareScope` 와 같은 규율).
 */
import { useEffect, useState } from 'react';

import { apiClient, buildPageQuery } from '../../api/client';
import { type Paged, type components } from '../../api/types';

/**
 * 목록이 주는 행 — 계열 이름 · 버전 같은 **파생 칸**은 뷰가 채운다. 쓰기 응답의
 * `SwInstanceRow`(기반 테이블)와 형태가 다르다.
 */
export type SwInstanceRow = components['schemas']['SwInstance'];

/**
 * 화면이 아는 실행 모드는 **둘**이다. 서버 열 `environment_profile` 은 `SHADOW` ·
 * `CANARY` 도 담을 수 있지만 그 둘은 실행 의미가 없어(#197 구현 답 ①) 화면에 세우지
 * 않는다. 판정도 서버와 같게 한다: **`LIVE` 인가 아닌가** 하나로 가른다.
 */
export const RUN_MODES = ['SIMULATION', 'LIVE'] as const;
export type RunMode = (typeof RUN_MODES)[number];

export function runModeOf(profile: string | null | undefined): RunMode {
  return profile === 'LIVE' ? 'LIVE' : 'SIMULATION';
}

/** 이 솔루션이 시뮬레이터 둘을 들어야 하는가 — 시작을 가르는 것도 같은 판정이다. */
export function needsSimulators(profile: string | null | undefined): boolean {
  return runModeOf(profile) === 'SIMULATION';
}

/**
 * 시뮬레이터 후보 = **소프트웨어 설치본 전부**.
 *
 * 서버는 두 칸을 `sw_instances` FK 로만 본다 — 「이 설치본이 오더 시뮬레이터인가」를
 * 가를 표식이 아직 없다(계열에 종류 열이 없다). 그래서 화면도 **좁히지 않는다**:
 * 잘못 좁히면 있어야 할 후보가 조용히 사라지고, 그때 사람은 고를 것이 없다는 말만
 * 듣는다. 대신 항목이 계열 · 버전 · 호스트를 다 적어 사람이 가릴 수 있게 한다.
 */
export function useSimulatorCandidates(): { items: SwInstanceRow[]; loading: boolean } {
  const [state, setState] = useState<{ items: SwInstanceRow[]; loading: boolean }>({
    items: [],
    loading: true,
  });

  useEffect(() => {
    let cancelled = false;
    void apiClient
      .get<Paged<SwInstanceRow>>(
        `/sw-instances${buildPageQuery({ page: 0, pageSize: 100, filters: {}, sort: 'package_name:asc' })}`,
      )
      .then((paged) => {
        if (!cancelled) setState({ items: paged.items, loading: false });
      })
      .catch(() => {
        if (!cancelled) setState({ items: [], loading: false });
      });
    return () => {
      cancelled = true;
    };
  }, []);

  return state;
}

/** 「probe-simorder 1.4.0 · sim-01」 — 콤보 항목과 읽기 표시가 같은 글자를 쓴다. */
export function simulatorLabel(row: SwInstanceRow): string {
  const head = [row.package_name, row.release_version].filter(Boolean).join(' ');
  return head ? `${head} · ${row.host_name}` : row.host_name;
}

/** 고른 설치본의 이름 — 목록이 아직 없거나 후보 밖이면 id 를 줄여 보인다. */
export function simulatorName(id: string | null | undefined, items: SwInstanceRow[]): string | null {
  if (!id) return null;
  const row = items.find((r) => r.id === id);
  return row ? simulatorLabel(row) : id.slice(0, 8);
}
