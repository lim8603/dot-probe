import { alpha, type Theme } from '@mui/material/styles';

/**
 * A line waiting on a person (a held lock, a payload mismatch): a warning left edge on a light tint,
 * as the map marks a notice, rather than a box drawn inside the popup's own box.
 */
export function popupNotice(theme: Theme) {
  return {
    px: 1.1,
    py: 0.875,
    borderRadius: 1,
    bgcolor: alpha(theme.palette.warning.main, theme.palette.mode === 'dark' ? 0.12 : 0.07),
    boxShadow: `inset 3px 0 0 ${theme.palette.warning.main}`,
  } as const;
}
