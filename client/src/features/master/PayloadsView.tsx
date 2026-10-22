import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Chip,
  FormControlLabel,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import EditToggleBar from '../../components/master/EditToggleBar';
import PayloadInstancePanel from './PayloadInstancePanel';
import SuggestField from '../../components/master/SuggestField';
import { HANDLING_KINDS, LABEL_RULE_KINDS, asHandling, asLabelRule, handlingLabel, labelRuleLabel } from './payloadMeta';
import { SPEC_NUMBER_RE } from '../../components/CrudForm/schemaSpec';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { ApiError, type components } from '../../api/types';
import { SearchField } from '../../components/master/FilterField';
import { unitAdornment, withUnit } from '../../components/master/withUnit';
import { formatDate } from '../../lib/dateFormat';

type Payload = components['schemas']['Payload'];
type UpsertPayload = components['schemas']['UpsertPayload'];

interface PayloadFormValues {
  name: string;
  length_mm: string;
  width_mm: string;
  height_mm: string;
  weight_kg: string;
  volume_m3: string;
  material: string;
  handling: string;
  label_rule: string;
  handling_notes: string;
  instance_tracking: boolean;
}

const EMPTY_FORM: PayloadFormValues = {
  name: '',
  length_mm: '',
  width_mm: '',
  height_mm: '',
  weight_kg: '',
  volume_m3: '',
  material: '',
  handling: '',
  label_rule: '',
  handling_notes: '',
  instance_tracking: false,
};

/** Optional numeric input string to `number | null`. */
function optionalNumber(raw: string): number | null {
  const s = raw.trim();
  return s ? Number(s) : null;
}

/** Positive integers (mm) only, the same rule as the server's CHECK constraint. */
const DIM_RE = /^[1-9]\d*$/;
// Dimensions read and write in W, D, H order; D (depth) is the server's `length_mm`.
const DIM_KEYS = ['width_mm', 'length_mm', 'height_mm'] as const;

/** "400 x 300 x 150" (W x D x H); the unit is in the "Dimensions (mm)" label. Missing axes are skipped. */
function formatDims(p: Payload): string | null {
  const parts = DIM_KEYS.map((k) => p[k]).filter((v): v is number => v != null);
  return parts.length ? parts.join(' × ') : null;
}

/**
 * Payload master data view: pattern B, reference plus instance tiers.
 *
 * The list holds payload types. Picking a row shows the type's properties and its instances below.
 * Instance tracking matters only for types with `instance_tracking = true`; other types show a
 * note instead of the instance list.
 *
 * Runtime values (usage count, last location, last robot) are not master data and are not edited here.
 *
 * Editing happens in the card: "Edit" unlocks name, tracking, dimensions, weight, handling, label
 * rule, material, volume and notes, and the save bar closes it. The draft lives in the same `form`
 * as the add dialog, so opening the dialog discards a card draft.
 */
