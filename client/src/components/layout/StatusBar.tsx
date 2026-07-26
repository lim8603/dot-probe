import { Box, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAppSelector } from '../../app/hooks';
import { robotsSelectors } from '../../features/fleet/fleetSlice';

const DOT_COLOR = {
  connected: 'success.main',
  connecting: 'warning.main',
  disconnected: 'text.disabled',
} as const;

/**
 * 하단 상태바 (ui_spec §2.2) — WS 연결 상태 · 로봇 요약 · sim_time · 미확인 알림.
 *
 * 로봇 요약과 sim_time 은 **연결돼 있을 때만** 쓴다. 관제를 떠나면 소켓은 닫히지만
 * store 의 마지막 스냅샷은 남는다 — 그걸 그대로 띄우면 기준정보 화면 하단이
 * "로봇 2대 온라인"이라고 말하는데 정작 아무 데도 연결돼 있지 않은,
 * #109 에서 이미 한 번 겪은 자기모순이 된다.
 */
export default function StatusBar() {
  const { t } = useTranslation();
  const alerts = useAppSelector((s) => s.ui.notifications.length);
  const connectionStatus = useAppSelector((s) => s.fleet.connectionStatus);
  const simTimeMs = useAppSelector((s) => s.fleet.simTimeMs);
  const robots = useAppSelector(robotsSelectors.selectAll);
  const live = connectionStatus === 'connected';
  const charging = robots.filter((r) => r.status === 'Charging').length;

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
      <Stack direction="row" alignItems="center" spacing={0.75}>
        <Box
          sx={{ width: 7, height: 7, borderRadius: '50%', bgcolor: DOT_COLOR[connectionStatus] }}
        />
        <Typography variant="caption" color={live ? 'success.main' : 'text.secondary'} fontWeight={600}>
          {t(`connection.${connectionStatus}`)}
        </Typography>
      </Stack>
      {live && (
        <Typography variant="caption" color="text.secondary">
          {t('status.robots', { online: robots.length, charging })}
        </Typography>
      )}
      <Box sx={{ flexGrow: 1 }} />
      {live && simTimeMs !== null && (
        <Typography variant="caption" color="text.secondary" sx={{ fontVariantNumeric: 'tabular-nums' }}>
          sim_time {(simTimeMs / 1000).toFixed(1)}s
        </Typography>
      )}
      <Typography variant="caption" color="text.secondary">
        {t('status.alerts', { count: alerts })}
      </Typography>
    </Box>
  );
}
