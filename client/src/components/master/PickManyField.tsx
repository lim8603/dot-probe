import type { ReactNode } from 'react';
import { Autocomplete, TextField } from '@mui/material';

/** A row of master data that a list of ids may name. */
export interface PickOption {
  id: string;
  name: string;
}

/**
 * Picks any number of rows by name, as chips; the value is their ids.
 *
 * An id missing from `options` (not read yet, or deleted since) stays as a short id until removed:
 * dropping it silently would change what the next save means.
 */
export default function PickManyField({
  label,
  value,
  options,
  placeholder,
  helperText,
  readOnly = false,
  onChange,
}: {
  label: string;
  value: readonly string[];
  options: readonly PickOption[];
  /** What the empty field means, so that it does not look unset. */
  placeholder: string;
  helperText?: ReactNode;
  /** Shows the chips without remove or open controls, at full contrast so they read as facts. */
  readOnly?: boolean;
  onChange?: (next: string[]) => void;
}) {
  const byId = new Map(options.map((o) => [o.id, o]));
  const shown = value.map((id) => byId.get(id) ?? { id, name: id.slice(0, 8) });
  return (
    <Autocomplete
      multiple
      size="small"
      options={options}
      value={shown}
      getOptionLabel={(o) => o.name}
      getOptionKey={(o) => o.id}
      isOptionEqualToValue={(a, b) => a.id === b.id}
      filterSelectedOptions
      readOnly={readOnly}
      forcePopupIcon={readOnly ? false : 'auto'}
      onChange={(_, next) => onChange?.([...new Set(next.map((o) => o.id))])}
      sx={{ minWidth: 260, flex: 1 }}
      renderInput={(params) => (
        <TextField
          {...params}
          label={label}
          placeholder={shown.length > 0 ? undefined : placeholder}
          helperText={helperText}
        />
      )}
    />
  );
}
