/**
 * 가동 중 라이브 목록 — 라이브 셀렉터 바의 데이터 원천 (ui_spec §3.2.0).
 *
 * "라이브"는 두 축이 **동시에** 참일 때만이다: 승격 축 `lifecycle === 'live'`
 * 이고 실행 축이 `Running(...)`. 하나만 보면 승격만 되고 안 도는 솔루션이나
 * 드래프트 시뮬레이션까지 관제 대상으로 딸려 들어온다(ADR-020 두 축 분리).
 *
 * 배경(CAD) 1개당 라이브 1개(ADR-022)라 목록은 사실상 층 목록이다.
 */
import { useCallback, useEffect, useState } from 'react';

import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import type { components } from '../../api/generated';
import { isRunning } from '../solution/solutionMeta';

type Solution = components['schemas']['Solution'];

export interface LiveSolution {
  id: string;
  name: string;
  /** 핀한 배경 — 관제 맵이 깔 타일의 출처. */
  mapId: string;
  /** 핀한 배경 버전(0045) — 없으면 최신으로 폴백. */
  mapVersionId: string | null;
}

export interface LiveSolutionsState {
  lives: LiveSolution[];
  loading: boolean;
  error: string | null;
  reload: () => void;
}

/** 한 화면에 나열할 수 있는 층 수를 넉넉히 넘는 상한 — 페이징 UI 는 두지 않는다. */
const PAGE_SIZE = 100;

export function useLiveSolutions(): LiveSolutionsState {
  const [lives, setLives] = useState<LiveSolution[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const [nonce, setNonce] = useState(0);

  const reload = useCallback(() => setNonce((n) => n + 1), []);

  // 조회는 콜백 안에서만 상태를 만진다 — effect 본문에서 직접 setState 하면
  // 연쇄 렌더가 되고(react-hooks/set-state-in-effect), 재조회 경로와 최초
  // 조회 경로가 갈라진다.
  const fetchLives = useCallback(async (signal: AbortSignal) => {
    setLoading(true);
    try {
      const paged = await apiClient.get<Paged<Solution>>(
        `/solutions${buildPageQuery({
          page: 0,
          pageSize: PAGE_SIZE,
          sort: 'name:asc',
          filters: { lifecycle: 'live' },
        })}`,
        { signal },
      );
      if (signal.aborted) return;
      setLives(
        paged.items
          .filter((s) => isRunning(String(s.state ?? '')))
          .map((s) => ({ id: s.id, name: s.name, mapId: s.map_id, mapVersionId: s.map_version_id ?? null })),
      );
      setError(null);
    } catch (err) {
      if (signal.aborted) return;
      setLives([]);
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      if (!signal.aborted) setLoading(false);
    }
  }, []);

  useEffect(() => {
    const controller = new AbortController();
    void fetchLives(controller.signal);
    return () => controller.abort();
  }, [fetchLives, nonce]);

  return { lives, loading, error, reload };
}
