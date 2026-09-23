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
