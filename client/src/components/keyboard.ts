import type { KeyboardEvent } from 'react';

/**
 * Keyboard behaviour for controls drawn from plain elements (`Box`, `Stack`, a table cell) where a
 * native button or list would cost the layout. Each helper gives such an element what a native
 * control has: a tab stop, Enter and Space, arrow keys in a group, and a visible focus mark.
 */

/** A keyboard focus mark drawn inside the element, so a list's or panel's edge does not clip it. */
export const FOCUS_RING = {
  '&:focus-visible': { outline: '2px solid', outlineColor: 'primary.main', outlineOffset: -2 },
} as const;

/**
 * Arrow-key movement among the items of a radio group or list box, so the group needs one tab stop
 * rather than one per row. Put it on the group's `onKeyDown`.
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

/** Enter and Space act on the element as a click does. */
export function activateOnKey(event: KeyboardEvent<HTMLElement>, act: () => void) {
  if (event.key !== 'Enter' && event.key !== ' ') return;
  event.preventDefault();
  act();
}

/**
 * Props that make a plain element a button: announced as one, reached by Tab, pressed by Enter and
 * Space as by a click. Spread them only while the element has something to do; without `onPress`
 * the element stays plain text.
 */
export function buttonProps(onPress: (() => void) | undefined) {
  if (!onPress) return {};
  return {
    role: 'button',
    tabIndex: 0,
    onClick: onPress,
    onKeyDown: (event: KeyboardEvent<HTMLElement>) => activateOnKey(event, onPress),
  } as const;
}
