import { useCallback, useRef, useState } from 'react';
import type { GridColDef } from '@mui/x-data-grid';

/**
 * 요소의 폭(px)을 잰다 — 콜백 ref 로 붙인다. 뷰포트가 아니라 **카드 폭**으로 표 열 · 세 칸 배치를
 * 가르는 자리(#212 리뷰 R6)가 쓴다. 재기 전에는 0 이다.
 */
export function useElementWidth<T extends HTMLElement = HTMLDivElement>() {
  const [width, setWidth] = useState(0);
  const observer = useRef<ResizeObserver | null>(null);
  const ref = useCallback((node: T | null) => {
    observer.current?.disconnect();
    observer.current = null;
    if (!node) return;
    observer.current = new ResizeObserver((entries) => setWidth(Math.round(entries[0].contentRect.width)));
    observer.current.observe(node);
  }, []);
  return [ref, width] as const;
}

/**
 * 열 최소폭 합이 `available` 을 넘으면 `dropOrder` 순서로 열을 뺀다 — 액션 열 · 값 열이 잘리지
 * 않게(#212 리뷰 R6). `reserved` = 표가 따로 붙이는 열(액션)의 폭. 폭을 아직 모르면(0) 그대로 둔다.
 */
export function fitColumns(
  columns: GridColDef[],
  available: number,
  dropOrder: string[],
  reserved = 0,
): GridColDef[] {
  if (available <= 0) return columns;
  const widthOf = (c: GridColDef) => c.width ?? c.minWidth ?? 100;
  let visible = columns;
  for (const field of dropOrder) {
    if (visible.reduce((sum, c) => sum + widthOf(c), reserved) <= available) break;
    visible = visible.filter((c) => c.field !== field);
  }
  return visible;
}

/** `CrudTable` 액션 열 폭 — 아이콘 28 + 간격 4 씩 · 셀 여백 24(`CrudTable` 과 같은 셈). */
export function actionColumnWidth(icons: number): number {
  return icons > 0 ? 24 + 32 * icons : 0;
}
