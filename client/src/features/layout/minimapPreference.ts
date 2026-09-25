/**
 * Persists the collapsed state of the minimap (OverviewMap).
 *
 * The minimap sits bottom-left and overlaps robots and popups near the origin. Instead of moving
 * it, it follows the usual map tool idiom: a collapse toggle whose state is remembered, because
 * collapsing is a working habit rather than a one-off action.
 *
 * It lives in localStorage rather than redux `uiSlice` (like other persisted UI state) because
 * `LayoutCanvas` is a leaf canvas with no store access, and coupling it to the store for a value
 * only the canvas reads is not worth it. Move it to `uiSlice` once a reader outside the canvas
 * appears.
 */
export const MINIMAP_COLLAPSED_STORAGE_KEY = 'probe.minimapCollapsed';

/** Stored collapsed state; expanded by default. */
export function readMinimapCollapsed(): boolean {
  if (typeof localStorage === 'undefined') return false;
  return localStorage.getItem(MINIMAP_COLLAPSED_STORAGE_KEY) === 'true';
}

export function writeMinimapCollapsed(collapsed: boolean): void {
  if (typeof localStorage === 'undefined') return;
  localStorage.setItem(MINIMAP_COLLAPSED_STORAGE_KEY, String(collapsed));
}
