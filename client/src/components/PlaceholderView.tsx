import { Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import type { NavKey } from './layout/navConfig';

/**
 * common:nav.* 제목 키 (미구현 뷰 자리표시자용) — SideNav 의 NavKey 에서 파생해
 * 두 목록이 드리프트하지 않게 한다. 섹션 라벨 키는 페이지 제목으로 쓰는 경우
 * (`/solutions` = "솔루션")를 위해 허용.
 */
type NavTitleKey =
  | `nav.${NavKey | 'settings' | 'driving'}`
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
