import { Autocomplete, TextField } from '@mui/material';

/** One choice of a {@link PickField}: the value sent and the words a person reads and types. */
export interface PickOption {
  id: string;
  label: string;
}

/**
 * Picks one value from a list by typing part of its label: a long list (hundreds of places,
 * payloads or versions) is narrowed as one types rather than scrolled through a menu. Enter takes
 * the first match.
 *
 * `''` is "nothing picked". A picked value the list no longer holds (the list reloaded, a world swap
 * removed it) stays readable as its id instead of the field going blank.
 */
export default function PickField({
  value,
  onChange,
  options,
  name,
  placeholder,
  noOptionsText,
  helperText,
  error = false,
  disabled = false,
  dataAttr,
}: {
  value: string;
  onChange: (id: string) => void;
  options: readonly PickOption[];
  /** What a reader hears the field called; the label drawn above it is not tied to it. */
  name: string;
  placeholder?: string;
  /** Shown in the open list when nothing matches what was typed. */
  noOptionsText: string;
  helperText?: string;
  error?: boolean;
  disabled?: boolean;
  /** A `data-*` attribute set on the input, for tests and the album to find the field. */
  dataAttr?: string;
}) {
  const picked = value ? (options.find((o) => o.id === value) ?? { id: value, label: value }) : null;
  return (
    <Autocomplete<PickOption, false, false, false>
      options={options as PickOption[]}
      value={picked}
      onChange={(_, next) => onChange(next?.id ?? '')}
      getOptionLabel={(o) => o.label}
      getOptionKey={(o) => o.id}
      isOptionEqualToValue={(a, b) => a.id === b.id}
      autoHighlight
      disabled={disabled}
      noOptionsText={noOptionsText}
      fullWidth
      renderInput={(params) => (
        <TextField
          {...params}
          placeholder={placeholder}
          helperText={helperText}
          error={error}
          slotProps={{
            htmlInput: { ...params.inputProps, 'aria-label': name, ...(dataAttr ? { [dataAttr]: true } : {}) },
          }}
        />
      )}
    />
  );
}
