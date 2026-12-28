import { useState } from 'react';

/** Whether two records hold the same keys with equal values (`same`, identity by default). */
export function sameRecord<V>(
  a: Record<string, V>,
  b: Record<string, V>,
  same: (p: V, q: V) => boolean = Object.is,
): boolean {
  const keys = Object.keys(a);
  if (keys.length !== Object.keys(b).length) return false;
  return keys.every((key) => key in b && same(a[key], b[key]));
}

/**
 * Returns the previous value while `equal` holds, so a value derived anew on every frame keeps its
 * identity until its content changes, and effects depending on it run only then.
 *
 * The kept value is state set during render, React's pattern for information from previous
 * renders: a change re-renders the caller once more before its children see the new value.
 */
export function useStableValue<T>(value: T, equal: (prev: T, next: T) => boolean): T {
  const [kept, setKept] = useState(value);
  if (kept !== value && !equal(kept, value)) {
    setKept(value);
    return value;
  }
  return kept;
}
