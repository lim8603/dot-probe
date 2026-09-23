import { useState } from 'react';
import { TextField } from '@mui/material';
import { unitAdornment } from './withUnit';
import { RIGHT_INPUT } from './fieldStyles';

/**
 * Numeric field that keeps a draft string while typing and commits once on Enter or blur.
 * A controlled number input would drop the dot of "1." and record history on every key, and
 * `type="number"` spinners hide values in narrow fields. `null` renders empty; committing an
 * empty field calls `onCommit(null)`. Shared by the layout editor cards and the background
 * editor's calibration panel.
 */
export default function NumberField({
  value,
  onCommit,
  unit,
  readOnly,
  testId,
  ariaLabel,
  placeholder,
  min,
}: {
  value: number | null;
  onCommit: (next: number | null) => void;
  unit?: string;
  readOnly: boolean;
  testId?: string;
  ariaLabel: string;
  placeholder?: string;
  min?: number;
}) {
  const [draft, setDraft] = useState<string | null>(null);
  const shown = draft ?? (value === null ? '' : String(Math.round(value * 1000) / 1000));
  const commit = () => {
    if (draft === null) return;
    setDraft(null);
    if (draft.trim() === '') {
      if (value !== null) onCommit(null);
      return;
    }
    const parsed = Number(draft);
    if (!Number.isFinite(parsed)) return;
    const bounded = min !== undefined ? Math.max(min, parsed) : parsed;
    if (bounded !== value) onCommit(bounded);
  };
  return (
    <TextField
      fullWidth
      value={shown}
      disabled={readOnly}
      placeholder={placeholder}
      onChange={(event) => setDraft(event.target.value)}
      onBlur={commit}
      onKeyDown={(event) => {
        if (event.key === 'Enter') commit();
        else if (event.key === 'Escape') setDraft(null);
      }}
      slotProps={{
        htmlInput: { ...RIGHT_INPUT.htmlInput, inputMode: 'decimal', 'aria-label': ariaLabel, 'data-testid': testId },
        input: unit ? { endAdornment: unitAdornment(unit) } : undefined,
      }}
    />
  );
}
