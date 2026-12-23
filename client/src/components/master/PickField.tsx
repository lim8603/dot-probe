import type { HTMLAttributes, Key, ReactNode } from 'react';
import { Autocomplete, Box, TextField, type SxProps, type Theme } from '@mui/material';
import { useTranslation } from 'react-i18next';

/** One choice of a {@link PickField}: the value sent and the words a person reads and types. */
export interface PickOption {
  id: string;
  label: string;
  /** Faint words after the label (a host, a count, a version), matched by the typing too. */
  hint?: string;
  /** Shown but not pickable, such as the version a solution already runs. */
  disabled?: boolean;
}

/**
 * Picks one value from a list by typing part of its label: a list that grows with the site
 * (organizations, places, payloads, versions, installs) is narrowed as one types rather than
 * scrolled through a menu. Enter takes the first match, unless `freeSolo`. Short fixed sets (kinds, states, units) stay
 * menus.
 *
 * `''` is "nothing picked". With `noneLabel` that empty value is itself a choice with a meaning
 * ("unassigned", "none"), listed first; without it the field is empty until something is picked. A
 * picked value the list no longer holds stays readable as its id instead of the field going blank.
 *
 * `freeSolo` takes whatever is typed as the value, the options being suggestions only: for fields
 * whose contract allows a value outside the list. There the typing always narrows the suggestions,
 * and Enter keeps what was typed; a suggestion is taken with the arrow keys or a click, so a new
 * value is never swapped for a listed one that merely contains it.
 */
export default function PickField({
  value,
  onChange,
  options,
  name,
  label,
  placeholder,
  noOptionsText,
  noneLabel,
  helperText,
  required = false,
  error = false,
  disabled = false,
  freeSolo = false,
  autoFocus = false,
  dataAttr,
  testId,
  sx,
  unlistedLabel,
}: {
  value: string;
  onChange: (id: string) => void;
  options: readonly PickOption[];
  /** What a reader hears the field called; also the floating label unless `label` says otherwise. */
  name: string;
  /** Floating label; omitted where a label is drawn beside the field (a property row, a form label). */
  label?: ReactNode;
  placeholder?: string;
  /** Shown in the open list when nothing matches what was typed; the common words by default. */
  noOptionsText?: string;
  /** The meaning of the empty value, listed as the first choice. */
  noneLabel?: string;
  helperText?: ReactNode;
  required?: boolean;
  error?: boolean;
  disabled?: boolean;
  freeSolo?: boolean;
  autoFocus?: boolean;
  /** A valueless `data-*` attribute on the input, for tests and the album to find the field. */
  dataAttr?: string;
  /** `data-testid` on the field's root. */
  testId?: string;
  sx?: SxProps<Theme>;
  /** The words for a value the list does not hold; its id where none. */
  unlistedLabel?: (id: string) => string;
}) {
  const { t } = useTranslation('common');
  const none: PickOption | null = noneLabel !== undefined ? { id: '', label: noneLabel } : null;
  const all = none ? [none, ...options] : [...options];
  const listed = value === '' ? none : (all.find((o) => o.id === value) ?? null);
  const picked = listed ?? (value === '' ? null : { id: value, label: unlistedLabel?.(value) ?? value });
  const input = (params: Parameters<NonNullable<Parameters<typeof Autocomplete>[0]['renderInput']>>[0]) => (
    <TextField
      {...params}
      label={label}
      placeholder={placeholder}
      helperText={helperText}
      required={required}
      error={error}
      autoFocus={autoFocus}
      slotProps={{
        ...(label !== undefined && placeholder ? { inputLabel: { shrink: true } } : {}),
        htmlInput: { ...params.inputProps, 'aria-label': name, ...(dataAttr ? { [dataAttr]: true } : {}) },
      }}
    />
  );
  const option = (props: HTMLAttributes<HTMLLIElement> & { key: Key }, o: PickOption) => {
    const { key, ...rest } = props;
    return (
      <Box component="li" key={key} {...rest} sx={{ display: 'flex', gap: 1 }}>
        <Box component="span" sx={{ flex: 1, minWidth: 0, color: o.id === '' && none ? 'text.secondary' : undefined }}>
          {o.label}
        </Box>
        {o.hint && (
          <Box component="span" sx={{ flex: 'none', color: 'text.secondary', fontSize: '0.85em' }}>
            {o.hint}
          </Box>
        )}
      </Box>
    );
  };
  const common = {
    options: all,
    getOptionLabel: (o: PickOption | string) => (typeof o === 'string' ? o : o.label),
    getOptionKey: (o: PickOption | string) => (typeof o === 'string' ? o : o.id),
    getOptionDisabled: (o: PickOption) => Boolean(o.disabled),
    isOptionEqualToValue: (a: PickOption, b: PickOption) => a.id === b.id,
    filterOptions: (list: PickOption[], state: { inputValue: string }) => {
      const wanted = state.inputValue.trim().toLowerCase();
      // A picked value reopens on the whole list. Free text is the value as it is typed, so there
      // the same test would hold on every keystroke and nothing would ever narrow.
      if (!wanted || (!freeSolo && picked && state.inputValue === picked.label)) return list;
      return list.filter((o) => `${o.label} ${o.hint ?? ''}`.toLowerCase().includes(wanted));
    },
    renderOption: option,
    autoHighlight: !freeSolo,
    // Where the empty value is a choice of its own, picking it is how the field is emptied.
    disableClearable: none !== null,
    disabled,
    noOptionsText: noOptionsText ?? t('crud.noMatch'),
    fullWidth: true,
    renderInput: input,
    sx,
    'data-testid': testId,
  };
  if (freeSolo) {
    return (
      <Autocomplete<PickOption, false, boolean, true>
        {...common}
        freeSolo
        // Typed text is not handed over as the picked value: the list would take the text as
        // already chosen and open unfiltered on it.
        value={listed}
        inputValue={value === '' ? '' : (picked?.label ?? value)}
        onInputChange={(_, text, reason) => {
          if (reason === 'input' || reason === 'clear') onChange(text);
        }}
        onChange={(_, next) => onChange(typeof next === 'string' ? next : (next?.id ?? ''))}
      />
    );
  }
  return (
    <Autocomplete<PickOption, false, boolean, false>
      {...common}
      value={picked}
      onChange={(_, next) => onChange(next?.id ?? '')}
    />
  );
}
