import { useEffect, useRef } from 'react';
import { useSearchParams } from 'react-router-dom';

/** 조직 상세의 통계 카드가 목록으로 넘길 때 쓰는 쿼리 파라미터. */
export const ORGANIZATION_PARAM = 'organization';

interface FilterableCrud {
  query: { filters: Record<string, string> };
  patchFilter: (key: string, value: string) => void;
}

/**
 * 목록 뷰의 조직 필터 배선 (ADR-030).
 *
 * 조직 상세의 통계 카드는 `?organization=<id>` 로 해당 목록을 연다. 여덟 뷰가
 * 같은 배선을 반복하므로 한 곳에서 세운다 — 뷰마다 쓰면 반드시 몇 개는 파라미터를
 * 무시해 카드가 필터 없는 목록을 여는 상태가 된다.
 *
 * URL 은 **진입 시 한 번만** 읽는다. 매 렌더 반영하면 사용자가 화면에서 필터를
 * 바꿔도 URL 이 즉시 되돌려 놓는다.
 */
export function useOrganizationFilter(crud: FilterableCrud): {
  value: string;
  onChange: (value: string) => void;
} {
  const [searchParams, setSearchParams] = useSearchParams();
  const { patchFilter } = crud;
  const applied = useRef(false);

  useEffect(() => {
    if (applied.current) return;
    applied.current = true;
    const initial = searchParams.get(ORGANIZATION_PARAM);
    if (initial) patchFilter('organization_id', initial);
  }, [searchParams, patchFilter]);

  return {
    value: crud.query.filters.organization_id ?? '',
    onChange: (value: string) => {
      patchFilter('organization_id', value);
      // 딥링크로 들어온 뒤 필터를 바꾸면 URL 이 화면과 어긋난다 — 새로고침이나
      // 공유 링크가 방금 지운 필터를 되살리지 않도록 파라미터도 함께 정리한다.
      setSearchParams(
        (prev) => {
          const next = new URLSearchParams(prev);
          if (value) next.set(ORGANIZATION_PARAM, value);
          else next.delete(ORGANIZATION_PARAM);
          return next;
        },
        { replace: true },
      );
    },
  };
}
