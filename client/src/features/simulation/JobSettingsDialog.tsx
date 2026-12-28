import { Button, Dialog, DialogActions, DialogContent, DialogTitle, MenuItem, Stack, TextField, Typography } from '@mui/material';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import HintLabel from '../../components/master/HintLabel';
import PickOrTypeField from '../../components/master/PickOrTypeField';
import { unitAdornment } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import { readSettings, settingsDraft, type JobSettings, type JobSettingsDraft } from './jobSettings';
import { FIRST_FIRINGS, type FirstFiring } from './orderSimTypes';
import { usePlaces } from './usePlaces';

/**
 * Edits what holds for the whole scenario rather than for one reservation: the share of orders
 * withdrawn on purpose, where a payload goes once the fleet refuses that, when the reservations
 * publish first, and the seed of the random numbers. The speed is not offered: the robot
 * simulation keeps its own clock, and the two would part.
 */
export default function JobSettingsDialog({
  open,
  solutionId,
  job,
  firingNow,
  saving,
  error,
  onSave,
  onClose,
}: {
  open: boolean;
  /** Solution whose map gives the places; nothing is read while the dialog is closed. */
  solutionId: string | undefined;
  job: JobSettings | null;
  /** How the running simulator publishes first, which is its own setting where the scenario says nothing. */
  firingNow: FirstFiring | null;
  saving: boolean;
  error: string | null;
  onSave: (settings: JobSettings) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  const places = usePlaces(open ? solutionId : undefined);
  return (
    <Dialog open={open && job !== null} onClose={saving ? undefined : onClose} maxWidth="xs" fullWidth>
      <DialogTitle>{t('settings.title')}</DialogTitle>
      {/* Mounted anew on every open, so it starts from the stored values. */}
      {job && (
        <SettingsForm
          key={String(open)}
          job={job}
          places={places}
          firingNow={firingNow}
          saving={saving}
          error={error}
          onSave={onSave}
          onClose={onClose}
        />
      )}
    </Dialog>
  );
}

function SettingsForm({
  job,
  places,
  firingNow,
  saving,
  error,
  onSave,
  onClose,
}: {
  job: JobSettings;
  places: readonly string[];
  firingNow: FirstFiring | null;
  saving: boolean;
  error: string | null;
  onSave: (settings: JobSettings) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  const [draft, setDraft] = useState(() => settingsDraft(job));
  const { cancel_rate, seed, cancel_destination, first_firing } = readSettings(draft);
  const own = job.first_firing == null && firingNow !== null ? ` · ${t(`settings.firing.${firingNow}`)}` : '';
  return (
    <>
      <DialogContent>
        <Stack direction="row" sx={{ gap: 2, mt: 0.5, alignItems: 'flex-start' }}>
          <TextField
            fullWidth
            autoFocus
            label={<HintLabel label={t('settings.cancelRate')} hint={t('settings.cancelRateHint')} />}
            value={draft.cancelPercent}
            onChange={(e) => setDraft({ ...draft, cancelPercent: e.target.value })}
            error={cancel_rate === null}
            helperText={cancel_rate === null ? t('settings.cancelRateInvalid') : undefined}
            slotProps={{ htmlInput: { inputMode: 'decimal' }, input: { endAdornment: unitAdornment('%') } }}
          />
          <TextField
            fullWidth
            label={<HintLabel label={t('settings.seed')} hint={t('settings.seedHint')} />}
            value={draft.seed}
            onChange={(e) => setDraft({ ...draft, seed: e.target.value })}
            error={seed === null}
            helperText={seed === null ? t('settings.seedInvalid') : undefined}
            slotProps={{ htmlInput: { inputMode: 'numeric' } }}
          />
        </Stack>
        <Stack direction="row" sx={{ gap: 2, mt: 2, alignItems: 'flex-start' }}>
          <PickOrTypeField
            label={t('settings.cancelDestination')}
            hint={t('settings.cancelDestinationHint')}
            value={draft.cancelDestination}
            onChange={(cancelDestination) => setDraft({ ...draft, cancelDestination })}
            options={places}
            chooseText={t('settings.toOrigin')}
            testId="settings-cancel-destination"
          />
          <TextField
            fullWidth
            select
            label={<HintLabel label={t('settings.firstFiring')} hint={t('settings.firstFiringHint')} />}
            value={draft.firstFiring}
            onChange={(e) => setDraft({ ...draft, firstFiring: e.target.value as JobSettingsDraft['firstFiring'] })}
            slotProps={{ inputLabel: { shrink: true }, select: { displayEmpty: true } }}
          >
            <MenuItem value="">{`${t('settings.firingOwn')}${own}`}</MenuItem>
            {FIRST_FIRINGS.map((firing) => (
              <MenuItem key={firing} value={firing}>
                {t(`settings.firing.${firing}`)}
              </MenuItem>
            ))}
          </TextField>
        </Stack>
        {error && <Typography sx={{ mt: 2, fontSize: fs.caption, color: 'error.main' }}>{error}</Typography>}
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button onClick={onClose} disabled={saving} color="inherit" variant="outlined">
          {t('dialog.cancel')}
        </Button>
        <Button
          variant="contained"
          disabled={saving || cancel_rate === null || seed === null}
          onClick={() => {
            if (cancel_rate !== null && seed !== null) onSave({ cancel_rate, seed, cancel_destination, first_firing });
          }}
        >
          {t('dialog.save')}
        </Button>
      </DialogActions>
    </>
  );
}
