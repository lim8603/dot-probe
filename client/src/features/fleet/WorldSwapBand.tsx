import { useState } from 'react';
import { Alert, Box, Button, Paper, Stack, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';
import { MAP_INSET, mapNotice } from '../layout/mapChrome';
import { usePermission } from '../auth/usePermission';
import type { WorldSwapStatus } from './worldApi';
import { FOCUS_RING, buttonProps } from '../../components/keyboard';

/** Hashes and mission ids are long; eight characters tell them apart on screen. */
const short = (id: string) => id.slice(0, 8);

export interface WorldSwapBandProps {
  status: WorldSwapStatus;
  robotName: (robotId: string) => string | null;
  /** Whether the fleet does not hear the robot now. */
  robotOffline: (robotId: string) => boolean;
  onSelectRobot: (robotId: string) => void;
  onWithdraw: () => Promise<void>;
}

/**
 * The world swap the fleet has reserved (ADR-039 Amendment 4), over the control map while it waits.
 *
 * Everything it waits on is a control-map object, so the band stands where they are watched, and
 * withdrawing is decided there too; the solution page, where the swap starts, has no second entry.
 * Robot chips select that robot.
 *
 * The fleet goes on waiting for a robot it charges or moves when it no longer hears it. An offline one
 * ends the wait only once it is heard or a person takes it off the roster, so it is marked apart and
 * the band says what to do about it.
 */
export default function WorldSwapBand({
  status,
  robotName,
  robotOffline,
  onSelectRobot,
  onWithdraw,
}: WorldSwapBandProps) {
  const { t } = useTranslation('fleet');
  const canWithdraw = usePermission('fleet:withdrawWorld');
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const robotWait = (kind: 'charging' | 'moving', id: string) => ({
    kind: robotOffline(id) ? ('offline' as const) : kind,
    id,
    label: robotName(id) ?? short(id),
    robot: true,
  });
  // A refusal belongs to the press it answered, not to the next time the question is up.
  const ask = () => {
    setError(null);
    setConfirming(true);
  };
  const waits = [
    ...status.blocking_missions.map((id) => ({ kind: 'mission' as const, id, label: short(id), robot: false })),
    ...status.charging_robots.map((id) => robotWait('charging', id)),
    ...status.parking_robots.map((id) => robotWait('moving', id)),
  ];
  const hashes = [status.current_hash, status.reserved_hash].map((h) => (h ? short(h) : '—')).join(' → ');

  return (
    <>
      <Paper
        data-world-band
        elevation={0}
        sx={{
          ...mapNotice((theme) => theme.palette.primary.main),
          position: 'absolute',
          zIndex: 2,
          top: MAP_INSET,
          left: 64,
          maxWidth: 'calc(100% - 128px)',
          display: 'flex',
          alignItems: 'center',
          flexWrap: 'wrap',
          columnGap: 1.25,
          rowGap: 0.75,
          py: 0.875,
          pl: 1.5,
          pr: 1,
        }}
      >
        <Typography sx={{ fontSize: fs.label, fontWeight: 700, color: 'primary.main', whiteSpace: 'nowrap' }}>
          {t('world.reserved')}
        </Typography>
        <Typography
          sx={{ fontFamily: MONO_FONT, fontSize: fs.help, fontWeight: 600, color: 'text.secondary', whiteSpace: 'nowrap' }}
        >
          {hashes}
        </Typography>
        <Typography
          sx={{
            fontSize: fs.help,
            fontWeight: 600,
            color: 'probe.textFaint',
            whiteSpace: 'nowrap',
            pl: 1.25,
            borderLeft: '1px solid',
            borderColor: 'divider',
          }}
        >
          {waits.length > 0 ? t('world.waiting') : t('world.soon')}
        </Typography>
        {waits.length > 0 && (
          <Stack direction="row" spacing={0.625} flexWrap="wrap" useFlexGap>
            {waits.map((w) => (
              <Box
                key={`${w.kind}-${w.id}`}
                component="span"
                data-world-wait={w.kind}
                {...buttonProps(w.robot ? () => onSelectRobot(w.id) : undefined)}
                sx={{
                  ...FOCUS_RING,
                  display: 'inline-flex',
                  alignItems: 'center',
                  gap: 0.625,
                  height: 22,
                  px: 1,
                  borderRadius: '11px',
                  fontSize: fs.help,
                  fontWeight: 700,
                  fontVariantNumeric: 'tabular-nums',
                  whiteSpace: 'nowrap',
                  border: '1px solid',
                  borderColor: 'divider',
                  cursor: w.robot ? 'pointer' : 'default',
                }}
              >
                <Box component="span" sx={{ fontSize: fs.badge, fontWeight: 600, color: 'probe.textFaint' }}>
                  {w.kind === 'offline' ? t('status.Offline') : t(`world.kinds.${w.kind}`)}
                </Box>
                {w.label}
              </Box>
            ))}
          </Stack>
        )}
        {canWithdraw && (
          <Button size="small" variant="outlined" color="inherit" data-world-withdraw onClick={ask}>
            {t('world.withdraw')}
          </Button>
        )}
        {waits.some((w) => w.kind === 'offline') && (
          <Typography
            data-world-offline
            sx={{ flexBasis: '100%', fontSize: fs.help, fontWeight: 600, color: 'text.secondary' }}
          >
            {t('world.offlineLine')}
          </Typography>
        )}
      </Paper>
      {confirming && (
        <FormDialogFrame
          open
          narrow
          title={t('world.withdraw')}
          subtitle={hashes}
          onSubmit={(e) => {
            e.preventDefault();
            setBusy(true);
            setError(null);
            onWithdraw()
              .then(() => setConfirming(false))
              .catch((err: unknown) => setError(err instanceof Error ? err.message : String(err)))
              .finally(() => setBusy(false));
          }}
          onClose={() => setConfirming(false)}
          busy={busy}
          submitLabel={t('world.withdraw')}
          banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{t('world.failed', { reason: error })}</Alert> : undefined}
        >
          <Typography sx={{ fontSize: fs.body }}>{t('world.withdrawLine')}</Typography>
        </FormDialogFrame>
      )}
    </>
  );
}
