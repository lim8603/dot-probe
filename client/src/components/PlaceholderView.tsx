import { createElement } from 'react';
import { Box, Chip } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useLocation } from 'react-router-dom';
import EmptyState from './EmptyState';
import { navIconFor, type NavKey } from './layout/navConfig';
import { fs } from '../theme/tokens';

/**
 * common:nav.* 제목 키 (미구현 뷰 자리표시자용) — SideNav 의 NavKey 에서 파생해
 * 두 목록이 드리프트하지 않게 한다. 솔루션 계열은 메뉴 낱말과 화면 이름이 달라
 * `nav.page.<key>`(Breadcrumb 의 PAGE_TITLED 와 같은 넷)를 쓴다 — 제목 = 브레드크럼 마지막 칸(D7).
 */
type NavTitleKey =
  | `nav.${NavKey | 'settings' | 'driving'}`
  | `nav.page.${'solutions' | 'compare' | 'deploy'}`
  | `nav.section.${'operations' | 'solutions' | 'simulation' | 'master'}`;

interface PlaceholderViewProps {
  titleKey: NavTitleKey;
}

/** 미구현 뷰 자리 — 빈 상태 판(그 메뉴의 글리프 · 제목 · 「준비 중」 칩). 설명 문장은 두지 않는다. */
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
