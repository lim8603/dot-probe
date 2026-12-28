import type { KeyboardEventHandler, ReactNode } from 'react';
import { InputAdornment, TextField } from '@mui/material';
import { Search as SearchIcon } from '../icons';

/**
 * List toolbar filters without floating labels, so they fit one line in the 452px list.
 * The axis name is carried by the "All ..." option text and `aria-label`.
 */

interface SearchFieldProps {
  placeholder: string;
  defaultValue?: string;
  /** Makes the field controlled, for a caller that clears it itself. */
  value?: string;
  onChange: (value: string) => void;
  onKeyDown?: KeyboardEventHandler;
  /** Takes its own line above a list rather than a share of a toolbar. */
  block?: boolean;
  disabled?: boolean;
}

/** Search field with a leading magnifier; the placeholder names it. */
export function SearchField({ placeholder, defaultValue, value, onChange, onKeyDown, block, disabled }: SearchFieldProps) {
  return (
    <TextField
      placeholder={placeholder}
      defaultValue={defaultValue}
      value={value}
      onChange={(e) => onChange(e.target.value.trim())}
      onKeyDown={onKeyDown}
      disabled={disabled}
      sx={block ? { flex: 'none', width: '100%' } : { flex: '1 1 140px', minWidth: 100 }}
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
  disabled?: boolean;
}

/** Filter select without a label; the chosen value ("All organizations" and so on) is the display. Long text is ellipsized. */
export function FilterSelect({ label, value, onChange, children, disabled }: FilterSelectProps) {
  return (
    <TextField
      select
      disabled={disabled}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      sx={{ flex: '0 1 auto', minWidth: 88, maxWidth: 200 }}
      slotProps={{ select: { displayEmpty: true, inputProps: { 'aria-label': label } } }}
    >
      {children}
    </TextField>
  );
}
