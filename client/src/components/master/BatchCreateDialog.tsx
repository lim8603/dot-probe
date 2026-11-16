import { useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, Link, Stack, TextField, Typography } from '@mui/material';
import { Trans, useTranslation } from 'react-i18next';
import { Link as RouterLink } from 'react-router-dom';
import FormDialogFrame from '../CrudForm/FormDialogFrame';
import { apiClient } from '../../api/client';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../../features/ui/uiSlice';
import { OrganizationSelect } from '../../features/master/OrganizationField';
import { useOrganizations } from '../../features/master/useOrganizations';
import HintLabel from './HintLabel';

/** Same cap as the server's `MAX_BATCH`; larger requests get a 422. */
const MAX_BATCH = 500;
const PREVIEW_HEAD = 3;

interface Values {
  serial_prefix: string;
  start_no: string;
  count: string;
  organization_id: string;
}

/**
 * Creates instances in bulk from a serial prefix, start number and count via
 * `POST /{resource}/batch` (all or nothing).
 *
 * Instance kinds differ only in the resource path and the owning type key, hence the
 * `resource` and `ownerKey` props. A start number written as
 * `0001` sends its width as `digits` so zero padding is kept.
 */
export default function BatchCreateDialog({
  open,
  onClose,
  onCreated,
  resource,
  ownerKey,
  ownerId,
  ownerName,
  defaultPrefix,
  noun = 'serial',
}: {
  open: boolean;
  onClose: () => void;
  /** Called after creation; the caller refreshes the list. */
  onCreated: (count: number) => void;
  /** `payload-instances`, `robot-instances` or `equipments`. */
  resource: string;
  /** Owning type key in the request body: `payload_id`, `model_id` or `type_id`. */
  ownerKey: string;
  ownerId: string;
  /** Name of the owning type, shown in the title. */
  ownerName: string;
  defaultPrefix?: string;
  /** What gets numbered: serial for robots and payloads, asset number for equipment. */
  noun?: 'serial' | 'asset';
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();
  const schema = useMemo(
    () =>
      z.object({
        serial_prefix: z.string().trim().min(1, t('batch.validation.prefixRequired')),
        start_no: z.string().regex(/^\d+$/, t('batch.validation.integer')),
        count: z
          .string()
          .regex(/^\d+$/, t('batch.validation.integer'))
          .refine((s) => Number(s) >= 1 && Number(s) <= MAX_BATCH, t('batch.validation.countRange', { max: MAX_BATCH })),
        organization_id: z.string(),
      }),
    [t],
  );
  const form = useForm<Values>({
    resolver: zodResolver(schema),
    defaultValues: { serial_prefix: defaultPrefix ?? '', start_no: '1', count: '1', organization_id: '' },
  });
  const [busy, setBusy] = useState(false);
  const prefix = form.watch('serial_prefix');
  const startRaw = form.watch('start_no');
  const countRaw = form.watch('count');

  // Preview of the generated serials, following the server's padding rule.
  const preview = useMemo(() => {
    const start = Number(startRaw);
    const count = Number(countRaw);
    if (!prefix.trim() || !Number.isInteger(start) || !Number.isInteger(count) || count < 1) return [] as string[];
    const width = startRaw.length;
    const shown = Math.min(count, PREVIEW_HEAD + 1);
    const items: string[] = [];
    for (let i = 0; i < shown; i += 1) {
      const n = i === PREVIEW_HEAD && count > PREVIEW_HEAD + 1 ? start + count - 1 : start + i;
      items.push(`${prefix.trim()}${String(n).padStart(width, '0')}`);
    }
    return items;
  }, [prefix, startRaw, countRaw]);
  const count = Number(countRaw) || 0;

  const onSubmit = form.handleSubmit(async (values) => {
    setBusy(true);
    try {
      const body: Record<string, unknown> = {
        [ownerKey]: ownerId,
        serial_prefix: values.serial_prefix.trim(),
        start_no: Number(values.start_no),
        count: Number(values.count),
        digits: values.start_no.length,
        organization_id: values.organization_id || null,
      };
      const rows = await apiClient.post<unknown[]>(`/${resource}/batch`, body);
      dispatch(notificationEnqueued(t('batch.created', { count: rows.length }), 'success'));
      onCreated(rows.length);
      form.reset({ serial_prefix: values.serial_prefix, start_no: '1', count: '1', organization_id: '' });
      onClose();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
    } finally {
      setBusy(false);
    }
  });

  return (
    <FormDialogFrame
      narrow
      open={open}
      title={t('batch.title', { owner: ownerName })}
      onSubmit={onSubmit}
      onClose={onClose}
      busy={busy}
      submitLabel={tc('action.add')}
    >
      <Controller
        name="serial_prefix"
        control={form.control}
        render={({ field, fieldState }) => (
          <TextField
            {...field}
            label={<HintLabel label={t(noun === 'asset' ? 'batch.prefixAsset' : 'batch.prefix')} hint={t('batch.prefixHelp')} />}
            required
            autoFocus
            error={!!fieldState.error}
            helperText={
              fieldState.error?.message ??
              // The way to the default stays on screen: it is a link, not an explanation.
              (defaultPrefix ? (
                <Trans
                  t={t}
                  i18nKey="batch.prefixDefaultHelp"
                  components={{ settingsLink: <Link component={RouterLink} to="/settings" /> }}
                />
              ) : undefined)
            }
          />
        )}
      />
      <Box sx={{ display: 'flex', gap: 1.5 }}>
        <Controller
          name="start_no"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={<HintLabel label={t('batch.startNo')} hint={t('batch.startNoHelp')} />}
              required
              fullWidth
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
            />
          )}
        />
        <Controller
          name="count"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('batch.count')}
              required
              fullWidth
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('batch.countHelp', { max: MAX_BATCH })}
              slotProps={{ htmlInput: { inputMode: 'numeric' } }}
            />
          )}
        />
      </Box>
      <Box data-testid="batch-preview">
        <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: 0.5 }}>
          {t(noun === 'asset' ? 'batch.previewAsset' : 'batch.preview', { count })}
        </Typography>
        <Stack direction="row" spacing={0.75} flexWrap="wrap" useFlexGap>
          {preview.map((serial, i) => (
            <Chip
              key={serial}
              variant="outlined"
              label={i === PREVIEW_HEAD ? `… ${serial}` : serial}

            />
          ))}
        </Stack>
      </Box>
      <Controller
        name="organization_id"
        control={form.control}
        render={({ field }) => (
          <OrganizationSelect
            organizations={orgs.organizations}
            value={field.value}
            onChange={(value) => field.onChange(value ?? '')}
          />
        )}
      />
    </FormDialogFrame>
  );
}
