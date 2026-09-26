import { useState } from 'react';
import {
  Alert,
  Box,
  Button,
  FormControlLabel,
  Radio,
  RadioGroup,
  Stack,
  Tooltip,
  Typography,
} from '@mui/material';
import { alpha, useTheme } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import { fs } from '../../theme/tokens';
import { usePermission } from '../auth/usePermission';

/**
 * Stopping a solution (PROP-003 D5): how its fleet lets go, the band while it does, and the
 * administrator's way out when the fleet never answers.
 */

export type StopMode = 'graceful' | 'immediate';

const MODES: StopMode[] = ['graceful', 'immediate'];

/**
 * Picks how the fleet stops. A live solution always finishes its work (a working site would drop what
 * robots carry), so "stop now" is offered to a simulation only.
 */
export function StopSolutionDialog({
  live,
  onClose,
  onStop,
}: {
  live: boolean;
  onClose: () => void;
  onStop: (mode: StopMode) => Promise<boolean>;
}) {
  const { t } = useTranslation('solution');
  const theme = useTheme();
  const [mode, setMode] = useState<StopMode>('graceful');
  const [busy, setBusy] = useState(false);
  return (
    <FormDialogFrame
      open
      narrow
      title={t('detail.stopDialog.title')}
      onSubmit={(e) => {
        e.preventDefault();
        setBusy(true);
        void onStop(mode)
          .then((ok) => {
            if (ok) onClose();
          })
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('detail.stopDialog.submit')}
      footerCaption={live ? t('detail.stopDialog.liveGracefulOnly') : undefined}
    >
      <RadioGroup value={mode} onChange={(e) => setMode(e.target.value as StopMode)} sx={{ gap: 0.75 }}>
        {MODES.map((key) => {
          const off = live && key === 'immediate';
          const chosen = mode === key;
          return (
            <Tooltip key={key} placement="top" title={off ? t('detail.stopDialog.liveGracefulOnly') : ''}>
              <FormControlLabel
                value={key}
                disabled={off}
                data-stop-mode={key}
                control={<Radio size="small" sx={{ alignSelf: 'flex-start', mt: 0.25 }} />}
                label={
                  <Stack spacing={0.25}>
                    <Typography sx={{ fontSize: fs.body, fontWeight: chosen ? 700 : 500 }}>
                      {t(`detail.stopDialog.${key}`)}
                    </Typography>
                    <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
                      {t(`detail.stopDialog.${key}Sub`)}
                    </Typography>
                  </Stack>
                }
                sx={{
                  m: 0,
                  py: 1,
                  pr: 1.5,
                  borderRadius: 1.5,
                  border: '1px solid',
                  borderColor: chosen ? 'primary.main' : 'divider',
                  bgcolor: chosen ? alpha(theme.palette.primary.main, 0.06) : 'transparent',
                }}
              />
            </Tooltip>
          );
        })}
      </RadioGroup>
    </FormDialogFrame>
  );
}

/** `h:mm` of a timestamp, for the band's "requested at". */
function clock(iso: string): string {
  const d = new Date(iso);
  return `${d.getHours()}:${String(d.getMinutes()).padStart(2, '0')}`;
}

/**
 * While the fleet ends the solution's work: since when, and the one way out that does not wait for
 * the fleet — a confirmation only an administrator may give, from here only.
 */
export function StoppingBand({
  solutionName,
  since,
  now,
  onConfirmStop,
}: {
  solutionName: string;
  /** When the solution went to `Stopping`. */
  since: string;
  now: number;
  onConfirmStop: () => Promise<boolean>;
}) {
  const { t } = useTranslation('solution');
  const theme = useTheme();
  const canConfirm = usePermission('solution:confirmStop');
  const [confirming, setConfirming] = useState(false);
  const [busy, setBusy] = useState(false);
  const minutes = Math.max(0, Math.floor((now - new Date(since).getTime()) / 60_000));
  const warn = theme.palette.warning.main;
  return (
    <>
      <Stack
        data-stopping-band
        direction="row"
        alignItems="center"
        flexWrap="wrap"
        useFlexGap
        sx={{
          mt: 1.5,
          columnGap: 2.5,
          rowGap: 1,
          px: 1.5,
          py: 1.25,
          borderRadius: 1.5,
          border: '1px solid',
          borderColor: warn,
          bgcolor: alpha(warn, theme.palette.mode === 'dark' ? 0.1 : 0.06),
        }}
      >
        <Stack direction="row" alignItems="baseline" spacing={1.25} sx={{ flex: 'none' }}>
          <Typography sx={{ fontSize: fs.label, fontWeight: 700, color: 'warning.dark' }}>
            {t('detail.stoppingBand.title')}
          </Typography>
          <Typography sx={{ fontSize: fs.help, fontWeight: 600, color: 'text.secondary', fontVariantNumeric: 'tabular-nums' }}>
            {t('detail.stoppingBand.meta', { time: clock(since), min: minutes })}
          </Typography>
        </Stack>
        <Stack direction="row" alignItems="baseline" spacing={1} sx={{ flex: 1, minWidth: 180 }}>
          <Typography sx={{ fontSize: fs.help, fontWeight: 700, color: 'text.secondary' }}>
            {t('detail.stoppingBand.blocking')}
          </Typography>
          <Typography sx={{ fontSize: fs.help, fontWeight: 600, color: 'probe.textFaint' }}>
            {t('detail.stoppingBand.pending')}
          </Typography>
        </Stack>
        {canConfirm && (
          <Button size="small" variant="outlined" color="error" data-confirm-stop onClick={() => setConfirming(true)}>
            {t('detail.stoppingBand.confirm')}
          </Button>
        )}
      </Stack>
      <Box sx={{ mt: 0.75, fontSize: fs.help, fontWeight: 600, color: 'probe.textFaint' }}>
        {t('detail.stoppingBand.legend')}
      </Box>
      {confirming && (
        <FormDialogFrame
          open
          narrow
          title={t('detail.stoppingBand.confirm')}
          subtitle={t('detail.stoppingBand.confirmSub', { name: solutionName })}
          onSubmit={(e) => {
            e.preventDefault();
            setBusy(true);
            void onConfirmStop()
              .then((ok) => {
                if (ok) setConfirming(false);
              })
              .finally(() => setBusy(false));
          }}
          onClose={() => setConfirming(false)}
          busy={busy}
          submitLabel={t('detail.stoppingBand.confirm')}
          submitColor="error"
        >
          <Alert severity="error" icon={false}>
            {t('detail.stoppingBand.confirmWarn')}
          </Alert>
        </FormDialogFrame>
      )}
    </>
  );
}
