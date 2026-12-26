import {
  Box,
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
import { useEffect, useMemo, useState } from 'react';
import { useTranslation } from 'react-i18next';
import type { components } from '../../api/generated';
import { fetchAllPages } from '../../api/pages';
import HintLabel from '../../components/master/HintLabel';
import PickOrTypeField from '../../components/master/PickOrTypeField';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import ReservationStepsField from './ReservationStepsField';
import { plainHaul, stepsBody, stepsOf } from './reservationSteps';
import type { SimulationReservation, UpsertReservation } from './useScenario';
import { fs } from '../../theme/tokens';

type Payload = components['schemas']['Payload'];

/**
 * Add or edit dialog for a reservation row.
 *
 * Origin, destination and payload are picked from the solution's map (its zones and equipment,
 * the places a transport order names) and the payload master data, each with a typed entry for a
 * value the lists do not hold: a solution whose map is not drawn yet can still be given a
 * reservation. A new row starts with nothing picked.
 *
 * The steps are the fleet's to plan unless a person dictates them, in a second column that stands only
 * then. `extra_json` has no field here and is sent back unchanged: PUT replaces the whole row, so
 * leaving it out would delete it rather than merely hide it.
 */
export default function ReservationDialog({
  open,
  solutionId,
  row,
  takenNames,
  saving,
  error,
  onSave,
  onClose,
}: {
  open: boolean;
  /** Solution whose map gives the places; nothing is read while the dialog is closed. */
  solutionId: string | undefined;
  /** `null` adds a row. */
  row: SimulationReservation | null;
  /**
   * Names the other reservations hold. A publication names its reservation only by name, so a
   * second one of the same name would mix the two in the log.
   */
  takenNames: readonly string[];
  saving: boolean;
  error: string | null;
  onSave: (body: UpsertReservation) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  const overlay = useOverlayDocument(open ? solutionId : undefined);
  const places = useMemo(
    () => [...overlay.doc.zones.map((z) => z.id), ...overlay.doc.equipments.map((e) => e.id)],
    [overlay.doc],
  );
  const [payloads, setPayloads] = useState<string[]>([]);
  useEffect(() => {
    if (!open) return;
    let alive = true;
    fetchAllPages<Payload>('/payloads', { sort: 'name:asc' })
      .then((rows) => {
        if (alive) setPayloads(rows.map((p) => p.name));
      })
      .catch(() => {
        if (alive) setPayloads([]);
      });
    return () => {
      alive = false;
    };
  }, [open]);
  return (
    <Dialog open={open} onClose={saving ? undefined : onClose} maxWidth={false}>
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
        takenNames={takenNames}
        places={places}
        payloads={payloads}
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
  takenNames,
  places,
  payloads,
  saving,
  error,
  onSave,
  onClose,
}: {
  row: SimulationReservation | null;
  takenNames: readonly string[];
  places: readonly string[];
  payloads: readonly string[];
  saving: boolean;
  error: string | null;
  onSave: (body: UpsertReservation) => void;
  onClose: () => void;
}) {
  const { t } = useTranslation('simulation');
  const { t: tc } = useTranslation('common');
  const [name, setName] = useState(row?.name ?? '');
  const [origin, setOrigin] = useState(row?.origin ?? '');
  const [destination, setDestination] = useState(row?.destination ?? '');
  const [payloadType, setPayloadType] = useState(row?.payload_type ?? '');
  const [periodSecs, setPeriodSecs] = useState(String(row?.period_secs ?? 600));
  const [jitterSecs, setJitterSecs] = useState(String(row?.jitter_secs ?? 0));
  const [priority, setPriority] = useState(row?.priority ?? 1);
  const [paused, setPaused] = useState(row?.paused ?? false);
  const [limitText, setLimitText] = useState(row?.limit == null ? '' : String(row.limit));
  const [steps, setSteps] = useState(() => stepsOf(row?.steps));
  const [dictated, setDictated] = useState(steps.length > 0);

  const period = Number(periodSecs);
  const jitter = Number(jitterSecs);
  // Say up front what the server would reject with 422: a value that cannot be saved should
  // show why, not just disable the button. The server has the final say.
  const incomplete =
    !name.trim() || !origin.trim() || !destination.trim() || !payloadType.trim();
  const badPeriod = !Number.isInteger(period) || period <= 0;
  const badJitter = jitterSecs.trim() === '' || !Number.isInteger(jitter) || jitter < 0;
  const limit = limitText.trim() === '' ? null : Number(limitText);
  const badLimit = limit !== null && !(Number.isInteger(limit) && limit >= 1);
  const badSteps = dictated && (steps.length === 0 || steps.some((s) => !s.target.trim()));
  const nameTaken = takenNames.includes(name.trim());

  const dictate = (on: boolean) => {
    setDictated(on);
    // Dictating starts from the haul the fleet would plan, so only what differs is edited.
    if (on && steps.length === 0) setSteps(plainHaul(origin, destination));
  };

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
      limit,
      // Not shown here, so sent back as it was (whole-row replace, see above).
      extra_json: row?.extra_json ?? null,
      steps: dictated ? stepsBody(steps) : [],
      position: null,
    });
  };

  return (
    <>
      <DialogContent
        sx={{
          width: dictated ? 960 : 600,
          maxWidth: '100%',
          boxSizing: 'border-box',
          display: 'grid',
          gridTemplateColumns: dictated ? 'minmax(0, 1fr) minmax(0, 1fr)' : 'minmax(0, 1fr)',
          columnGap: 3,
          alignItems: 'start',
        }}
      >
        <Stack sx={{ gap: 2, mt: 0.5 }}>
          <TextField
            label={t('dialog.name')}
            value={name}
            onChange={(e) => setName(e.target.value)}
            error={nameTaken}
            helperText={nameTaken ? t('dialog.nameTaken') : undefined}
            autoFocus
          />
          <Stack direction="row" sx={{ gap: 2, alignItems: 'flex-start' }}>
            <PickOrTypeField
              label={t('dialog.origin')}
              value={origin}
              onChange={setOrigin}
              options={places}
              chooseText={tc('crud.choose')}
              testId="reservation-origin"
            />
            <PickOrTypeField
              label={t('dialog.destination')}
              value={destination}
              onChange={setDestination}
              options={places}
              chooseText={tc('crud.choose')}
              testId="reservation-destination"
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
              helperText={jitterSecs !== '' && badJitter ? t('dialog.jitterInvalid') : undefined}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
            />
          </Stack>
          <Stack direction="row" sx={{ gap: 2, alignItems: 'flex-start' }}>
            <PickOrTypeField
              label={t('dialog.payload')}
              value={payloadType}
              onChange={setPayloadType}
              options={payloads}
              chooseText={tc('crud.choose')}
              testId="reservation-payload"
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
          <Stack direction="row" sx={{ gap: 2, alignItems: 'flex-start' }}>
            <TextField
              fullWidth
              label={<HintLabel label={t('dialog.limit')} hint={t('dialog.limitHint')} />}
              placeholder={t('dialog.limitNone')}
              value={limitText}
              onChange={(e) => setLimitText(e.target.value)}
              error={badLimit}
              helperText={badLimit ? t('dialog.periodInvalid') : undefined}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
            />
            <TextField
              fullWidth
              select
              label={t('steps.title')}
              value={dictated ? 'dictated' : 'planned'}
              onChange={(e) => dictate(e.target.value === 'dictated')}
            >
              <MenuItem value="planned">{t('steps.planned')}</MenuItem>
              <MenuItem value="dictated">{t('steps.dictated')}</MenuItem>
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
        {dictated && (
          <Box sx={{ mt: 0.5, minWidth: 0 }}>
            <ReservationStepsField steps={steps} onChange={setSteps} places={places} />
          </Box>
        )}
      </DialogContent>
      <DialogActions sx={{ px: 3, pb: 2 }}>
        <Button onClick={onClose} disabled={saving} color="inherit" variant="outlined">
          {t('dialog.cancel')}
        </Button>
        <Button
          onClick={submit}
          variant="contained"
          disabled={saving || incomplete || nameTaken || badPeriod || badJitter || badLimit || badSteps}
        >
          {row ? t('dialog.save') : t('dialog.add')}
        </Button>
      </DialogActions>
    </>
  );
}
