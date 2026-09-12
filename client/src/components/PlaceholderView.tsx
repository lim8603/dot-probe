import { Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import type { NavKey } from './layout/navConfig';

/**
 * common:nav.* 제목 키 (미구현 뷰 자리표시자용) — SideNav 의 NavKey 에서 파생해
 * 두 목록이 드리프트하지 않게 한다. 솔루션 계열은 메뉴 낱말과 화면 이름이 달라
 * `nav.page.<key>`(Breadcrumb 의 PAGE_TITLED 와 같은 넷)를 쓴다 — 제목 = 브레드크럼 마지막 칸(D7).
 */
type NavTitleKey =
  | `nav.${NavKey | 'settings' | 'driving'}`
  | `nav.page.${'solutions' | 'compare' | 'promote' | 'deploy'}`
  | `nav.section.${'operations' | 'solutions' | 'simulation' | 'master'}`;

interface PlaceholderViewProps {
  titleKey: NavTitleKey;
}

/** 미구현 뷰용 자리표시자 — 라우트 골격을 채운다(후속 슬라이스에서 실제 뷰로 교체). */
export default function PlaceholderView({ titleKey }: PlaceholderViewProps) {
  const { t } = useTranslation();
  return (
    <Box sx={{ p: 4 }}>
      <Typography variant="h5" gutterBottom>
        {t(titleKey)}
      </Typography>
      <Typography color="text.secondary">{t('placeholder.comingSoon')}</Typography>
    </Box>
  );
}