export default function PayloadsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Payload, UpsertPayload>('payloads');
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedPayload,
    selectedId,
    toggle: toggleSelected,
  } = useMasterDetailSelection(crud.items);

  const formSchema = useMemo(
    () =>
      z
        .object({
          name: z.string().trim().min(1, t('payloads.validation.required')),
          length_mm: z.string(),
          width_mm: z.string(),
          height_mm: z.string(),
          weight_kg: z.string(),
          volume_m3: z.string(),
          material: z.string(),
          handling: z.string(),
          label_rule: z.string(),
          handling_notes: z.string(),
          instance_tracking: z.boolean(),
        })
        .superRefine((values, ctx) => {
          for (const key of ['weight_kg', 'volume_m3'] as const) {
            const s = values[key].trim();
            if (s && !SPEC_NUMBER_RE.test(s)) {
              ctx.addIssue({ code: 'custom', path: [key], message: t('payloads.validation.number') });
            }
          }
          for (const key of DIM_KEYS) {
            const s = values[key].trim();
            if (s && !DIM_RE.test(s)) {
              ctx.addIssue({ code: 'custom', path: [key], message: t('payloads.validation.dimension') });
            }
          }
        }),
    [t],
  );

  const form = useForm<PayloadFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // Tracking setting when editing started: turning it off hides existing instances from the list
  // (they are not deleted), so a warning is shown.
  const [originalTracking, setOriginalTracking] = useState(false);

  const resetForm = useCallback(
    (data: Payload | null) => {
      setOriginalTracking(data?.instance_tracking ?? false);
      form.reset({
        name: data?.name ?? '',
        length_mm: data?.length_mm != null ? String(data.length_mm) : '',
        width_mm: data?.width_mm != null ? String(data.width_mm) : '',
        height_mm: data?.height_mm != null ? String(data.height_mm) : '',
        weight_kg: data?.weight_kg != null ? String(data.weight_kg) : '',
        volume_m3: data?.volume_m3 != null ? String(data.volume_m3) : '',
        material: data?.material ?? '',
        handling: data?.handling ?? '',
        label_rule: data?.label_rule ?? '',
        handling_notes: data?.handling_notes ?? '',
        instance_tracking: data?.instance_tracking ?? false,
      });
    },
    [form],
  );
  // The dialog handles only create and delete confirmation; editing happens in the card.
  const edit = useCrudEditDialog<Payload, UpsertPayload>(crud, resetForm);

  // Inline card editing: the draft lives in the same `form`, and "Save" sends the PUT.
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selectedPayload && editingFor === selectedPayload.id;
  const startEdit = () => {
    if (!selectedPayload || !canWrite) return;
    resetForm(selectedPayload);
    setEditingFor(selectedPayload.id);
  };
  const cancelEdit = () => setEditingFor(null);
  const openCreate = () => {
    setEditingFor(null);
    edit.openCreate();
  };

  const trackingNow = useWatch({ control: form.control, name: 'instance_tracking' });
  const trackingTurnedOff = editing && originalTracking && !trackingNow;

  const bodyOf = (values: PayloadFormValues): UpsertPayload => ({
    name: values.name,
    length_mm: optionalNumber(values.length_mm),
    width_mm: optionalNumber(values.width_mm),
    height_mm: optionalNumber(values.height_mm),
    weight_kg: optionalNumber(values.weight_kg),
    volume_m3: optionalNumber(values.volume_m3),
    material: values.material.trim() || null,
    // Combo values are codes and empty means none; stored values were normalized to codes, so no free text reaches the form.
    handling: asHandling(values.handling),
    label_rule: asLabelRule(values.label_rule),
    handling_notes: values.handling_notes.trim() || null,
    instance_tracking: values.instance_tracking,
  });
  const saveInline = form.handleSubmit(async (values) => {
    if (!selectedPayload) return;
    setInlineSaving(true);
    try {
      // Optimistic locking: write with the ETag only when the server row still matches the row the card showed.
      const { data, etag } = await crud.getForEdit(selectedPayload.id);
      if (data.updated_at !== selectedPayload.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      // The card does not edit drive limits or tags; the PUT replaces the whole row, so they go back as read.
      await crud.update(
        selectedPayload.id,
        { ...bodyOf(values), cog_height_mm: data.cog_height_mm, drive_limits: data.drive_limits, tag_ids: data.tag_ids },
        etag,
      );
      setEditingFor(null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
      }
    } finally {
      setInlineSaving(false);
    }
  });

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // The list shows only what is needed to pick a row (left 452 px): name, dimensions (mm), weight (kg).
  // Material and creation date are read after picking, in the detail property grid.
  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('payloads.columns.name'), flex: 1, minWidth: 140 },
      // Dimensions and weight are separate columns; the unit sits in the column header, not the value.
      {
        field: '_dims',
        headerName: t('payloads.columns.dimensions'),
        width: 130,
        sortable: false,
        valueGetter: (_v, row) => formatDims(row as Payload),
        renderCell: (params) => (
          <Typography variant="caption" color="text.secondary" noWrap sx={{ fontVariantNumeric: 'tabular-nums' }}>
            {String(params.value ?? '') || '—'}
          </Typography>
        ),
      },
      {
        field: 'weight_kg',
        headerName: t('payloads.columns.weight'),
        width: 90,
        align: 'right',
        headerAlign: 'right',
        renderCell: (params) => (
          <Typography variant="caption" color="text.secondary" sx={{ fontVariantNumeric: 'tabular-nums' }}>
            {params.value != null ? String(params.value) : '—'}
          </Typography>
        ),
      },
      // No instance tracking column (the action column must fit in 452 px); the detail header chip shows it.
    ],
    [t],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    await edit.submit(bodyOf(values));
  });

  /** Input for a property cell while editing, with the same label and position as in read mode. */
  const numberEditor = (name: 'weight_kg' | 'volume_m3', label: string, unit: string) => (
    <Controller
      name={name}
      control={form.control}
      render={({ field, fieldState }) => (
        <TextField
          {...field}
          fullWidth
          label={label}
          error={!!fieldState.error}
          helperText={fieldState.error?.message}
          slotProps={{ htmlInput: { inputMode: 'decimal' }, input: { endAdornment: unitAdornment(unit) } }}
        />
      )}
    />
  );
  // Handling and label rule are closed vocabularies (ADR-074): combo only, no custom entry. Stored values are codes (`payloadMeta`).
  const kindEditor = (name: 'handling' | 'label_rule', label: string, kinds: readonly string[], render: (code: string) => string | null) => (
    <Controller
      name={name}
      control={form.control}
      render={({ field }) => (
        <TextField
          select
          fullWidth
          label={label}
          value={field.value}
          onChange={(event) => field.onChange(event.target.value)}
          inputProps={{ 'data-testid': `payload-${name === 'handling' ? 'handling' : 'label-rule'}` }}
        >
          <MenuItem value="">
            <em>{tc('pickOrType.none')}</em>
          </MenuItem>
          {kinds.map((code) => (
            <MenuItem key={code} value={code}>
              {render(code)}
            </MenuItem>
          ))}
        </TextField>
      )}
    />
  );
  const handlingEditor = () => kindEditor('handling', t('payloads.form.handling'), HANDLING_KINDS, (code) => handlingLabel(t, code));
  const labelRuleEditor = () => kindEditor('label_rule', t('payloads.form.labelRule'), LABEL_RULE_KINDS, (code) => labelRuleLabel(t, code));
  /** Dimensions W, D, H: one field per axis plus a unit cell. The add dialog and card editing share this layout. */
  const dimsEditor = (
    <Box sx={{ display: 'flex', gap: 1.5, maxWidth: 560 }}>
      {DIM_KEYS.map((key) => (
        <Controller
          key={key}
          name={key}
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              {...withUnit(t(`payloads.form.${key}`), { htmlInput: { inputMode: 'numeric' } })}
              fullWidth
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
            />
          )}
        />
      ))}
    </Box>
  );
  const suggestEditor = (name: 'material', label: string) => (
    <Controller
      name={name}
      control={form.control}
      render={({ field }) => (
        <SuggestField resource="payloads" field={name} value={field.value} onChange={field.onChange} label={label} />
      )}
    />
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('payloads.detail.placeholderTitle'),
        }}
        list={
          <CrudTable
            title={t('payloads.title')}
            titleAdornment={<PageGuide page="payloads" />}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={toggleSelected}
            selectedRowId={selectedId}
            toolbarSlot={
              <SearchField placeholder={t('payloads.filterPlaceholder')} onChange={onNameFilterChange} />
            }
            onAdd={canWrite ? openCreate : undefined}
            // Editing happens in the card (header "Edit"); list rows only offer delete.
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            deleteBlockedReason={(row) =>
              row.is_system
                ? t('common.deleteBlocked.system')
                : row.instance_count > 0
                  ? t('common.deleteBlocked.instances', { count: row.instance_count })
                  : null
            }
          />
        }
        detail={
          selectedPayload ? (
        <MasterDetailShell
          title={selectedPayload.name}
          // Tracking shows as one chip next to the title.
          titleAdornment={
            !editing ? (
              <Chip
                variant="outlined"
                label={t(selectedPayload.instance_tracking ? 'payloads.tracking.on' : 'payloads.tracking.off')}
              />
            ) : undefined
          }
          headerEditor={
            editing ? (
              // Name plus tracking switch, edited in the header where the chip stood.
              <Stack direction="row" spacing={1.5} alignItems="center">
                <Controller
                  name="name"
                  control={form.control}
                  render={({ field, fieldState }) => (
                    <TextField
                      {...field}
                      fullWidth
                      required
                      label={t('payloads.form.name')}
                      error={!!fieldState.error}
                      helperText={fieldState.error?.message}
                    />
                  )}
                />
                <Controller
                  name="instance_tracking"
                  control={form.control}
                  render={({ field }) => (
                    <FormControlLabel
                      sx={{ flex: 'none', mr: 0 }}
                      control={<Switch checked={field.value} onChange={(e) => field.onChange(e.target.checked)} />}
                      label={<Typography variant="body2">{t('payloads.form.instanceTracking')}</Typography>}
                    />
                  )}
                />
              </Stack>
            ) : undefined
          }
          editing={editing}
          onEdit={canWrite ? startEdit : undefined}
          footer={
            editing ? (
              <EditToggleBar onCancel={cancelEdit} onSave={() => void saveInline()} saving={inlineSaving} />
            ) : undefined
          }
          attributes={[
            // Order: dimensions, weight, handling, label rule, then material, volume and creation date. While
            // editing, dimensions move to the full-width row below (the grid cell is too narrow for per-axis units).
            ...(editing ? [] : [{ label: t('payloads.detail.dimensions'), value: formatDims(selectedPayload) }]),
            {
              label: t('payloads.detail.weight'),
              value: selectedPayload.weight_kg != null ? `${selectedPayload.weight_kg} kg` : null,
              editor: editing ? numberEditor('weight_kg', t('payloads.form.weight'), 'kg') : undefined,
            },
            {
              label: t('payloads.detail.handling'),
              value: handlingLabel(t, selectedPayload.handling),
              editor: editing ? handlingEditor() : undefined,
            },
            {
              label: t('payloads.detail.labelRule'),
              value: labelRuleLabel(t, selectedPayload.label_rule),
              editor: editing ? labelRuleEditor() : undefined,
            },
            {
              label: t('payloads.detail.material'),
              value: selectedPayload.material,
              editor: editing ? suggestEditor('material', t('payloads.form.material')) : undefined,
            },
            {
              label: t('payloads.detail.volume'),
              value: selectedPayload.volume_m3 != null ? `${selectedPayload.volume_m3} m³` : null,
              editor: editing ? numberEditor('volume_m3', t('payloads.form.volume'), 'm³') : undefined,
            },
            {
              label: t('payloads.columns.createdAt'),
              value: formatDate(selectedPayload.created_at),
            },
          ]}
          extra={
            editing ? (
              <Stack spacing={1.5}>
                {dimsEditor}
                <Controller
                  name="handling_notes"
                  control={form.control}
                  render={({ field }) => (
                    <TextField {...field} label={t('payloads.form.handlingNotes')} multiline minRows={2} />
                  )}
                />
                {/* Turning tracking off hides registered instances from the screen (the server keeps them); warn before saving. */}
                {trackingTurnedOff && (
                  <Alert severity="warning" icon={false} sx={{ py: 0.5 }}>
                    <Typography variant="caption">{t('payloads.form.trackingOffWarning')}</Typography>
                  </Alert>
                )}
              </Stack>
            ) : selectedPayload.handling_notes ? (
              <Typography variant="body2" color="text.secondary">
                {selectedPayload.handling_notes}
              </Typography>
            ) : null
          }
        >
          {selectedPayload.instance_tracking ? (
            <PayloadInstancePanel
              key={selectedPayload.id}
              payload={selectedPayload}
              canWrite={canWrite}
            />
          ) : (
            // Untracked type: one line of text where the instance list would be.
            <Typography variant="body2" sx={{ py: 2, textAlign: 'center', color: 'probe.textFaint' }}>
              {t('payloads.instances.notTracked')}
            </Typography>
          )}
        </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('payloads.form.createTitle')}
        editTitle={t('payloads.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('payloads.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        {dimsEditor}
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="weight_kg"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('payloads.form.weight'))}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          <Controller
            name="volume_m3"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('payloads.form.volume'))}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
        </Box>
        <Controller
          name="material"
          control={form.control}
          render={({ field }) => (
            <SuggestField
              resource="payloads"
              field="material"
              value={field.value}
              onChange={field.onChange}
              label={t('payloads.form.material')}
            />
          )}
        />
        {handlingEditor()}
        {labelRuleEditor()}
        <Controller
          name="handling_notes"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} label={t('payloads.form.handlingNotes')} multiline minRows={2} />
          )}
        />
        <Controller
          name="instance_tracking"
          control={form.control}
          render={({ field }) => (
            <FormControlLabel
              control={<Switch checked={field.value} onChange={(e) => field.onChange(e.target.checked)} />}
              label={t('payloads.form.instanceTracking')}
            />
          )}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
