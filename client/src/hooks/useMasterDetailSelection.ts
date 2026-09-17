import { useCallback, useMemo, useState } from 'react';

/**
 * Pattern B 마스터-디테일 레퍼런스 선택 훅 (TASK-058D 리뷰 — 뷰마다 반복되던
 * 선택 상태를 추출).
 *
 * `CrudTable` 의 `onRowClick`/`selectedRowId` 와 짝으로 쓴다:
 * `<CrudTable onRowClick={toggle} selectedRowId={selectedId} ... />`
 *
 * **선택은 현재 목록에서 해석한다**: 선택 행이 지금 목록에 없으면(다른 페이지·
 * 필터 밖·삭제됨) `selected` 가 null 이라 상세도 닫힌다. 보이지 않는 행의 상세를
 * 띄우지 않고, 삭제된 행의 상세가 남지도 않는다. 원래 페이지로 돌아오면 선택이
 * 되살아난다 — 페이징하며 오가는 동안 선택을 잃지 않게 하는 의도된 동작이다.
 *
 * (목록 조건이 바뀔 때 선택을 강제로 비우는 방식도 검토했으나, 디바운스된 필터
 * 갱신이 직전 선택을 지우는 레이스가 생겨 채택하지 않았다.)
 */
export interface MasterDetailSelection<T> {
  /** 현재 목록에서 해석된 선택 행 (없으면 null). */
  selected: T | null;
  selectedId: string | null;
  /** 같은 행을 다시 누르면 선택 해제(토글). */
  toggle: (id: string | number) => void;
  /** 토글이 아니라 **선택** — 방금 만든 행을 열 때(닫힘 없음). */
  select: (id: string | number) => void;
}

export function useMasterDetailSelection<T extends { id: string }>(
  items: T[],
  /** 다른 화면에서 돌아올 때 다시 고를 행 — 첫 렌더에만 읽는다. */
  initialId: string | null = null,
): MasterDetailSelection<T> {
  const [selectedId, setSelectedId] = useState<string | null>(initialId);

  const selected = useMemo(
    () => (selectedId ? (items.find((i) => i.id === selectedId) ?? null) : null),
    [items, selectedId],
  );

  const toggle = useCallback(
    (id: string | number) => setSelectedId((prev) => (prev === String(id) ? null : String(id))),
    [],
  );

  const select = useCallback((id: string | number) => setSelectedId(String(id)), []);

  return { selected, selectedId, toggle, select };
}
