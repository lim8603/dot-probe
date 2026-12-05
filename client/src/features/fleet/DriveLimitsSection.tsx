import { useEffect, useState } from 'react';
import { Box, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';
import { ChevronRight as FoldedIcon, ExpandMore as UnfoldedIcon } from '../../components/icons';
import { fs } from '../../theme/tokens';
import { DRIVE_AXES, isLoadSource, sourceLabel } from '../master/driveLimits';
import type { LiveDriveLimits } from './driveLimitsLive';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';
import { pollSignal } from '../../api/pollSignal';

/** How often an unfolded section asks again: a load picked or dropped changes the limits. */
const REFRESH_MS = 3000;

/**
 * The robot popup's drive limits: each axis the robot reports, its number and what set it, in the
 * words the master-data preview uses. Folded by default and read only while unfolded, since the
 * fleet keeps the limits off the fanout frame; the numbers are the robot's own, never worked out
 * here. See ADR-099.
 */
export default function DriveLimitsSection({ load }: { load: (signal: AbortSignal) => Promise<LiveDriveLimits> }) {
  const { t } = useTranslation('solution');
  const [open, setOpen] = useState(false);
  const [state, setState] = useState<{ limits: LiveDriveLimits } | { failed: true } | null>(null);

  useEffect(() => {
    if (!open) return;
    const controller = new AbortController();
    const read = () =>
      void load(pollSignal(REFRESH_MS, controller.signal))
        .then((limits) => setState({ limits }))
        .catch(() => {
          if (!controller.signal.aborted) setState({ failed: true });
        });
    read();
    const timer = window.setInterval(read, REFRESH_MS);
    return () => {
      controller.abort();
      window.clearInterval(timer);
    };
  }, [open, load]);

  const Chevron = open ? UnfoldedIcon : FoldedIcon;
  const limits = state && 'limits' in state ? state.limits : null;
  return (
    <Stack
      spacing={0.75}
      data-popup-drive-limits={open ? 'open' : 'folded'}
    >
      <Stack
        direction="row"
        alignItems="center"
        spacing={0.75}
        {...buttonProps(() => setOpen(!open))}
        aria-expanded={open}
        sx={{ ...FOCUS_RING, cursor: 'pointer' }}
      >
        {/* The header has no icon by design; the gap keeps its words in line with the rows above. */}
        <Box sx={{ width: 15, flex: 'none' }} />
        <Typography noWrap sx={{ fontSize: fs.caption, fontWeight: 600, color: 'text.secondary', flex: 1 }}>
          {t('driveLimits.live.title')}
        </Typography>
        <Chevron sx={{ fontSize: 14, color: 'text.secondary', flex: 'none' }} />
      </Stack>
      {open && state && (
        <Stack spacing={0.5}>
          {'failed' in state ? (
            <Typography sx={{ fontSize: fs.help, color: 'probe.warningText' }}>{t('driveLimits.live.failed')}</Typography>
          ) : limits === null || !limits.reported ? (
            <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>{t('driveLimits.live.notReported')}</Typography>
          ) : (
            <>
              {limits.withoutSettings && (
                <Typography data-drive-limits-without-settings sx={{ fontSize: fs.help, color: 'text.secondary' }}>
                  {t('driveLimits.live.withoutSettings')}
                </Typography>
              )}
              {DRIVE_AXES.map(({ key, unit }) => {
                const limit = limits.axes[key];
                if (!limit) return null;
                const fromLoad = isLoadSource(limit.source);
                return (
                  <Stack key={key} direction="row" alignItems="center" spacing={0.5} data-axis={key} sx={{ minWidth: 0 }}>
                    <Typography noWrap sx={{ fontSize: fs.help, color: 'text.secondary', width: 62, flex: 'none' }}>
                      {t(`driveLimits.axis.${key}`)}
                    </Typography>
                    <Typography
                      noWrap
                      sx={{ fontSize: fs.help, fontWeight: fromLoad ? 700 : 500, fontVariantNumeric: 'tabular-nums', flex: 'none' }}
                    >
                      {Number(limit.value.toFixed(2))} {unit}
                    </Typography>
                    {/* The source in words; a load's own sources are filled as well. */}
                    <Box
                      component="span"
                      title={sourceLabel(t, limit.source)}
                      sx={{
                        ml: 'auto',
                        minWidth: 0,
                        px: 0.5,
                        height: 17,
                        lineHeight: '15px',
                        borderRadius: 0.75,
                        fontSize: fs.badge,
                        fontWeight: 700,
                        overflow: 'hidden',
                        textOverflow: 'ellipsis',
                        whiteSpace: 'nowrap',
                        border: 1,
                        borderColor: 'divider',
                        color: 'text.secondary',
                        ...(fromLoad ? { bgcolor: 'action.selected', color: 'text.primary' } : {}),
                      }}
                    >
                      {sourceLabel(t, limit.source)}
                    </Box>
                  </Stack>
                );
              })}
            </>
          )}
        </Stack>
      )}
    </Stack>
  );
}
