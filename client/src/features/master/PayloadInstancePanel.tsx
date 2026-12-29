import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, MenuItem, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { EditLocation, SwapHoriz, WarningAmber as WarningIcon } from '../../components/icons';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import BatchCreateDialog from '../../components/master/BatchCreateDialog';
import TypeSwapDialog, { type SwapOption } from '../../components/master/TypeSwapDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useCountDrift } from '../../hooks/useCountDrift';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';
import type { EveryField } from '../../api/everyField';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizationLabel, useOrganizations } from './useOrganizations';
import { useBatchPrefix } from '../settings/useSettings';
import { handlingLabel } from './payloadMeta';
import { formatDate, formatDateTime } from '../../lib/dateFormat';
import { systemName } from '../../lib/systemNames';
import { actionColumnWidth, fitColumns, useElementWidth } from './useElementWidth';
import CountChip from '../../components/CountChip';
import CorrectTrackingDialog from './CorrectTrackingDialog';
import { placeWord } from './payloadPlace';
import { usePlaceNames } from './usePlaceNames';

type Payload = components['schemas']['Payload'];
type PayloadInstance = components['schemas']['PayloadInstance'];
type UpsertPayloadInstance = components['schemas']['UpsertPayloadInstance'];

/** Instance states settable at registration; runtime transitions (use, depletion) are updated by operations. */
const STATES = ['Active', 'Quarantined', 'Retired'] as const;

/** `max_usage` is an int32 on the server, unlike the equipment spec rule that allows decimals and negatives. */
const COUNT_RE = /^\d+$/;
const INT32_MAX = 2_147_483_647;

/** Columns dropped first when the card is narrow, in this order. The state goes last: a quarantined unit has to show. */
const NARROW_DROP = ['created_at', 'organization_id', 'state'];

interface InstanceFormValues {
  serial_number: string;
  state: string;
  max_usage: string;
  /** Organization label; it attaches to instances only, since the payload type is a vendor catalogue entry (ADR-030). */
  organization_id: string;
}

const EMPTY_FORM: InstanceFormValues = {
  serial_number: '',
  state: 'Active',
  max_usage: '',
  organization_id: '',
};

/**
 * Payload instances of the selected type (`payload_id` filter), the instance tier of pattern B.
 *
 * The form edits registration data only: serial number, state, maximum usage and organization. Where a
 * unit is and how often it was used follow from what the fleets tell of the payloads they identify; a
 * person corrects them apart from the form, and that is audited. See ADR-115.
 */
