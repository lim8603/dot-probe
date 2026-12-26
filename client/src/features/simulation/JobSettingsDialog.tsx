import { Button, Dialog, DialogActions, DialogContent, DialogTitle, Stack, TextField, Typography } from '@mui/material';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import HintLabel from '../../components/master/HintLabel';
import { unitAdornment } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import { readSettings, settingsDraft, type JobSettings } from './jobSettings';

/**
 * Edits what holds for the whole scenario rather than for one reservation: the share of orders
 * withdrawn on purpose and the seed of the random numbers. The speed is not offered: the robot
 * simulation keeps its own clock, and the two would part.
 */
export default function JobSettingsDialog({
  open,
  job,
  saving,
  error,
  onSave,
  onClose,
}: {
  open: boolean;
  job: JobSettings | null;
  saving: boolean;
  error: string | null;
  onSave: (settings: JobSettings) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  return (
    <Dialog open={open && job !== null} onClose={saving ? undefined : onClose} maxWidth="xs" fullWidth>
      <DialogTitle>{t('settings.title')}</DialogTitle>
      {/* Mounted anew on every open, so it starts from the stored values. */}
      {job && <SettingsForm key={String(open)} job={job} saving={saving} error={error} onSave={onSave} onClose={onClose} />}
    </Dialog>
  );
}

function SettingsForm({
  job,
  saving,
  error,
  onSave,
  onClose,
}: {
  job: JobSettings;
  saving: boolean;
  error: string | null;
  onSave: (settings: JobSettings) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  const [draft, setDraft] = useState(() => settingsDraft(job));
  const { cancel_rate, seed } = readSettings(draft);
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
            if (cancel_rate !== null && seed !== null) onSave({ cancel_rate, seed });
          }}
        >
          {t('dialog.save')}
        </Button>
      </DialogActions>
    </>
  );
}
