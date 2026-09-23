import { useMemo, useState } from 'react';
import { Box, Chip, Drawer, IconButton, Stack, Toolbar, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { Close, HelpOutline } from '../icons';
import { markNoticesSeen, readSeenNotices } from './pageGuideSeen';
import { fs } from '../../theme/tokens';

/** 안내를 가진 페이지 — 로케일 `guide.pages.<key>` 와 1:1. */
export type GuidePage =
  | 'organizations'
  | 'users'
  | 'backgrounds'
  | 'robots'
  | 'equipments'
  | 'protocols'
  | 'payloads'
  | 'workInstructions'
  | 'jobTemplates'
  | 'software'
  | 'solutions'
  | 'layoutEditor'
  | 'settings';

interface GuideSection {
  title: string;
  body: string;
}
interface GuideNotice extends GuideSection {
  id: string;
}

export const PAGE_GUIDE_WIDTH = 380;

/**
 * 페이지 안내 「?」 + 우측 드로어 (디자인 2차 A · 판단 C · icon-map §12 `help`).
 *
 * 각 페이지 머리 **같은 자리**(제목 오른쪽)의 아이콘 버튼 하나가 리드미 · 공지를 담은
 * 드로어(380px)를 연다. 본문에 흩어져 있던 설명 캡션은 전부 이 안으로 옮겼고, 본문에는
 * 「지금 이 순간의 사유」(잠긴 버튼의 이유 · 미배치 행의 안내)만 남는다. 못 본 공지가
 * 있으면 「?」에 점이 붙고, 드로어를 열면 그 공지가 맨 위 절로 선다.
 */
export default function PageGuide({ page }: { page: GuidePage }) {
  const { t } = useTranslation('solution');
  // 로케일은 절을 슬러그 키 객체로 든다(배열이면 i18next 키 타입이 폭발한다 — TS2589).
  // 객체 순서가 곧 절 순서다.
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
            // 못 본 공지 — 아이콘이 아니라 7px 원이다(icon-map §12).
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
        {/* 앱 바가 드로어보다 위(z-index)라 그 높이만큼 비운다 — MUI 「clipped drawer」 관용구. */}
        <Toolbar />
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
