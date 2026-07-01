import { Box, Typography } from '@mui/material';
import { useAppSelector } from '../../app/hooks';

/**
 * 하단 상태바 (ui_spec §2.2, 축약) — 앱 레벨 상태 표시.
 * 뷰별 실시간 상태(WS 연결 등)는 각 뷰가 자체 표시한다.
 */
export default function StatusBar() {
  const alerts = useAppSelector((s) => s.ui.notifications.length);
  return (
    <Box
      component="footer"
      sx={{
        borderTop: 1,
        borderColor: 'divider',
        px: 2,
        py: 0.5,
        display: 'flex',
        alignItems: 'center',
        gap: 2,
      }}
    >
      <Typography variant="caption" color="text.secondary">
        Probe
      </Typography>
      <Box sx={{ flexGrow: 1 }} />
      <Typography variant="caption" color="text.secondary">
        alerts: {alerts}
      </Typography>
    </Box>
  );
}
