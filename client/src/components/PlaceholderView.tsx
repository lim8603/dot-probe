import { Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

/** common:nav.* 제목 키 (미구현 뷰 자리표시자용 — ia_map §3 IA 노드). */
type NavTitleKey = `nav.${
  | 'fleet'
  | 'rules'
  | 'analysis'
  | 'solutions'
  | 'compare'
  | 'promote'
  | 'deploy'
  | 'organizations'
  | 'users'
  | 'backgrounds'
  | 'robots'
  | 'equipments'
  | 'payloads'
  | 'workInstructions'
  | 'jobTemplates'
  | 'swPackages'
  | 'settings'
  | 'driving'}`;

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
