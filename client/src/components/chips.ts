import type { ChipProps } from '@mui/material';

/** Shared Chip helpers. */

/** Shared look of an on/off state chip: on = filled + success, off = outlined + default. */
export function booleanStateChip(on: boolean): Pick<ChipProps, 'color' | 'variant'> {
  return on
    ? { color: 'success', variant: 'filled' }
    : { color: 'default', variant: 'outlined' };
}

/** Normalises chip input: trims, drops empty values and duplicates, keeping input order. */
export function normalizeChips(value: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of value) {
    const s = raw.trim();
    if (s && !seen.has(s)) {
      seen.add(s);
      out.push(s);
    }
  }
  return out;
}
