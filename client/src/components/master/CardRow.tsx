import { type ReactNode } from 'react';
import { Box, Stack, Typography } from '@mui/material';
import { fs } from '../../theme/tokens';

/**
 * One property card row: fixed-width label on the left, values right-aligned on one vertical
 * line. Equipment property cards (96) and layout editor cards (84) share it; only the width
 * is a prop so the layout does not fork.
 */
export function CardRow({
  label,
  labelWidth = 96,
  children,
  testId,
}: {
  label: ReactNode;
  labelWidth?: number;
  children: ReactNode;
  testId?: string;
}) {
  return (
    <Stack direction="row" alignItems="center" spacing={1.5} sx={{ minHeight: 36 }} data-testid={testId}>
      <Typography component="div" sx={{ width: labelWidth, flex: 'none', fontSize: fs.label, color: 'text.secondary' }}>
        {label}
      </Typography>
      <Box sx={{ flex: 1, minWidth: 0, display: 'flex', alignItems: 'center', justifyContent: 'flex-end', textAlign: 'right' }}>
        {children}
      </Box>
    </Stack>
  );
}

/** Read-only value in the secondary text color. */
export function CardValue({ children, dim = true }: { children: ReactNode; dim?: boolean }) {
  return (
    <Typography variant="body2" noWrap color={dim ? 'text.secondary' : 'text.primary'} sx={{ minWidth: 0 }}>
      {children}
    </Typography>
  );
}
