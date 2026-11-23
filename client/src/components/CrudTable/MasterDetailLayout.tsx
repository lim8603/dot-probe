import { createElement, type ReactNode } from 'react';
import { Box, Paper } from '@mui/material';
import { useLocation } from 'react-router-dom';
import { navIconFor } from '../layout/navConfig';

import EmptyState from '../EmptyState';

/** Fixed width of the left list. */
const LIST_WIDTH = 452;
/** Fixed width of the third column (the equipment property card); the middle column shrinks instead. */
const ASIDE_WIDTH = 440;

export interface MasterDetailLayoutProps {
  /** Left list (the reference tier). */
  list: ReactNode;
  /** Right detail. Pass `null` when nothing is selected and `placeholder` shows instead. */
  detail: ReactNode | null;
  placeholder: { title: string; description?: string };
  /**
   * Optional third column: a card next to the detail. Properties of an instance with many ports
   * need a wide column of their own. Putting it inside the detail would double the border.
   */
  aside?: ReactNode | null;
}

/**
 * Two-column master-detail layout.
 *
 * List and detail sit **side by side**. Stacking the detail under the list moves the eye far
 * down on every selection and makes the list a scroll back up; this pattern exists for scanning
 * references while checking instances, so that round trip would cost every time.
 *
 * Narrow screens (<md) stack vertically: if 452 + 430 px does not fit, neither column is
 * readable.
 *
 * With no selection the right side is never left blank; blank space cannot be told from "broken".
 */
export default function MasterDetailLayout({
  list,
  detail,
  placeholder,
  aside,
}: MasterDetailLayoutProps) {
  // The no-selection slot shows the screen's menu glyph (a static component from the barrel, not
  // rebuilt per render).
  const navIcon = navIconFor(useLocation().pathname);
  return (
    <Box
      sx={{
        display: 'flex',
        flexDirection: { xs: 'column', md: 'row' },
        gap: 2,
        alignItems: 'stretch',
        height: { md: '100%' },
        minHeight: 0,
      }}
    >
      <Paper
        variant="outlined"
        sx={{
          width: { xs: '100%', md: LIST_WIDTH },
          flex: { xs: '0 0 auto', md: '0 0 auto' },
          display: 'flex',
          flexDirection: 'column',
          minHeight: { xs: 0, md: 420 },
          overflow: 'hidden',
        }}
      >
        {list}
      </Paper>
      <Paper
        variant="outlined"
        sx={{
          flex: 1,
          // With a third column the middle shrinks; list and properties keep fixed widths.
          minWidth: { md: aside ? 280 : 430 },
          display: 'flex',
          flexDirection: 'column',
          minHeight: 420,
          overflow: 'hidden',
        }}
      >
        {detail ?? <EmptyState variant="select" title={placeholder.title} description={placeholder.description} icon={navIcon && createElement(navIcon)} />}
      </Paper>
      {aside && (
        <Paper
          variant="outlined"
          data-testid="master-detail-aside"
          sx={{
            width: { xs: '100%', md: ASIDE_WIDTH },
            flex: '0 0 auto',
            display: 'flex',
            flexDirection: 'column',
            minHeight: 420,
            overflow: 'hidden',
          }}
        >
          {aside}
        </Paper>
      )}
    </Box>
  );
}
