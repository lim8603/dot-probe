import { useEffect, useState } from 'react';
import { Box, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { useAppSelector } from '../../app/hooks';
import { robotsSelectors } from '../../features/fleet/fleetSlice';
import { useFleetSilence } from '../../features/fleet/fleetSilence';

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
 * Bottom status bar: robot summary on the left; receive latency, version and local time on the right.
 *
 * No alarm count here: the app bar bell badge already shows the same number. sim_time belongs to
 * the rewind bar.
 *
 * Robot summary and latency show **only while connected**. Leaving the fleet screen closes the
 * socket but the store keeps its last snapshot; showing it would have a master data screen say
 * "2 robots online" while nothing is connected.
 *
 * No connection state here: the fleet screen's header says it next to the solution it names, and
 * elsewhere the socket is closed on purpose, so "fleet server disconnected" would read as an outage.
 */
export default function StatusBar() {
  const { t } = useTranslation();
  const connectionStatus = useAppSelector((s) => s.fleet.connectionStatus);
  const latencyMs = useAppSelector((s) => s.fleet.latencyMs);
  // The last frame's latency stands for nothing once the fleet has gone quiet.
  const silent = useFleetSilence() !== null;
  const robots = useAppSelector(robotsSelectors.selectAll);
  // A fleet serving another solution sends robots that are not the floor's; the fleet screen covers them.
  const servedElsewhere = useAppSelector((s) => s.fleet.servedElsewhere);
  const live = connectionStatus === 'connected' && !servedElsewhere;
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
      {live && (
        <Typography variant="caption" color="text.secondary">
          {t('status.robots', { online: robots.length, charging })}
        </Typography>
      )}
      <Box sx={{ flexGrow: 1 }} />
      {live && latencyMs !== null && (
        <Typography variant="caption" color="text.secondary" sx={{ fontVariantNumeric: 'tabular-nums' }} data-testid="status-latency">
          {silent ? t('status.latencyUnknown') : t('status.latency', { ms: latencyMs })}
        </Typography>
      )}
      <Typography variant="caption" color="text.secondary" sx={{ fontVariantNumeric: 'tabular-nums' }}>
        {t('status.build', { version: __APP_VERSION__, clock: clockLabel(now) })}
      </Typography>
    </Box>
  );
}
