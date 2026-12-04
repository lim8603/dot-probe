import { useMemo, useState } from 'react';
import { Box, Chip, Drawer, IconButton, Stack, Toolbar, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Close, HelpOutline } from '../icons';
import { markNoticesSeen, readSeenNotices } from './pageGuideSeen';
import { fs } from '../../theme/tokens';

/** Pages that have a guide, 1:1 with the locale `guide.pages.<key>`. */
export type GuidePage =
  | 'organizations'
  | 'users'
  | 'backgrounds'
  | 'robots'
  | 'equipments'
  | 'protocols'
  | 'payloads'
  | 'payloadTags'
  | 'workInstructions'
  | 'jobTemplates'
  | 'software'
  | 'solutions'
  | 'layoutEditor'
  | 'settings'
  | 'fleetPairs';

interface GuideSection {
  title: string;
  body: string;
}
interface GuideNotice extends GuideSection {
  id: string;
}

export const PAGE_GUIDE_WIDTH = 380;

/**
 * Page guide "?" and its right-hand drawer.
 *
 * One icon button in **the same place** on every page header (right of the title) opens a 380px
 * drawer holding the readme and notices. Explanatory captions scattered through page bodies all
 * moved in here; the body keeps only reasons about this moment (why a button is locked, what an
 * unplaced row needs). Unread notices put a dot on the "?", and opening the drawer shows them as
 * the top sections.
 */
export default function PageGuide({ page }: { page: GuidePage }) {
  const { t } = useTranslation('solution');
  // The locale holds sections as an object keyed by slug (an array blows up the i18next key types,
  // TS2589). Object order is section order.
  const sections = useMemo(
    () =>
      Object.values(
        t(`guide.pages.${page}.sections`, { returnObjects: true }) as Record<string, GuideSection>,
      ),
    [t, page],
  );
  const notices = useMemo(
    () =>
      Object.entries(
        t(`guide.pages.${page}.notices`, { returnObjects: true }) as Record<string, GuideSection>,
      ).map(([id, notice]): GuideNotice => ({ id, ...notice })),
    [t, page],
  );
  const [open, setOpen] = useState(false);
  const [seen, setSeen] = useState(() => readSeenNotices(page));
  const unread = useMemo(() => notices.some((n) => !seen.includes(n.id)), [notices, seen]);

  const openGuide = () => {
    setOpen(true);
    if (unread) setSeen(markNoticesSeen(page, notices.map((n) => n.id)));
  };

  return (
    <>
      <Tooltip title={t('guide.open')}>
        <IconButton
          aria-label={t('guide.open')}
          onClick={openGuide}
          sx={{ position: 'relative', border: 1, borderColor: 'divider', width: 26, height: 26 }}
        >
          <HelpOutline sx={{ fontSize: 16 }} />
          {unread && (
            // Unread notices: a 7px circle, not an icon.
            <Box
              data-testid="page-guide-unread"
              aria-label={t('guide.unread')}
              sx={{
                position: 'absolute',
                top: -1,
                right: -1,
                width: 7,
                height: 7,
                borderRadius: '50%',
                bgcolor: 'primary.main',
                border: 1.5,
                borderColor: 'background.paper',
              }}
            />
          )}
        </IconButton>
      </Tooltip>
      <Drawer
        anchor="right"
        open={open}
        onClose={() => setOpen(false)}
        sx={{ '& .MuiDrawer-paper': { width: PAGE_GUIDE_WIDTH, maxWidth: '86vw' } }}
        slotProps={{ paper: { 'data-testid': 'page-guide-drawer' } as never }}
      >
        {/*
         * The app bar sits above the drawer (z-index), so leave its height empty: the MUI "clipped
         * drawer" idiom.
         */}
        <Toolbar variant="dense" />
        <Stack
          direction="row"
          alignItems="center"
          justifyContent="space-between"
          sx={{ px: 2, py: 1.5, borderBottom: 1, borderColor: 'divider' }}
        >
          <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 700 }}>{t('guide.title')}</Typography>
          <IconButton aria-label={t('guide.close')} onClick={() => setOpen(false)}>
            <Close fontSize="small" />
          </IconButton>
        </Stack>
        <Stack spacing={2} sx={{ p: 2, overflowY: 'auto' }} data-testid="page-guide-body">
          {notices.map((notice) => (
            <Box key={notice.id}>
              <Stack direction="row" spacing={1} alignItems="center" sx={{ mb: 0.5 }}>
                <Typography sx={{ fontSize: fs.label, fontWeight: 700 }}>{notice.title}</Typography>
                <Chip color="primary" label={t('guide.notice')} sx={{ height: 18, fontSize: fs.badge }} />
              </Stack>
              <Typography sx={{ fontSize: fs.body, color: 'text.secondary', lineHeight: 1.7 }}>
                {notice.body}
              </Typography>
            </Box>
          ))}
          {sections.map((section) => (
            <Box key={section.title}>
              <Typography sx={{ fontSize: fs.label, fontWeight: 700, mb: 0.5 }}>{section.title}</Typography>
              <Typography sx={{ fontSize: fs.body, color: 'text.secondary', lineHeight: 1.7 }}>
                {section.body}
              </Typography>
            </Box>
          ))}
        </Stack>
      </Drawer>
    </>
  );
}
