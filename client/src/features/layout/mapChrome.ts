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

/**
 * CSS variable the map sets on its popup container: the height a popup can take and still sit whole
 * on the map, clear of its margins and the band at the bottom.
 */
export const MAP_POPUP_MAX_HEIGHT_VAR = '--map-popup-max-height';

/**
 * A card opened on a map object: the popover tier, like a menu.
 *
 * It is never taller than the map. Its head (name, close) and its actions keep their height, and the
 * part between them, wrapped in `mapPopoverScroll`, scrolls: a popup taller than the map would leave
 * its head, and the only way to close it, off the map. On a map too low for even the head and the
 * actions, the middle is gone and the whole card scrolls instead of clipping them.
 */
export const mapPopover = {
  bgcolor: 'background.paper',
  border: 1,
  borderColor: 'divider',
  borderRadius: 1.5,
  boxShadow: shadow['shadow-popover'],
  overflowX: 'hidden',
  overflowY: 'auto',
  display: 'flex',
  flexDirection: 'column',
  maxHeight: `var(${MAP_POPUP_MAX_HEIGHT_VAR}, none)`,
} as const;

/** The part of a map popup that scrolls when the popup is held to the map's height. */
export const mapPopoverScroll = {
  minHeight: 0,
  overflowY: 'auto',
  overscrollBehavior: 'contain',
} as const;
