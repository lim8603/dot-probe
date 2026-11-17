import { useEffect, useRef } from 'react';

/**
 * The map toolbar's floating panels (display options, search) are not modal: a modal's invisible
 * backdrop takes the map's wheel, drag and clicks for as long as it is open, and these panels are
 * read while looking at the map. Spread onto a MUI `Menu` or `Popover`, the root lets pointers
 * through; the panel's paper sets `pointerEvents: 'auto'` to take them itself, and
 * `useCloseOnOutsidePress` stands in for the backdrop's outside click.
 */
export const NON_MODAL = {
  hideBackdrop: true,
  disableScrollLock: true,
  disableEnforceFocus: true,
  sx: { pointerEvents: 'none' },
} as const;

/** Anything that can tell whether a node lies inside it, as a DOM element can. */
interface Container {
  contains(node: Node | null): boolean;
}

/** Whether a press landed outside both the panel and the button that opened it. */
export function pressIsOutside(target: Node | null, panel: Container | null, anchor: Container): boolean {
  return !(panel?.contains(target) || anchor.contains(target));
}

/**
 * Closes a non-modal panel on a pointer press outside it and outside the button that opened it.
 * A wheel turn is no press, so zooming the map leaves the panel open.
 */
export function useCloseOnOutsidePress(
  anchor: HTMLElement | null,
  panel: { current: HTMLElement | null },
  onClose: () => void,
) {
  const close = useRef(onClose);
  useEffect(() => {
    close.current = onClose;
  });
  useEffect(() => {
    if (!anchor) return undefined;
    const onPress = (event: PointerEvent) => {
      if (pressIsOutside(event.target as Node | null, panel.current, anchor)) close.current();
    };
    document.addEventListener('pointerdown', onPress, true);
    return () => document.removeEventListener('pointerdown', onPress, true);
  }, [anchor, panel]);
}
