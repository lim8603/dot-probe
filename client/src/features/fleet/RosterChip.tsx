import type { ComponentType } from 'react';
import { Box, Tooltip } from '@mui/material';
import type { SvgIconProps } from '@mui/material';

import { fs } from '../../theme/tokens';

/**
 * A small outlined mark beside a robot's name in a list row: a glyph and a word, never colour alone.
 *
 * `warn` is for a state the data itself flags; anything else stays grey, so the row's colours keep
 * meaning only status and alarms.
 */
export default function RosterChip({
  icon: Icon,
  label,
  warn = false,
  title,
  ...data
}: {
  icon: ComponentType<SvgIconProps>;
  label: string;
  warn?: boolean;
  /** Tooltip; the chip itself carries no explanation. */
  title?: string;
} & { [attribute: `data-${string}`]: string | undefined }) {
  const chip = (
    <Box
      component="span"
      {...data}
      sx={{
        flex: 'none',
        display: 'inline-flex',
        alignItems: 'center',
        gap: 0.375,
        px: 0.625,
        height: 17,
        borderRadius: 0.75,
        fontSize: fs.badge,
        fontWeight: 700,
        whiteSpace: 'nowrap',
        color: warn ? 'warning.dark' : 'text.secondary',
        border: '1px solid',
        borderColor: warn ? 'warning.dark' : 'divider',
      }}
    >
      <Icon sx={{ fontSize: 11 }} />
      {label}
    </Box>
  );
  return title ? <Tooltip title={title}>{chip}</Tooltip> : chip;
}
