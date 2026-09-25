import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import { useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { SimulationReservation, UpsertReservation } from './useScenario';
import { fs } from '../../theme/tokens';

/**
 * Add or edit dialog for a reservation row.
 *
 * The mock-up's job template and work instruction publish modes and the deadline are ahead
 * of the contract: `steps` is in the contract but has no editing UI yet. On edit the
 * existing row's `steps`, `extra_json` and `limit` are sent back unchanged: PUT replaces
 * the whole row, so leaving them out would delete them rather than merely hide them.
 */
export default function ReservationDialog({
  open,
  row,
  saving,
  error,
  onSave,
  onClose,
}: {
  open: boolean;
  /** `null` adds a row. */
  row: SimulationReservation | null;
  saving: boolean;
  error: string | null;
  onSave: (body: UpsertReservation) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  return (
    <Dialog open={open} onClose={saving ? undefined : onClose} maxWidth="sm" fullWidth>
      <DialogTitle>
        {row ? t('dialog.editTitle', { name: row.name }) : t('dialog.addTitle')}
      </DialogTitle>
      {/*
       * The key resets the form state: it remounts with the target row on every open, and keeps
       * the last values during the closing animation, without an effect-driven reset cascade.
       */}
      <ReservationForm
        key={open ? (row?.id ?? 'new') : 'closed'}
        row={row}
        saving={saving}
        error={error}
        onSave={onSave}
        onClose={onClose}
      />
    </Dialog>
  );
}

function ReservationForm({
  row,
  saving,
  error,
  onSave,
  onClose,
}: {
  row: SimulationReservation | null;
  saving: boolean;
  error: string | null;
  onSave: (body: UpsertReservation) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  const [name, setName] = useState(row?.name ?? '');
  const [origin, setOrigin] = useState(row?.origin ?? '');
  const [destination, setDestination] = useState(row?.destination ?? '');
  const [payloadType, setPayloadType] = useState(row?.payload_type ?? '');
  const [periodSecs, setPeriodSecs] = useState(String(row?.period_secs ?? 600));
  const [jitterSecs, setJitterSecs] = useState(String(row?.jitter_secs ?? 0));
  const [priority, setPriority] = useState(row?.priority ?? 0);
  const [paused, setPaused] = useState(row?.paused ?? false);

  const period = Number(periodSecs);
  const jitter = Number(jitterSecs);
  // Say up front what the server would reject with 422: a value that cannot be saved should
  // show why, not just disable the button. The server has the final say.
  const incomplete =
    !name.trim() || !origin.trim() || !destination.trim() || !payloadType.trim();
  const badPeriod = !Number.isFinite(period) || period <= 0;
  const badJitter = !Number.isFinite(jitter) || jitter < 0;

  const submit = () => {
    onSave({
      name: name.trim(),
      origin: origin.trim(),
      destination: destination.trim(),
      payload_type: payloadType.trim(),
      period_secs: period,
      jitter_secs: jitter,
      priority,
      paused,
      // Fields the dialog does not show are sent back as they were (whole-row replace, see above).
      limit: row?.limit ?? null,
      extra_json: row?.extra_json ?? null,
      steps: row?.steps ?? [],
      position: null,
    });
  };

  return (
    <>
      <DialogContent>
        <Stack sx={{ gap: 2, mt: 0.5 }}>
          <TextField
            label={t('dialog.name')}
            value={name}
            onChange={(e) => setName(e.target.value)}
            autoFocus
          />
          <Stack direction="row" sx={{ gap: 2 }}>
            <TextField
              fullWidth
              label={t('dialog.origin')}
              value={origin}
              onChange={(e) => setOrigin(e.target.value)}
            />
            <TextField
              fullWidth
              label={t('dialog.destination')}
              value={destination}
              onChange={(e) => setDestination(e.target.value)}
            />
          </Stack>
          <Stack direction="row" sx={{ gap: 2 }}>
            <TextField
              fullWidth
              label={t('dialog.period')}
              value={periodSecs}
              onChange={(e) => setPeriodSecs(e.target.value)}
              error={periodSecs !== '' && badPeriod}
              helperText={periodSecs !== '' && badPeriod ? t('dialog.periodInvalid') : undefined}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
            />
            <TextField
              fullWidth
              label={t('dialog.jitter')}
              value={jitterSecs}
              onChange={(e) => setJitterSecs(e.target.value)}
              error={jitterSecs !== '' && badJitter}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
            />
          </Stack>
          <Stack direction="row" sx={{ gap: 2 }}>
            <TextField
              fullWidth
              label={t('dialog.payload')}
              value={payloadType}
              onChange={(e) => setPayloadType(e.target.value)}
            />
            <TextField
              fullWidth
              select
              label={t('dialog.priority')}
              value={priority}
              onChange={(e) => setPriority(Number(e.target.value))}
            >
              {[0, 1, 2, 3].map((p) => (
                <MenuItem key={p} value={p}>
                  {t(`dialog.priorityLevel.${p}` as `dialog.priorityLevel.${0 | 1 | 2 | 3}`)}
                </MenuItem>
              ))}
            </TextField>
          </Stack>
          <FormControlLabel
            control={<Switch checked={paused} onChange={(e) => setPaused(e.target.checked)} />}
            label={t('dialog.paused')}
          />
          {error && (
            <Typography sx={{ fontSize: fs.caption, color: 'error.main' }}>{error}</Typography>
          )}
        </Stack>
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button onClick={onClose} disabled={saving} color="inherit" variant="outlined">
          {t('dialog.cancel')}
        </Button>
        <Button
          onClick={submit}
          variant="contained"
          disabled={saving || incomplete || badPeriod || badJitter}
        >
          {row ? t('dialog.save') : t('dialog.add')}
        </Button>
      </DialogActions>
    </>
  );
}
