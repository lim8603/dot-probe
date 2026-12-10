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
 */
export const PICK_CHEVRON_LEFT_SX = {
  '& .MuiAutocomplete-inputRoot': { pl: '36px !important', pr: '10px !important' },
  '& .MuiAutocomplete-input': { textAlign: 'right' },
  '& .MuiAutocomplete-endAdornment': { left: 6, right: 'auto' },
} as const;
