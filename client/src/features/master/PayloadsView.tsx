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
import HintLabel from '../../components/master/HintLabel';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { ApiError, type components } from '../../api/types';
import type { EveryField } from '../../api/everyField';
import { SearchField } from '../../components/master/FilterField';
import { unitAdornment, withUnit } from '../../components/master/withUnit';
import { formatDate } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';
import { systemName, withNameSearch } from '../../lib/systemNames';
import { AddBandButton, AxisValuesField, BandsField, DriveCell, DriveLimitsTable, DriveSection } from './DriveLimitsParts';
import {
  type DeclaredDraft,
  type DraftErrors,
  computeDriveLimits,
  declaredFromDraft,
  declaredOf,
  draftOf,
  loadInputOf,
  robotInputOf,
} from './driveLimits';
import { isFixedKind, robotKindOf } from './robotKind';
import { NO_ROWS, usePairLimits, usePayloadTags, useRobotModels } from './useDriveRows';
import {
  answersOf,
  LADEN_CANCELS,
  ON_MISMATCHES,
  useRunningPolicies,
  type LadenCancel,
  type OnMismatch,
} from './useRunningPolicies';

type Payload = components['schemas']['Payload'];
type UpsertPayload = components['schemas']['UpsertPayload'];

interface PayloadFormValues {
  name: string;
  length_mm: string;
  width_mm: string;
  height_mm: string;
  weight_kg: string;
  volume_m3: string;
  max_exposure_secs: string;
  /** Empty = the solution policy's answer. */
  on_cancel: LadenCancel | '';
  /** Empty = the solution policy's answer. Shown for a tracked type only, as `carry_unread` is; kept as stored otherwise. */
  on_mismatch: OnMismatch | '';
  carry_unread: boolean;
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
  max_exposure_secs: '',
  on_cancel: '',
  on_mismatch: '',
  carry_unread: false,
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
/** The longest exposure limit the server's int32 column holds, s. */
const MAX_EXPOSURE_SECS = 2_147_483_647;
// Dimensions read and write in W, D, H order; D (depth) is the server's `length_mm`.
const DIM_KEYS = ['width_mm', 'length_mm', 'height_mm'] as const;

/** What the drive tab edits beside the form: centre of gravity, tags and pinned numbers. */
interface DriveDraft {
  cog: string;
  tagIds: string[];
  declared: DeclaredDraft;
}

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
 * Below the properties two tabs share the card: the instances, and the drive limits the type brings
 * (centre of gravity, tags, pinned numbers, bands) with what they come to on a robot model. One
 * "Edit" covers both tabs, and one save writes the whole row. See ADR-099.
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
          max_exposure_secs: z.string(),
          on_cancel: z.enum(['', ...LADEN_CANCELS]),
          on_mismatch: z.enum(['', ...ON_MISMATCHES]),
          carry_unread: z.boolean(),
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
          const exposure = values.max_exposure_secs.trim();
          if (exposure && !(DIM_RE.test(exposure) && Number(exposure) <= MAX_EXPOSURE_SECS)) {
            ctx.addIssue({ code: 'custom', path: ['max_exposure_secs'], message: t('payloads.validation.exposure') });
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
        max_exposure_secs: data?.max_exposure_secs != null ? String(data.max_exposure_secs) : '',
        on_cancel: data?.on_cancel ?? '',
        on_mismatch: data?.on_mismatch ?? '',
        carry_unread: data?.carry_unread ?? false,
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
  const [driveDraft, setDriveDraft] = useState<DriveDraft | null>(null);
  const [driveErrors, setDriveErrors] = useState<{ cog: boolean; declared: DraftErrors | null }>({ cog: false, declared: null });
  const editing = !!selectedPayload && editingFor === selectedPayload.id && driveDraft !== null;
  const startEdit = () => {
    if (!selectedPayload || !canWrite) return;
    resetForm(selectedPayload);
    setDriveDraft({
      cog: selectedPayload.cog_height_mm != null ? String(selectedPayload.cog_height_mm) : '',
      tagIds: [...selectedPayload.tag_ids],
      declared: draftOf(declaredOf(selectedPayload.drive_limits)),
    });
    setDriveErrors({ cog: false, declared: null });
    setEditingFor(selectedPayload.id);
  };
  const cancelEdit = () => {
    setEditingFor(null);
    setDriveDraft(null);
  };

  // The tab below the properties, per payload: picking another payload opens its instances.
  const [tabFor, setTabFor] = useState<{ id: string; tab: string } | null>(null);
  const tab = selectedPayload && tabFor?.id === selectedPayload.id ? tabFor.tab : 'instances';
  // The end of the tab row, where the instances tab puts its add button (next to the tab that names
  // the list, rather than on a row of its own under it).
  const [tabAction, setTabAction] = useState<HTMLElement | null>(null);

  const policies = useRunningPolicies();
  const tags = usePayloadTags();
  const models = useRobotModels();
  // Only a model that drives has drive limits to preview.
  const drivingModels = useMemo(() => models.filter((m) => !isFixedKind(robotKindOf(m.robot_kind))), [models]);
  const [previewModelId, setPreviewModelId] = useState<string | null>(null);
  const previewModel = drivingModels.find((m) => m.id === previewModelId) ?? drivingModels[0] ?? null;
  const pairs = usePairLimits(previewModel?.id ?? null) ?? NO_ROWS;
  const openCreate = () => {
    setEditingFor(null);
    edit.openCreate();
  };

  const trackingNow = useWatch({ control: form.control, name: 'instance_tracking' });
  const trackingTurnedOff = editing && originalTracking && !trackingNow;

  // While editing, the preview works on the values not yet saved: whoever changes a number sees at
  // once what the robot would drive by. Values the server would refuse are left out of it.
  const watched = useWatch({ control: form.control });
  const previewOutcome = useMemo(() => {
    if (!selectedPayload || !previewModel) return null;
    let shown: Payload = selectedPayload;
    if (editing && driveDraft) {
      const num = (raw: string | undefined, re: RegExp) => {
        const s = (raw ?? '').trim();
        return s && re.test(s) ? Number(s) : null;
      };
      shown = {
        ...selectedPayload,
        weight_kg: num(watched.weight_kg, SPEC_NUMBER_RE),
        length_mm: num(watched.length_mm, DIM_RE),
        width_mm: num(watched.width_mm, DIM_RE),
        height_mm: num(watched.height_mm, DIM_RE),
        cog_height_mm: num(driveDraft.cog, DIM_RE),
        tag_ids: driveDraft.tagIds,
        drive_limits: declaredFromDraft(driveDraft.declared).declared as unknown as Payload['drive_limits'],
      };
    }
    const pair = declaredOf(pairs.find((p) => p.payload_id === selectedPayload.id)?.drive_limits);
    return computeDriveLimits(robotInputOf(previewModel), loadInputOf(shown, tags, pair));
  }, [selectedPayload, previewModel, editing, driveDraft, watched, pairs, tags]);

  // The drive tab brings the three left out here.
  const bodyOf = (values: PayloadFormValues): EveryField<UpsertPayload, 'cog_height_mm' | 'drive_limits' | 'tag_ids'> => ({
    name: values.name,
    length_mm: optionalNumber(values.length_mm),
    width_mm: optionalNumber(values.width_mm),
    height_mm: optionalNumber(values.height_mm),
    weight_kg: optionalNumber(values.weight_kg),
    volume_m3: optionalNumber(values.volume_m3),
    max_exposure_secs: optionalNumber(values.max_exposure_secs),
    on_cancel: values.on_cancel || null,
    on_mismatch: values.on_mismatch || null,
    carry_unread: values.carry_unread,
    material: values.material.trim() || null,
    // Combo values are codes and empty means none; stored values were normalized to codes, so no free text reaches the form.
    handling: asHandling(values.handling),
    label_rule: asLabelRule(values.label_rule),
    handling_notes: values.handling_notes.trim() || null,
    instance_tracking: values.instance_tracking,
  });
  /** The drive draft as the server takes it, or `null` after marking what it cannot take. */
  const driveBody = () => {
    if (!driveDraft) return null;
    const cog = driveDraft.cog.trim();
    const cogBad = !!cog && !DIM_RE.test(cog);
    const { declared, errors } = declaredFromDraft(driveDraft.declared);
    if (cogBad || errors) {
      setDriveErrors({ cog: cogBad, declared: errors });
      setTabFor(selectedPayload ? { id: selectedPayload.id, tab: 'drive' } : null);
      return null;
    }
    return {
      cog_height_mm: cog ? Number(cog) : null,
      drive_limits: declared as unknown as UpsertPayload['drive_limits'],
      tag_ids: driveDraft.tagIds,
    };
  };
  const saveInline = form.handleSubmit(async (values) => {
    if (!selectedPayload) return;
    const drive = driveBody();
    if (!drive) return;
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
      await crud.update(selectedPayload.id, { ...bodyOf(values), ...drive }, etag);
      cancelEdit();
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

  const { setFilters } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    setFilters((prev) => withNameSearch(t, prev, value));
  });

  // The list shows only what is needed to pick a row (left 452 px): name, dimensions (mm), weight (kg).
  // Material and creation date are read after picking, in the detail property grid.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('payloads.columns.name'),
        flex: 1,
        minWidth: 140,
        valueGetter: (_v, row) => systemName(t, (row as Payload).name, (row as Payload).is_system),
      },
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
  const exposureEditor = () => (
    <Controller
      name="max_exposure_secs"
      control={form.control}
      render={({ field, fieldState }) => (
        <TextField
          {...field}
          fullWidth
          label={<HintLabel label={t('payloads.form.maxExposure')} hint={t('payloads.form.maxExposureHint')} />}
          placeholder={t('payloads.detail.noExposureLimit')}
          error={!!fieldState.error}
          helperText={fieldState.error?.message}
          slotProps={{
            inputLabel: { shrink: true },
            htmlInput: { inputMode: 'numeric' },
            input: { endAdornment: unitAdornment(t('payloads.form.seconds')) },
          }}
        />
      )}
    />
  );
  const onCancelLabel = t('detail.policies.options.payload_hold.on_cancel.label');
  const onCancelWord = (answer: LadenCancel) => t(`detail.policies.options.payload_hold.on_cancel.values.${answer}`);
  const onMismatchLabel = t('detail.policies.options.payload_hold.on_mismatch.label');
  const onMismatchWord = (answer: OnMismatch) => t(`detail.policies.options.payload_hold.on_mismatch.values.${answer}`);
  /** What the policy answers now, so that following it is not a choice made blind; `null` while no solution runs. */
  const policyNow = (words: string[]) =>
    words.length === 0
      ? null
      : words.length === 1
        ? t('payloads.form.policyNow', { answer: words[0] })
        : t('payloads.form.policyMixed');
  const onCancelNow = policyNow(answersOf(policies, 'payload_hold.on_cancel', LADEN_CANCELS).map(onCancelWord));
  const onMismatchNow = policyNow(answersOf(policies, 'payload_hold.on_mismatch', ON_MISMATCHES).map(onMismatchWord));
  const byPolicy = (now: string | null) => [t('payloads.form.byPolicy'), now].filter(Boolean).join(' · ');
  /** An answer the type gives above the solution policy; the empty choice leaves it to the policy. */
  const answerEditor = (
    name: 'on_cancel' | 'on_mismatch',
    label: string,
    hint: string,
    now: string | null,
    options: { value: string; label: string }[],
  ) => (
    <Controller
      name={name}
      control={form.control}
      render={({ field }) => (
        <TextField
          {...field}
          select
          fullWidth
          label={<HintLabel label={label} hint={hint} />}
          helperText={field.value === '' ? now : undefined}
          slotProps={{ inputLabel: { shrink: true }, select: { displayEmpty: true }, htmlInput: { 'aria-label': label } }}
        >
          <MenuItem value="">{t('payloads.form.byPolicy')}</MenuItem>
          {options.map((option) => (
            <MenuItem key={option.value} value={option.value}>
              {option.label}
            </MenuItem>
          ))}
        </TextField>
      )}
    />
  );
  const onCancelEditor = () =>
    answerEditor(
      'on_cancel',
      onCancelLabel,
      t('payloads.form.onCancelHint'),
      onCancelNow,
      LADEN_CANCELS.map((value) => ({ value, label: onCancelWord(value) })),
    );
  const onMismatchEditor = () =>
    answerEditor(
      'on_mismatch',
      onMismatchLabel,
      t('payloads.form.onMismatchHint'),
      onMismatchNow,
      ON_MISMATCHES.map((value) => ({ value, label: onMismatchWord(value) })),
    );
  const unreadWord = (carried: boolean) => t(carried ? 'payloads.form.unreadCarried' : 'payloads.form.unreadWaits');
  const unreadEditor = () => (
    <Controller
      name="carry_unread"
      control={form.control}
      render={({ field }) => (
        <TextField
          {...field}
          select
          fullWidth
          value={field.value ? 'carry' : 'wait'}
          onChange={(event) => field.onChange(event.target.value === 'carry')}
          label={<HintLabel label={t('payloads.form.unread')} hint={t('payloads.form.unreadHint')} />}
          slotProps={{ htmlInput: { 'aria-label': t('payloads.form.unread') } }}
        >
          <MenuItem value="wait">{unreadWord(false)}</MenuItem>
          <MenuItem value="carry">{unreadWord(true)}</MenuItem>
        </TextField>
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

  /**
   * The drive tab: what this payload brings to the limits a robot drives by carrying it, and what
   * they come to on a robot model. Most payloads only pick tags and leave the numbers empty.
   */
  const payloadDriveTab = (payload: Payload) => {
    const shown = declaredOf(payload.drive_limits);
    const draft = editing ? driveDraft : null;
    const patchDeclared = (patch: Partial<DeclaredDraft>) =>
      setDriveDraft((prev) => (prev ? { ...prev, declared: { ...prev.declared, ...patch } } : prev));
    const carried = tags.filter((tag) => payload.tag_ids.includes(tag.id));
    return (
      <Box data-testid="payload-drive-tab">
        <Box sx={{ display: 'grid', gridTemplateColumns: 'minmax(150px, 200px) 1fr', gap: 2.5, pb: 1.75 }}>
          <DriveCell label={t('driveLimits.payload.cog')}>
            {draft ? (
              <TextField
                {...withUnit(`${t('driveLimits.payload.cog')} (mm)`, { htmlInput: { inputMode: 'numeric' } })}
                value={draft.cog}
                onChange={(e) => setDriveDraft({ ...draft, cog: e.target.value })}
                error={driveErrors.cog}
                helperText={driveErrors.cog ? t('payloads.validation.dimension') : undefined}
              />
            ) : (
              <Typography sx={{ fontSize: fs.bodyStrong, color: payload.cog_height_mm != null ? 'text.primary' : 'probe.textFaint' }}>
                {payload.cog_height_mm != null ? `${payload.cog_height_mm} mm` : t('driveLimits.payload.cogHalf')}
              </Typography>
            )}
          </DriveCell>
          <DriveCell label={t('driveLimits.payload.tags')}>
            <Stack direction="row" useFlexGap sx={{ flexWrap: 'wrap', gap: 0.75 }} data-testid="payload-tags">
              {draft
                ? tags.map((tag) => {
                    const on = draft.tagIds.includes(tag.id);
                    return (
                      <Chip
                        key={tag.id}
                        label={tag.name}
                        color={on ? 'primary' : 'default'}
                        variant={on ? 'filled' : 'outlined'}
                        aria-pressed={on}
                        onClick={() =>
                          setDriveDraft({
                            ...draft,
                            tagIds: on ? draft.tagIds.filter((id) => id !== tag.id) : [...draft.tagIds, tag.id],
                          })
                        }
                      />
                    );
                  })
                : carried.map((tag) => <Chip key={tag.id} variant="outlined" label={tag.name} />)}
              {(draft ? tags.length === 0 : carried.length === 0) && (
                <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>{t('driveLimits.none')}</Typography>
              )}
            </Stack>
          </DriveCell>
        </Box>
        <DriveSection title={t('driveLimits.payload.pinned')}>
          <AxisValuesField
            testId="payload-pinned"
            values={shown.limits}
            draft={draft?.declared.limits}
            errors={driveErrors.declared?.limits}
            onChange={(key, value) => draft && patchDeclared({ limits: { ...draft.declared.limits, [key]: value } })}
          />
        </DriveSection>
        <DriveSection
          title={t('driveLimits.bands.title')}
          action={
            draft ? (
              <AddBandButton onClick={() => patchDeclared({ bands: [...draft.declared.bands, { low: '', high: '', accel: '' }] })} />
            ) : undefined
          }
        >
          <BandsField
            bands={shown.bands}
            draft={draft?.declared.bands}
            errors={driveErrors.declared?.bands}
            onChange={(bands) => patchDeclared({ bands })}
          />
        </DriveSection>
        <DriveLimitsTable
          pickLabel={t('driveLimits.table.pickRobotModel')}
          pickValue={previewModel?.id ?? ''}
          options={drivingModels.map((m) => ({ value: m.id, label: systemName(t, m.name, m.is_system) }))}
          onPick={setPreviewModelId}
          outcome={previewOutcome}
        />
      </Box>
    );
  };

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
          title={systemName(t, selectedPayload.name, selectedPayload.is_system)}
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
          tabs={{
            value: tab,
            onChange: (key) => setTabFor({ id: selectedPayload.id, tab: key }),
            placement: 'body',
            trailing: <Box ref={setTabAction} sx={{ display: 'flex', flex: 'none' }} />,
            items: [
              {
                key: 'instances',
                label: t('driveLimits.payload.tabInstances'),
                count: selectedPayload.instance_tracking ? selectedPayload.instance_count : undefined,
              },
              { key: 'drive', label: t('driveLimits.payload.tabDrive') },
            ],
          }}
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
              label: t('payloads.form.maxExposure'),
              hint: t('payloads.form.maxExposureHint'),
              value:
                selectedPayload.max_exposure_secs != null
                  ? `${selectedPayload.max_exposure_secs} ${t('payloads.form.seconds')}`
                  : t('payloads.detail.noExposureLimit'),
              editor: editing ? exposureEditor() : undefined,
            },
            {
              label: t('payloads.columns.createdAt'),
              value: formatDate(selectedPayload.created_at),
            },
            {
              label: onCancelLabel,
              hint: t('payloads.form.onCancelHint'),
              value: selectedPayload.on_cancel
                ? onCancelWord(selectedPayload.on_cancel)
                : byPolicy(onCancelNow),
              wide: true,
              editor: editing ? onCancelEditor() : undefined,
            },
            // Only a tracked type has its identifier read, so only there can it be wrong or unread.
            ...((editing ? trackingNow : selectedPayload.instance_tracking)
              ? [
                  {
                    label: onMismatchLabel,
                    hint: t('payloads.form.onMismatchHint'),
                    value: selectedPayload.on_mismatch
                      ? onMismatchWord(selectedPayload.on_mismatch)
                      : byPolicy(onMismatchNow),
                    wide: true,
                    editor: editing ? onMismatchEditor() : undefined,
                  },
                  {
                    label: t('payloads.form.unread'),
                    hint: t('payloads.form.unreadHint'),
                    value: unreadWord(selectedPayload.carry_unread),
                    wide: true,
                    editor: editing ? unreadEditor() : undefined,
                  },
                ]
              : []),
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
          {tab === 'drive' ? (
            payloadDriveTab(selectedPayload)
          ) : selectedPayload.instance_tracking ? (
            <PayloadInstancePanel
              key={selectedPayload.id}
              payload={selectedPayload}
              canWrite={canWrite}
              namedByTab={{ count: selectedPayload.instance_count, onCountDrift: crud.refresh, addSlot: tabAction }}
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
        {exposureEditor()}
        {onCancelEditor()}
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
        {trackingNow && onMismatchEditor()}
        {trackingNow && unreadEditor()}
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
