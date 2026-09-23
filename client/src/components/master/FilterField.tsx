import type { ReactNode } from 'react';
import { InputAdornment, TextField } from '@mui/material';
import { Search as SearchIcon } from '../icons';

/**
 * List toolbar filters without floating labels, so they fit one line in the 452px list.
 * The axis name is carried by the "All ..." option text and `aria-label`.
 */

interface SearchFieldProps {
  placeholder: string;
  defaultValue?: string;
  onChange: (value: string) => void;
}

/** Search field with a leading magnifier; the placeholder names it. */
export function SearchField({ placeholder, defaultValue, onChange }: SearchFieldProps) {
  return (
    <TextField
      placeholder={placeholder}
      defaultValue={defaultValue}
      onChange={(e) => onChange(e.target.value.trim())}
      sx={{ flex: '1 1 140px', minWidth: 100 }}
      slotProps={{
        htmlInput: { 'aria-label': placeholder },
        input: {
          startAdornment: (
            <InputAdornment position="start" sx={{ color: 'probe.textFaint' }}>
              <SearchIcon sx={{ fontSize: 16 }} />
            </InputAdornment>
          ),
        },
      }}
    />
  );
}

interface FilterSelectProps {
  /** Axis name, used only as `aria-label`. */
  label: string;
  value: string;
  onChange: (value: string) => void;
  /** The first option is "All ..." (value `''`), which names the axis. */
  children: ReactNode;
}

/** Filter select without a label; the chosen value ("All organizations" and so on) is the display. Long text is ellipsized. */
export function FilterSelect({ label, value, onChange, children }: FilterSelectProps) {
  return (
    <TextField
      select
      value={value}
      onChange={(e) => onChange(e.target.value)}
      sx={{ flex: '0 1 auto', minWidth: 88, maxWidth: 200 }}
      slotProps={{ select: { displayEmpty: true, inputProps: { 'aria-label': label } } }}
    >
      {children}
    </TextField>
  );
}
