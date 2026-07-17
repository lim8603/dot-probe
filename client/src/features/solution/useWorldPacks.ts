import { useEffect, useState } from 'react';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { type components } from '../../api/types';

type WorldPackRow = components['schemas']['WorldPackRow'];

export interface WorldPacksState {
  packs: WorldPackRow[];
  loading: boolean;
  error: string | null;
  /** 서버 total 이 페이지 상한(100)을 넘어 목록이 잘렸는지 — 소비처가 표기 판단. */
  truncated: boolean;
}

/** 어느 배경의 결과인지 키를 함께 보관 — 반환값은 현재 layoutId 와 일치할 때만 쓴다. */
interface Fetched {
  layoutId: string;
  packs: WorldPackRow[];
  total: number;
  error: string | null;
}

/**
 * 배경(레이아웃)의 발행된 월드팩 버전 목록 훅 (#093 — 058E 리뷰 백로그:
 * SolutionsView·RepinDialog·VersionLineagePanel 에 복붙되던 fetch 추출).
 *
 * - `layoutId` 가 비면 조용히 빈 목록 — 호출부는 조건 없이 항상 훅을 탄다.
 * - 정렬은 최신순(created_at:desc)으로 통일한다: 세 소비처 모두 "버전 선택/
 *   타임라인" 맥락이라 최신이 먼저 와야 한다.
 * - 키가 전환되면 이전 결과를 렌더 중에 즉시 폐기한다(React "adjust state on
 *   prop change" 패턴) — 같은 배경을 다시 선택해도 재조회가 끝날 때까지
 *   loading 게이트가 걸리고, stale 목록이 최신인 척 서빙되지 않는다(#093
 *   Sage 리뷰). 결과적으로 캐시는 "현재 키의 완료된 조회" 하나뿐이다.
 * - 목록은 최신 100개까지만 가져온다 — 초과분은 `truncated` 로 신호한다.
 * - 에러는 문자열로 노출만 한다 — 표기할지(계보 패널) 무시할지(선택 셀렉트,
 *   해시만으로 성립)는 호출부 소관.
 */
export function useWorldPacks(layoutId: string | null | undefined): WorldPacksState {
  const [fetched, setFetched] = useState<Fetched | null>(null);
  const [prevLayoutId, setPrevLayoutId] = useState(layoutId);

  if (layoutId !== prevLayoutId) {
    setPrevLayoutId(layoutId);
    if (fetched) setFetched(null);
  }

  useEffect(() => {
    if (!layoutId) return;
    let cancelled = false;
    void apiClient
      .get<Paged<WorldPackRow>>(
        `/layouts/${layoutId}/world-packs${buildPageQuery({
          page: 0,
          pageSize: 100,
          sort: 'created_at:desc',
          filters: {},
        })}`,
      )
      .then((paged) => {
        if (!cancelled) {
          setFetched({ layoutId, packs: paged.items, total: paged.total, error: null });
        }
      })
      .catch((err: unknown) => {
        if (!cancelled) {
          setFetched({
            layoutId,
            packs: [],
            total: 0,
            error: err instanceof Error ? err.message : String(err),
          });
        }
      });
    return () => {
      cancelled = true;
    };
  }, [layoutId]);

  const current = layoutId && fetched?.layoutId === layoutId ? fetched : null;
  return {
    packs: current?.packs ?? [],
    loading: !!layoutId && !current,
    error: current?.error ?? null,
    truncated: current ? current.packs.length < current.total : false,
  };
}
