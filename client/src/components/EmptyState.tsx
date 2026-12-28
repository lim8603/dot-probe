import type { ReactNode } from 'react';
import { Box, Stack, Typography } from '@mui/material';
import BrandMark from './BrandMark';

export interface EmptyStateProps {
  /** One-line title: what is missing. */
  title: string;
  /** What to do next. Without it only the title shows. */
  description?: ReactNode;
  /** Icon in place of the brand mark, only when the context is clear. */
  icon?: ReactNode;
  /** Primary action button or similar. */
  action?: ReactNode;
  /**
   * `page` = the whole screen; `dense` = slim, inside a panel; `panel` = inside a card that
   * **already has a border**. Only `panel` drops the dashed border: a dashed border inside a card
   * border reads as an error box rather than an empty state.
   * `select` = the **no-selection slot** of a master-detail: an icon in a 64 px circle and a
   * one-line title, nothing else.
   * `line` = inside a list that already has its own heading: one faint line of text, no box, no
   * mark (title only).
   */
  variant?: 'page' | 'dense' | 'panel' | 'select' | 'line';
}

/**
 * Empty state: the shared surface shown instead of blank space when there is no data.
 *
 * Right after installation most screens are empty. Blank white space cannot tell "broken" from
 * "nothing added yet", so this puts **brand mark + what is missing + next action** together. The
 * dashed border marks "something goes here"; the mark signals the screen is alive.
 */
export default function EmptyState({
  title,
  description,
  icon,
  action,
  variant = 'page',
}: EmptyStateProps) {
  if (variant === 'select') {
    return (
      <Stack alignItems="center" justifyContent="center" sx={{ flex: 1, height: '100%', p: 5, textAlign: 'center' }}>
        <Box
          sx={{
            width: 64,
            height: 64,
            mb: 1.75,
            borderRadius: '50%',
            bgcolor: 'probe.bgSubtle',
            color: 'text.secondary',
            display: 'flex',
            alignItems: 'center',
            justifyContent: 'center',
            '& .MuiSvgIcon-root': { fontSize: 28 },
          }}
        >
          {icon ?? <BrandMark size={28} />}
        </Box>
        <Typography variant="h5" component="h3" color="text.secondary">
          {title}
        </Typography>
      </Stack>
    );
  }
  if (variant === 'line') {
    return (
      <Typography variant="body2" color="text.secondary" sx={{ px: 2, py: 2.5, textAlign: 'center' }}>
        {title}
      </Typography>
    );
  }
  const dense = variant === 'dense';
  const bordered = variant !== 'panel';
  return (
    <Stack
      alignItems="center"
      justifyContent="center"
      spacing={dense ? 1 : 1.5}
      sx={{
        textAlign: 'center',
        px: dense ? 2 : 5,
        py: dense ? 3 : 8,
        minHeight: dense ? 140 : 320,
        height: '100%',
        ...(bordered && { border: '1px dashed', borderColor: 'divider', borderRadius: 2.5 }),
        color: 'text.secondary',
      }}
    >
      <Box
        sx={{
          width: dense ? 44 : 64,
          height: dense ? 44 : 64,
          borderRadius: '50%',
          bgcolor: 'action.hover',
          display: 'flex',
          alignItems: 'center',
          justifyContent: 'center',
          mb: dense ? 0.5 : 1,
        }}
      >
        {icon ?? <BrandMark size={dense ? 22 : 30} />}
      </Box>
      <Typography variant={dense ? 'body2' : 'h6'} sx={{ fontWeight: 600 }}>
        {title}
      </Typography>
      {description && (
        <Typography variant="body2" color="probe.textFaint" sx={{ maxWidth: 360, lineHeight: 1.7 }}>
          {description}
        </Typography>
      )}
      {action && <Box sx={{ pt: dense ? 0.5 : 1 }}>{action}</Box>}
    </Stack>
  );
}
