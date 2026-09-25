import { Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useLocation } from 'react-router-dom';
import { NAV_SECTIONS, type NavKey } from './navConfig';
import { fs } from '../../theme/tokens';

/**
 * Entries whose menu word differs from the screen name; their last segment is `nav.page.<key>`. The
 * solution section menu says "Manage / Compare / Deploy" while the screens are "Solution management /
 * Solution comparison / Solution deployment".
 */
const PAGE_TITLED = ['solutions', 'compare', 'deploy'] as const;
type PageTitled = (typeof PAGE_TITLED)[number];
const hasPageTitle = (key: NavKey): key is PageTitled =>
  (PAGE_TITLED as readonly string[]).includes(key);

/**
 * Breadcrumb: two segments, `<section> / <current screen>`.
 *
 * The last segment is the **screen name** and equals the page title: entries whose menu word is a
 * short word inside the section use `nav.page.<key>`. When the screen name equals the section word
 * only one segment shows.
 *
 * Path segments are never listed raw: to an operator `/master/sw-packages` is "Master data /
 * Software", not "master / sw-packages". Labels come from `NAV_SECTIONS`, the same source as the
 * SideNav, so they cannot disagree with the menu names.
 *
 * Sub-screens (such as solution detail) do not register their own names yet, so the breadcrumb
 * stops at the owning entry; better than inventing a wrong name.
 */
export default function Breadcrumb() {
  const { t } = useTranslation();
  const { pathname } = useLocation();

  const match = NAV_SECTIONS.flatMap((section) =>
    section.items.map((item) => ({ section, item })),
  )
    .filter(({ item }) => pathname === item.path || pathname.startsWith(`${item.path}/`))
    .sort((a, b) => b.item.path.length - a.item.path.length)[0];

  const sectionLabel = match ? t(`nav.section.${match.section.key}`) : '';
  const pageLabel = match
    ? hasPageTitle(match.item.key)
      ? t(`nav.page.${match.item.key}`)
      : t(`nav.${match.item.key}`)
    : '';
  const parts = !match ? [] : pageLabel === sectionLabel ? [sectionLabel] : [sectionLabel, pageLabel];

  return (
    <Box
      aria-label={t('nav.breadcrumb')}
      sx={{
        display: 'flex',
        alignItems: 'center',
        gap: 1,
        height: 44,
        px: 3.5,
        flex: 'none',
      }}
    >
      {parts.map((label, index) => (
        <Box key={label} sx={{ display: 'flex', alignItems: 'center', gap: 1 }}>
          {index > 0 && (
            <Typography component="span" sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>
              /
            </Typography>
          )}
          <Typography
            component="span"
            sx={{
              fontSize: fs.body,
              fontWeight: index === parts.length - 1 ? 600 : 400,
              color: index === parts.length - 1 ? 'text.primary' : 'text.secondary',
            }}
          >
            {label}
          </Typography>
        </Box>
      ))}
    </Box>
  );
}
