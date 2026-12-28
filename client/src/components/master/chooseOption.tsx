import { Box, MenuItem } from '@mui/material';

/**
 * Select props that show the empty option's text while nothing is chosen, with the label held above
 * the field so the two do not overlap.
 */
export const CHOOSE_SELECT_SLOT_PROPS = { select: { displayEmpty: true }, inputLabel: { shrink: true } } as const;

/**
 * The empty option of a required select in an add form: nothing is chosen for the user, so the
 * field starts on this faint "choose" line and it cannot be picked back. Render it as a direct
 * child of the select, before the real options.
 */
export function chooseOption(text: string) {
  return (
    <MenuItem value="" disabled>
      <Box component="span" sx={{ color: 'probe.textFaint' }}>
        {text}
      </Box>
    </MenuItem>
  );
}
