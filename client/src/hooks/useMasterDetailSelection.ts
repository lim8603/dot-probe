import { useCallback, useMemo, useState } from 'react';

export interface MasterDetailSelection<T> {
  /** The selected row resolved against the current list (null if none). */
  selected: T | null;
  selectedId: string | null;
  /** Clicking the selected row again clears the selection. */
  toggle: (id: string | number) => void;
  /** **Selects** rather than toggles, for opening a row just created (never closes). */
  select: (id: string | number) => void;
}

/**
 * Selection hook for a master-detail reference list.
 *
 * Pairs with `CrudTable`'s `onRowClick` / `selectedRowId`:
 * `<CrudTable onRowClick={toggle} selectedRowId={selectedId} ... />`
 *
 * **The selection resolves against the current list.** If the selected row is not in it (another
 * page, filtered out, deleted), `selected` is null and the detail closes: no detail for a row
 * that is not visible, and none left over for a deleted row. Coming back to the original page
 * brings the selection back, so paging back and forth does not lose it.
 *
 * Clearing the selection whenever the list query changes is not an option: a debounced filter
 * update would race and wipe the selection just made.
 */
export function useMasterDetailSelection<T extends { id: string }>(
  items: T[],
  /** Row to reselect when coming back from another screen; read on the first render only. */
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
