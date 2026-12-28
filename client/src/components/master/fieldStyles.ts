/** Input styles for property rows. They pair with `CardRow` but constants cannot live in a component file (fast refresh). */
/** Right-aligns the input text; spread into `TextField slotProps`. */
export const RIGHT_INPUT = { htmlInput: { sx: { textAlign: 'right' } } } as const;

/**
 * Select with the chevron on the left and text on the right, so inputs, selects and read
 * values end on one vertical line. Spread into the `sx` of `TextField select`.
 */
export const COMBO_CHEVRON_LEFT_SX = {
  '& .MuiSelect-select': { textAlign: 'right', pl: 4, pr: '14px !important' },
  '& .MuiSelect-icon': { left: 7, right: 'auto' },
} as const;

/**
 * A pick field inside a property row: the value's right edge on the row's value line and the
 * popup mark on the left, as the row's other combos (convention 36).
 *
 * The marks are moved by `right` as much as by `left`: the outlined field sets their `right` with a
 * stronger selector, and a mark box holding both stretches across the whole field, an invisible
 * cover that takes every click meant for the text. The padding grows with the clear button, so it
 * does not sit over the start of a long value.
 */
export const PICK_CHEVRON_LEFT_SX = {
  '& .MuiAutocomplete-inputRoot': { pl: '36px !important', pr: '10px !important' },
  '&.MuiAutocomplete-hasClearIcon .MuiAutocomplete-inputRoot': { pl: '64px !important' },
  '& .MuiAutocomplete-input': { textAlign: 'right' },
  '& .MuiAutocomplete-endAdornment': { left: 6, right: 'auto !important' },
} as const;