export default function PayloadInstancePanel({
  payload,
  canWrite,
  namedByTab,
}: {
  payload: Payload;
  canWrite: boolean;
  /**
   * Set when the card's tab already names this list with its count: the list drops its own title and
   * count, asks the parent to re-read when its count moves so the tab stays true, and puts its add
   * button in `addSlot` on the tab row.
   */
  namedByTab?: { count: number; onCountDrift: () => void; addSlot: HTMLElement | null };
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const crud = useCrudResource<PayloadInstance, UpsertPayloadInstance>('payload-instances', {
    filters: { payload_id: payload.id },
  });
  const grid = useCrudGridModels(crud);
  useCountDrift(
    {
      total: crud.total,
      loading: crud.loading,
      narrowed: crud.narrowed,
      failed: crud.listError !== null,
      known: namedByTab?.count,
    },
    namedByTab?.onCountDrift,
  );
  const [boxRef, boxWidth] = useElementWidth();

  // Swap type (ADR-069): candidates are the other types that track instances. A generic type is a
  // candidate only while this instance is still on a generic type (real to generic is also rejected by
  // the server with 409). Read when the dialog opens.
  const [swapFor, setSwapFor] = useState<PayloadInstance | null>(null);
  const [swapOptions, setSwapOptions] = useState<SwapOption[]>([]);
  const [swapBusy, setSwapBusy] = useState(false);
  const openSwap = useCallback(
    async (row: PayloadInstance) => {
      setSwapFor(row);
      setSwapOptions([]);
      try {
        const candidates = await fetchAllPages<Payload>('/payloads', {
          sort: 'name:asc',
          filters: { instance_tracking: true },
        });
        setSwapOptions(
          candidates
            .filter((p) => p.id !== payload.id && (!p.is_system || payload.is_system))
            .map((p) => ({
              id: p.id,
              name: systemName(t, p.name, p.is_system),
              generic: p.is_system,
              meta: [
                p.length_mm != null && p.width_mm != null && p.height_mm != null
                  ? `${p.width_mm} × ${p.length_mm} × ${p.height_mm} mm`
                  : null,
                p.weight_kg != null ? `${p.weight_kg} kg` : null,
                handlingLabel(t, p.handling),
              ]
                .filter(Boolean)
                .join(' · '),
            })),
        );
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      }
    },
    [payload, dispatch, tc, t],
  );
  const applySwap = useCallback(
    async (payloadId: string) => {
      if (!swapFor) return;
      setSwapBusy(true);
      try {
        await apiClient.put<PayloadInstance>(`/payload-instances/${swapFor.id}/type`, { payload_id: payloadId });
        const target = swapOptions.find((o) => o.id === payloadId)?.name ?? payloadId;
        dispatch(
          notificationEnqueued(t('payloads.instances.swap.done', { serial: swapFor.serial_number, type: target }), 'success'),
        );
        setSwapFor(null);
        // This panel lists only the current type's instances; the swapped instance moves to the new type's list.
        crud.refresh();
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      } finally {
        setSwapBusy(false);
      }
    },
    [swapFor, swapOptions, crud, dispatch, t, tc],
  );

  const [correcting, setCorrecting] = useState<{ row: PayloadInstance; etag: string | null } | null>(null);
  const openCorrect = useCallback(
    async (id: string) => {
      try {
        // Read again: the fleets may have moved or used the unit since the list was loaded.
        const { data, etag } = await apiClient.getWithMeta<PayloadInstance>(`/payload-instances/${id}`);
        setCorrecting({ row: data, etag });
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      }
    },
    [dispatch, tc],
  );
  const names = usePlaceNames(correcting !== null || crud.items.some((row) => row.place_kind !== 'unknown'));

  const formSchema = useMemo(
    () =>
      z
        .object({
          serial_number: z.string().trim().min(1, t('payloads.instances.validation.serialRequired')),
          state: z.string(),
          max_usage: z.string(),
          organization_id: z.string(),
        })
        .superRefine((values, ctx) => {
          const s = values.max_usage.trim();
          if (!s) return;
          if (!COUNT_RE.test(s)) {
            ctx.addIssue({
              code: 'custom',
              path: ['max_usage'],
              message: t('payloads.instances.validation.integer'),
            });
          } else if (Number(s) > INT32_MAX) {
            ctx.addIssue({
              code: 'custom',
              path: ['max_usage'],
              message: t('payloads.instances.validation.tooLarge', { max: INT32_MAX }),
            });
          }
        }),
    [t],
  );
  const form = useForm<InstanceFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const resetForm = useCallback(
    (data: PayloadInstance | null) => {
      form.reset({
        serial_number: data?.serial_number ?? '',
        state: data?.state ?? 'Active',
        max_usage: data?.max_usage != null ? String(data.max_usage) : '',
        organization_id: data?.organization_id ?? '',
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<PayloadInstance, UpsertPayloadInstance>(crud, resetForm);
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  // Adding instances goes through the batch dialog (prefix, start number, quantity, organization); a
  // single instance is a quantity of 1. State and maximum usage are edited after creation.
  const [batchOpen, setBatchOpen] = useState(false);
  const defaultPrefix = useBatchPrefix('payload');

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'serial_number', headerName: t('payloads.instances.columns.serial'), flex: 1, minWidth: 110 },
      {
        field: 'organization_id',
        headerName: t('payloads.instances.columns.organization'),
        flex: 1,
        minWidth: 90,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
      {
        field: 'state',
        headerName: t('payloads.instances.columns.state'),
        width: 96,
        renderCell: (params) => (
          <Chip
            label={t(`payloads.instances.states.${String(params.value)}`, {
              defaultValue: String(params.value),
            })}
            variant="outlined"
          />
        ),
      },
      {
        field: 'created_at',
        headerName: t('payloads.instances.columns.registeredAt'),
        width: 110,
        valueFormatter: (value: string) => formatDate(value),
      },
      {
        field: 'usage_count',
        headerName: t('payloads.instances.columns.usage'),
        width: 104,
        align: 'right',
        headerAlign: 'right',
        renderCell: (params) => {
          const row = params.row as PayloadInstance;
          return (
            <Box sx={{ lineHeight: 1.25, py: 0.5 }}>
              <Typography variant="body2" noWrap sx={{ fontVariantNumeric: 'tabular-nums' }}>
                {row.max_usage == null ? row.usage_count : `${row.usage_count} / ${row.max_usage}`}
              </Typography>
              {row.max_usage_reached && (
                <Stack
                  direction="row"
                  spacing={0.4}
                  alignItems="center"
                  justifyContent="flex-end"
                  data-max-usage-reached
                  sx={{ color: 'probe.warningText' }}
                >
                  <WarningIcon sx={{ fontSize: 12 }} />
                  <Typography variant="caption" noWrap sx={{ fontWeight: 700 }}>
                    {t('payloads.instances.maxReached')}
                  </Typography>
                </Stack>
              )}
            </Box>
          );
        },
      },
      {
        field: '_location',
        headerName: t('payloads.instances.columns.location'),
        // Wide enough for the time to show to its minute.
        flex: 1.5,
        minWidth: 160,
        sortable: false,
        filterable: false,
        renderCell: (params) => {
          const row = params.row as PayloadInstance;
          const place = placeWord(t, row, names.robotName);
          const site = row.place_solution_id ? names.solutionName(row.place_solution_id) : null;
          const at = row.last_tracked_at;
          return (
            <Box sx={{ lineHeight: 1.25, py: 0.5 }}>
              <Typography variant="body2" noWrap color={place ? 'text.primary' : 'probe.textFaint'} title={[place, site].filter(Boolean).join(' · ') || undefined}>
                {place ?? t('payloads.instances.columns.locationUnknown')}
              </Typography>
              {at && (
                <Typography variant="caption" color="text.secondary" noWrap display="block">
                  {t('payloads.instances.columns.locationSeenAt', { time: formatDateTime(at) })}
                </Typography>
              )}
            </Box>
          );
        },
      },
    ],
    [t, orgLabel, names],
  );
  // Row actions: correct, swap, edit, delete (write permission).
  const visibleColumns = useMemo(
    () => fitColumns(columns, boxWidth - 2, NARROW_DROP, actionColumnWidth(canWrite ? 4 : 0)),
    [columns, boxWidth, canWrite],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    // The fields the server takes for older clients and never stores are left out.
    const body: EveryField<
      UpsertPayloadInstance,
      'usage_count' | 'last_known_zone_id' | 'last_robot_id' | 'last_tracked_at'
    > = {
      payload_id: payload.id,
      serial_number: values.serial_number,
      state: values.state,
      max_usage: values.max_usage.trim() ? Number(values.max_usage) : null,
      organization_id: values.organization_id || null,
    };
    await edit.submit(body);
  });

  return (
    <Box ref={boxRef}>
      <CrudTable
        header={
          namedByTab ? undefined : (
            <Stack direction="row" alignItems="center" spacing={1}>
              <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
                {t('payloads.instances.title')}
              </Typography>
              <CountChip count={crud.total} />
            </Stack>
          )
        }
        columns={visibleColumns}
        rows={crud.items}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onAdd={canWrite ? () => setBatchOpen(true) : undefined}
        addSlot={namedByTab?.addSlot}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
        rowActionCount={2}
        rowActions={
          canWrite
            ? (row) => (
                // Gray, as secondary actions.
                <>
                  <RowIconButton
                    title={t('payloads.instances.correct.title')}
                    tooltip={`${t('payloads.instances.correct.title')} — ${t('payloads.instances.correct.tip')}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      void openCorrect(row.id);
                    }}
                  >
                    <EditLocation />
                  </RowIconButton>
                  <RowIconButton
                    title={t('payloads.instances.swap.action')}
                    tooltip={`${t('payloads.instances.swap.action')} — ${t('payloads.instances.swap.tip')}`}
                    onClick={(e) => {
                      e.stopPropagation();
                      void openSwap(row);
                    }}
                  >
                    <SwapHoriz />
                  </RowIconButton>
                </>
              )
            : undefined
        }
      />

      <BatchCreateDialog
        // The prefix default can arrive after the first render; re-create the dialog when it changes.
        key={defaultPrefix ?? ''}
        open={batchOpen}
        onClose={() => setBatchOpen(false)}
        onCreated={() => crud.refresh()}
        resource="payload-instances"
        ownerKey="payload_id"
        ownerId={payload.id}
        ownerName={systemName(t, payload.name, payload.is_system)}
        defaultPrefix={defaultPrefix}
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('payloads.instances.form.createTitle', { type: systemName(t, payload.name, payload.is_system) })}
        editTitle={t('payloads.instances.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="serial_number"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('payloads.instances.form.serial')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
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
        <Controller
          name="state"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} select label={t('payloads.instances.form.state')}>
              {STATES.map((s) => (
                <MenuItem key={s} value={s}>
                  {t(`payloads.instances.states.${s}`, { defaultValue: s })}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="max_usage"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('payloads.instances.form.maxUsage')}
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('payloads.instances.form.maxUsageHelp')}
            />
          )}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} targetName={(row) => row.serial_number} />

      {correcting && (
        <CorrectTrackingDialog
          row={correcting.row}
          etag={correcting.etag}
          names={names}
          onClose={() => setCorrecting(null)}
          onDone={(row) => {
            setCorrecting(null);
            dispatch(notificationEnqueued(t('payloads.instances.correct.done', { serial: row.serial_number }), 'success'));
            crud.refresh();
          }}
        />
      )}

      <TypeSwapDialog
        open={swapFor !== null}
        title={t('payloads.instances.swap.title')}
        subtitle={t('payloads.instances.swap.subtitle', { serial: swapFor?.serial_number ?? '' })}
        note={t('payloads.instances.swap.note')}
        emptyText={t('payloads.instances.swap.empty')}
        pickLabel={t('payloads.instances.swap.pick')}
        applyLabel={t('payloads.instances.swap.apply')}
        options={swapOptions}
        busy={swapBusy}
        onClose={() => setSwapFor(null)}
        onApply={(id) => void applySwap(id)}
      />
    </Box>
  );
}
