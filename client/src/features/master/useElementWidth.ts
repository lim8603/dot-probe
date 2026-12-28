import { useCallback, useRef, useState } from 'react';
import type { GridColDef } from '@mui/x-data-grid';

/**
 * Measures an element's width in px through a callback ref, for layouts that follow the card
 * width rather than the viewport. Zero until first measured.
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
 * Drops columns in `dropOrder` until the minimum widths fit `available`, so action and value
 * columns are not clipped. `reserved` is the width of columns the table adds itself (actions).
 * Returns the columns unchanged while the width is unknown (0).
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

/** Width of the `CrudTable` action column: 28 px per icon plus 4 px gap, plus 24 px cell padding; must match `CrudTable`. */
export function actionColumnWidth(icons: number): number {
  return icons > 0 ? 24 + 32 * icons : 0;
}
