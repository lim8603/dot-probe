import type { ReactNode } from 'react';
import { Box, ListItemIcon, ListItemText, MenuItem } from '@mui/material';
import { Check } from './icons';

/**
 * A menu item that turns one setting on or off, drawn with a checkbox's box.
 *
 * The box is a picture, not an input: the item itself is the `menuitemcheckbox` that a reader
 * hears and a keyboard reaches, and an input inside it would be a second control nested in the
 * first. The item is named by its label, so the label says what the box turns on.
 */
export default function CheckMenuItem({
  checked,
  onToggle,
  label,
  dense = false,
  ...data
}: {
  checked: boolean;
  onToggle: () => void;
  label: ReactNode;
  dense?: boolean;
} & Record<`data-${string}`, string>) {
  return (
    <MenuItem dense={dense} role="menuitemcheckbox" aria-checked={checked} onClick={onToggle} {...data}>
      <ListItemIcon sx={{ minWidth: 0, mr: 1.25 }}>
        <Box
          aria-hidden
          sx={{
            width: 18,
            height: 18,
            borderRadius: 0.5,
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            border: '2px solid',
            borderColor: checked ? 'primary.main' : 'text.secondary',
            bgcolor: checked ? 'primary.main' : 'transparent',
            color: 'primary.contrastText',
          }}
        >
          {checked && <Check sx={{ fontSize: 14 }} />}
        </Box>
      </ListItemIcon>
      <ListItemText primary={label} />
    </MenuItem>
  );
}
