import { useEffect, useState } from 'react';
import { Box, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAppSelector } from '../../app/hooks';
import { robotsSelectors } from '../../features/fleet/fleetSlice';

const DOT_COLOR = {
  connected: 'success.main',
  connecting: 'warning.main',
  disconnected: 'text.disabled',
} as const;

/** `15:42 KST` 꼴 — 로컬 시각 + 타임존 약어(#119 로컬시간 우선). */
function clockLabel(now: Date): string {
  const time = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
  const zone = new Intl.DateTimeFormat([], { timeZoneName: 'short' })
    .formatToParts(now)
    .find((p) => p.type === 'timeZoneName')?.value;
  return zone ? `${time} ${zone}` : time;
}

/**
 * 하단 상태바 (ui_spec §2.2, 시안 AppShell §STATUS BAR) — 좌측 = WS 연결 ·
 * 로봇 요약 / 우측 = 수신 지연 · 버전 · 로컬 시각.
 *
 * 알림 건수는 여기 없다 — 앱바 벨 배지가 같은 수를 이미 말한다(중복 제거,
 * 시안 정합 #133 B37). sim_time 은 되감기 바가 담당한다.
 *
 * 로봇 요약·지연은 **연결돼 있을 때만** 쓴다. 관제를 떠나면 소켓은 닫히지만
 * store 의 마지막 스냅샷은 남는다 — 그걸 그대로 띄우면 기준정보 화면 하단이
 * "로봇 2대 온라인"이라고 말하는데 정작 아무 데도 연결돼 있지 않은,
 * #109 에서 이미 한 번 겪은 자기모순이 된다.
 */
/** 상태바 높이 — 상시 메뉴 서랍이 이만큼 비켜선다(`SideNav`). */
export const STATUS_BAR_HEIGHT = 28;

export default function StatusBar() {
  const { t } = useTranslation();
  const connectionStatus = useAppSelector((s) => s.fleet.connectionStatus);
  const latencyMs = useAppSelector((s) => s.fleet.latencyMs);
  const robots = useAppSelector(robotsSelectors.selectAll);
  const live = connectionStatus === 'connected';
  const charging = robots.filter((r) => r.status === 'Charging').length;

  // 분 단위 시계 — 초를 안 그리므로 30초 틱이면 표시가 밀리지 않는다.
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), 30_000);
    return () => clearInterval(id);
  }, []);

  return (
    <Box
      component="footer"
      sx={{
        // 셸 **전폭** 바닥 줄(시안 `AppShell` — 메뉴 아래까지 깐다). 높이는 서랍이 비켜설 자리라 고정.
        flex: 'none',
        height: STATUS_BAR_HEIGHT,
        boxSizing: 'border-box',
        bgcolor: 'background.paper',
        borderTop: 1,
        borderColor: 'divider',
        px: 2.5,
        display: 'flex',
        alignItems: 'center',
        gap: 2.25,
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
      {live && latencyMs !== null && (
        <Typography variant="caption" color="text.secondary" sx={{ fontVariantNumeric: 'tabular-nums' }}>
          {t('status.latency', { ms: latencyMs })}
        </Typography>
      )}
      <Typography variant="caption" color="text.secondary" sx={{ fontVariantNumeric: 'tabular-nums' }}>
        {t('status.build', { version: __APP_VERSION__, clock: clockLabel(now) })}
      </Typography>
    </Box>
  );
}
