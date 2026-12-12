/**
 * The edits of an ordered step list: each hands the next list to `onChange` and leaves `steps` as
 * it was. Moving a step past either end does nothing.
 */
export function stepListEdits<T>(steps: T[], onChange: (next: T[]) => void) {
  return {
    patch: (index: number, patch: Partial<T>) => onChange(steps.map((s, i) => (i === index ? { ...s, ...patch } : s))),
    remove: (index: number) => onChange(steps.filter((_, i) => i !== index)),
    move: (index: number, delta: number) => {
      const target = index + delta;
      if (target < 0 || target >= steps.length) return;
      const next = [...steps];
      [next[index], next[target]] = [next[target], next[index]];
      onChange(next);
    },
  };
}
