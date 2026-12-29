import { useState } from 'react';
import { TextField, type SxProps, type Theme } from '@mui/material';

import { RIGHT_INPUT } from './fieldStyles';
import { unitAdornment } from './withUnit';

/**
 * A length in whole millimetres, either way from zero.
 *
 * What is typed stays on screen until the field is left: a lone minus sign is no number yet, and
 * dropping it would leave no way to type a negative length. A text input rather than
 * `type="number"`, whose spinner arrows hide four-digit negatives in a narrow field.
 */
export default function WholeMmField({
  value,
  onChange,
  name,
  label,
  placeholder,
  disabled,
  alignRight = false,
  fullWidth,
  testId,
  sx,
}: {
  value: number | null;
  /** `null` = the field was emptied. */
  onChange: (next: number | null) => void;
  /** Accessible name, in full where the label is one letter. */
  name: string;
  label?: string;
  placeholder?: string;
  disabled?: boolean;
  alignRight?: boolean;
  fullWidth?: boolean;
  testId?: string;
  sx?: SxProps<Theme>;
}) {
  const [typed, setTyped] = useState<string | null>(null);
  const type = (raw: string) => {
    setTyped(raw);
    if (raw.trim() === '') {
      onChange(null);
      return;
    }
    const parsed = Math.trunc(Number(raw));
    if (Number.isFinite(parsed)) onChange(parsed);
  };
  return (
    <TextField
      label={label}
      value={typed ?? (value === null ? '' : String(value))}
      placeholder={placeholder}
      disabled={disabled}
      fullWidth={fullWidth}
      onChange={(event) => type(event.target.value)}
      onBlur={() => setTyped(null)}
      slotProps={{
        htmlInput: {
          ...(alignRight ? RIGHT_INPUT.htmlInput : {}),
          step: 1,
          inputMode: 'numeric',
          'aria-label': name,
          'data-testid': testId,
        },
        input: { endAdornment: unitAdornment('mm') },
      }}
      sx={sx}
    />
  );
}
