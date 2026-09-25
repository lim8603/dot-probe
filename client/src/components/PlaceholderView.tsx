import { createElement } from 'react';
import { Box, Chip } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useLocation } from 'react-router-dom';
import EmptyState from './EmptyState';
import { navIconFor, type NavKey } from './layout/navConfig';
import { fs } from '../theme/tokens';

/**
 * `common:nav.*` title keys for placeholder views, derived from the SideNav `NavKey` so the two
 * lists cannot drift. The solution entries use `nav.page.<key>` (the same set as Breadcrumb's
 * `PAGE_TITLED`) because their menu word differs from the screen name; the title equals the last
 * breadcrumb segment.
 */
type NavTitleKey =
  | `nav.${NavKey | 'settings' | 'driving'}`
  | `nav.page.${'solutions' | 'compare' | 'deploy'}`
  | `nav.section.${'operations' | 'solutions' | 'simulation' | 'master'}`;

interface PlaceholderViewProps {
  titleKey: NavTitleKey;
}

/**
 * Placeholder for a view not built yet: an empty-state panel with the menu glyph, the title and
 * a "coming soon" chip. No description sentence.
 */
export default function PlaceholderView({ titleKey }: PlaceholderViewProps) {
  const { t } = useTranslation();
  const { pathname } = useLocation();
  const glyph = navIconFor(pathname);
  return (
    <Box
      component="section"
      aria-label={t(titleKey)}
      sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box', display: 'flex', flexDirection: 'column' }}
    >
      <EmptyState
        title={t(titleKey)}
        icon={glyph && createElement(glyph, { sx: { fontSize: 30, color: 'text.secondary' } })}
        action={
          <Chip
            data-testid="placeholder-coming-soon"
            label={t('placeholder.comingSoon')}
            variant="outlined"
            sx={{ height: 22, fontSize: fs.tag }}
          />
        }
      />
    </Box>
  );
}
