import type { KeyboardEvent } from 'react';

/**
 * Arrow-key movement among the items of a radio group or list box drawn from plain elements, so
 * the group needs one tab stop rather than one per row. Put it on the group's `onKeyDown`.
 *
 * Down and Up move one item, Home and End to the ends; items marked `aria-disabled` are skipped.
 * Returns the item focus moved to, or null when the key is not one of these.
 */
export function moveFocusInList(event: KeyboardEvent<HTMLElement>, itemRole: 'radio' | 'option'): HTMLElement | null {
  if (!['ArrowDown', 'ArrowUp', 'Home', 'End'].includes(event.key)) return null;
  const items = Array.from(
    event.currentTarget.querySelectorAll<HTMLElement>(`[role="${itemRole}"]:not([aria-disabled="true"])`),
  );
  if (items.length === 0) return null;
  event.preventDefault();
  const at = items.indexOf(document.activeElement as HTMLElement);
  const next =
    event.key === 'Home'
      ? 0
      : event.key === 'End'
        ? items.length - 1
        : event.key === 'ArrowDown'
          ? Math.min(items.length - 1, at + 1)
          : Math.max(0, at - 1);
  items[next].focus();
  return items[next];
}

/** Enter and Space act on an item drawn from a plain element as a click does. */
export function activateOnKey(event: KeyboardEvent<HTMLElement>, act: () => void) {
  if (event.key !== 'Enter' && event.key !== ' ') return;
  event.preventDefault();
  act();
}
