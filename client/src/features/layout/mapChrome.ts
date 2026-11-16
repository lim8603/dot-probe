/**
 * What floats on a map draws from these three, so the toolbar, minimap, notices and popups read as
 * one set rather than each with its own corner, edge and shadow.
 */
import type { Theme } from '@mui/material';

import { shadow } from '../../theme/tokens';

/** Gap between the map's edge and anything floating on it (px). */
export const MAP_INSET = 12;

/** A control that stays on the map: toolbar, minimap, a notice. */
export const mapSurface = {
  bgcolor: 'background.paper',
  border: 1,
  borderColor: 'divider',
  borderRadius: 2,
  boxShadow: 2,
} as const;

/**
 * A notice on the map: the map surface with its meaning as a coloured left edge, as the KPI strip
 * marks an alarm. The word in the notice carries the meaning; the colour only assists.
 */
export function mapNotice(colorOf: (theme: Theme) => string) {
  return {
    ...mapSurface,
    boxShadow: (theme: Theme) => `inset 3px 0 0 ${colorOf(theme)}, ${theme.shadows[2]}`,
  } as const;
}

/** A card opened on a map object: the popover tier, like a menu. */
export const mapPopover = {
  bgcolor: 'background.paper',
  border: 1,
  borderColor: 'divider',
  borderRadius: 1.5,
  boxShadow: shadow['shadow-popover'],
  overflow: 'hidden',
} as const;
