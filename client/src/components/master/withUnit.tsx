import { InputAdornment } from '@mui/material';

/** `TextField` slots a unit cell can be added to; the caller's existing slots are merged. */
interface UnitSlots {
  input?: Record<string, unknown>;
  htmlInput?: Record<string, unknown>;
}

/** Unit cell at the right edge of an input; also used by fields without a unit in their label. */
export function unitAdornment(unit: string) {
  return (
    <InputAdornment position="end" className="probe-unit">
      {unit}
    </InputAdornment>
  );
}

/**
 * Splits "Max payload (kg)" into the visible label "Max payload" and a "kg" unit cell.
 * The accessible name keeps the full text, so readers and tests find the same name. Labels
 * without a parenthesised unit are returned as-is; the theme styles the `probe-unit` cell.
 * Spread into a `TextField` as `{...withUnit(label, slotProps)}`.
 */
export function withUnit(label: string, slotProps: UnitSlots = {}) {
  const match = /^(.*?)\s*\(([^()]+)\)\s*$/.exec(label);
  if (!match) return { label, slotProps };
  const [, base, unit] = match;
  return {
    label: base,
    slotProps: {
      ...slotProps,
      htmlInput: { ...slotProps.htmlInput, 'aria-label': label },
      input: { ...slotProps.input, endAdornment: unitAdornment(unit) },
    },
  };
}
