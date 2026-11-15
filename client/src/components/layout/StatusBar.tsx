import { useEffect, useState } from 'react';
import { Box, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useLocation } from 'react-router-dom';
import { useAppSelector } from '../../app/hooks';
import { robotsSelectors } from '../../features/fleet/fleetSlice';

const DOT_COLOR = {
  connected: 'success.main',
  connecting: 'warning.main',
  disconnected: 'text.disabled',
} as const;

/** Formats `15:42 KST`: local time plus the time zone abbreviation. */
function clockLabel(now: Date): string {
  const time = now.toLocaleTimeString([], { hour: '2-digit', minute: '2-digit', hour12: false });
  const zone = new Intl.DateTimeFormat([], { timeZoneName: 'short' })
    .formatToParts(now)
    .find((p) => p.type === 'timeZoneName')?.value;
  return zone ? `${time} ${zone}` : time;
}

/** Status bar height; the permanent menu drawer leaves this much room (`SideNav`). */
export const STATUS_BAR_HEIGHT = 28;

/**
 * Bottom status bar: WS connection and robot summary on the left; receive latency, version and
 * local time on the right.
 *
 * No alarm count here: the app bar bell badge already shows the same number. sim_time belongs to
 * the rewind bar.
 *
 * Robot summary and latency show **only while connected**. Leaving the fleet screen closes the
 * socket but the store keeps its last snapshot; showing it would have a master data screen say
 * "2 robots online" while nothing is connected.
 *
 * The connection itself shows only on the fleet screen. Elsewhere the socket is closed on purpose,
 * and "fleet server disconnected" there read as an outage of a server that was up.
 */
export default function StatusBar() {
  const { t } = useTranslation();
  const onFleet = useLocation().pathname.startsWith('/fleet');
  const connectionStatus = useAppSelector((s) => s.fleet.connectionStatus);
  const latencyMs = useAppSelector((s) => s.fleet.latencyMs);
  const robots = useAppSelector(robotsSelectors.selectAll);
  const live = connectionStatus === 'connected';
  const charging = robots.filter((r) => r.status === 'Charging').length;

  // Minute clock: seconds are not drawn, so a 30-second tick never lags the display.
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = setInterval(() => setNow(new Date()), 30_000);
    return () => clearInterval(id);
  }, []);

  return (
    <Box
      component="footer"
      sx={{
        // The **full-width** bottom line of the shell, under the menu too. Fixed height, because the drawer
        // leaves room for it.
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
      {onFleet && (
        <Stack direction="row" alignItems="center" spacing={0.75} data-testid="status-connection">
          <Box
            sx={{ width: 7, height: 7, borderRadius: '50%', bgcolor: DOT_COLOR[connectionStatus] }}
          />
          <Typography variant="caption" color={live ? 'success.main' : 'text.secondary'} fontWeight={600}>
            {t(`connection.${connectionStatus}`)}
          </Typography>
        </Stack>
      )}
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
