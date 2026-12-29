import { useMemo, useState } from 'react';
import { Alert, MenuItem, TextField } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import FormDialogFrame from '../../components/CrudForm/FormDialogFrame';
import PickField, { type PickOption } from '../../components/master/PickField';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import {
  isOnSite,
  isPlaceGiven,
  PLACE_KINDS,
  trackingChange,
  trackingValues,
  type TrackingValues,
} from './payloadPlace';
import type { PlaceNames } from './usePlaceNames';

type PayloadInstance = components['schemas']['PayloadInstance'];

const INT32_MAX = 2_147_483_647;

/**
 * Corrects where a payload unit is and how often it was used, where what the fleets told is not so:
 * somebody moved it by hand, or a use was missed. Only what was changed is sent, and the fleets go on
 * from there.
 */
export default function CorrectTrackingDialog({
  row,
  etag,
  names,
  onClose,
  onDone,
}: {
  row: PayloadInstance;
  etag: string | null;
  names: PlaceNames;
  onClose: () => void;
  onDone: (row: PayloadInstance) => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const [values, setValues] = useState<TrackingValues>(() => trackingValues(row));
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const onSite = isOnSite(values.kind);
  const { doc } = useOverlayDocument(onSite && values.solutionId ? values.solutionId : undefined);
  const places = useMemo<PickOption[]>(
    () =>
      (values.kind === 'port' ? doc.ports : doc.nodes).map((p) => ({
        id: p.id,
        label: p.label && p.label !== p.id ? `${p.id} · ${p.label}` : p.id,
      })),
    [doc, values.kind],
  );

  const usage = values.usage.trim();
  const usageError = !/^\d+$/.test(usage)
    ? t('payloads.instances.validation.integer')
    : Number(usage) > INT32_MAX
      ? t('payloads.instances.validation.tooLarge', { max: INT32_MAX })
      : null;
  const change = usageError === null ? trackingChange(row, values) : null;
  const why =
    usageError ??
    (!isPlaceGiven(values)
      ? t('payloads.instances.correct.givePlace')
      : change === null
        ? t('payloads.instances.correct.unchanged')
        : null);

  const set = (next: Partial<TrackingValues>) => setValues((now) => ({ ...now, ...next }));
  return (
    <FormDialogFrame
      open
      narrow
      title={t('payloads.instances.correct.title')}
      subtitle={row.serial_number}
      onSubmit={(e) => {
        e.preventDefault();
        if (why || !change) return;
        setBusy(true);
        setError(null);
        apiClient
          .put<PayloadInstance>(`/payload-instances/${row.id}/tracking`, change, { ifMatch: etag ?? undefined })
          .then(onDone)
          .catch((err: unknown) =>
            setError(
              err instanceof ApiError && err.status === 412
                ? tc('crud.conflictTitle')
                : err instanceof Error
                  ? err.message
                  : String(err),
            ),
          )
          .finally(() => setBusy(false));
      }}
      onClose={onClose}
      busy={busy}
      submitLabel={t('payloads.instances.correct.submit')}
      submitDisabled={why !== null}
      submitWhy={why ?? undefined}
      banner={error ? <Alert severity="error" sx={{ mb: 2 }}>{error}</Alert> : undefined}
    >
      <TextField
        select
        label={t('payloads.instances.columns.location')}
        value={values.kind}
        // An id of one kind means nothing in another.
        onChange={(e) => set({ kind: e.target.value, id: '' })}
        slotProps={{ htmlInput: { 'data-place-kind': true } }}
      >
        {PLACE_KINDS.map((kind) => (
          <MenuItem key={kind} value={kind}>
            {t(`payloads.instances.place.kind.${kind}`)}
          </MenuItem>
        ))}
      </TextField>
      {onSite && (
        <>
          <PickField
            value={values.solutionId}
            onChange={(solutionId) => set({ solutionId, id: '' })}
            options={names.solutions}
            name={t('payloads.instances.place.solution')}
            label={t('payloads.instances.place.solution')}
            required
            dataAttr="data-place-solution"
          />
          <PickField
            value={values.id}
            onChange={(id) => set({ id })}
            options={places}
            name={t(`payloads.instances.place.kind.${values.kind === 'port' ? 'port' : 'node'}`)}
            label={t(`payloads.instances.place.kind.${values.kind === 'port' ? 'port' : 'node'}`)}
            disabled={values.solutionId === ''}
            required
            dataAttr="data-place-id"
          />
        </>
      )}
      {values.kind === 'robot' && (
        <PickField
          value={values.id}
          onChange={(id) => set({ id })}
          options={names.robots}
          name={t('payloads.instances.place.kind.robot')}
          label={t('payloads.instances.place.kind.robot')}
          required
          dataAttr="data-place-id"
        />
      )}
      {values.kind === 'unknown' && (
        <TextField
          label={t('payloads.instances.place.words')}
          value={values.id}
          onChange={(e) => set({ id: e.target.value })}
          placeholder={t('payloads.instances.place.wordsHint')}
          slotProps={{ htmlInput: { 'data-place-id': true } }}
        />
      )}
      <TextField
        label={t('payloads.instances.columns.usage')}
        value={values.usage}
        onChange={(e) => set({ usage: e.target.value })}
        error={usageError !== null}
        helperText={usageError ?? t('payloads.instances.correct.usageHelp')}
        slotProps={{ htmlInput: { 'data-usage-count': true, inputMode: 'numeric' } }}
      />
    </FormDialogFrame>
  );
}
