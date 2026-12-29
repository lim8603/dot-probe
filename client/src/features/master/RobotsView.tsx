import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { Link as RouterLink } from 'react-router-dom';
import { z } from 'zod';
import {
  Autocomplete,
  Box,
  Chip,
  FormControlLabel,
  FormHelperText,
  Link,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { CHOOSE_SELECT_SLOT_PROPS, chooseOption } from '../../components/master/chooseOption';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import CellArrayField from '../../components/master/CellArrayField';
import { SlotPlaceFold } from '../../components/master/SlotPlaceFields';
import PickOrTypeField from '../../components/master/PickOrTypeField';
import {
  type CellArray,
  EMPTY_CELL_ARRAY,
  LOAD_SLOT_LIMITS,
  acceptedPayloads,
  facesRefused,
  parseCellArray,
  resizeCellArray,
  serializeCellArray,
  singleLoadSlot,
  summarizeCellArray,
  updateCell,
} from '../../components/master/cellArray';
import SlotPayloadField, { type PayloadOption } from '../../components/master/SlotPayloadField';
import RobotInstancePanel from './RobotInstancePanel';
import RobotSettingsPanel from './RobotSettingsPanel';
import { draftOf as settingsDraftOf, refusedFields, settingsToSave, type RobotSettingsDraft, type SettingProblems } from './robotSettingsForm';
import { alarmsSet, type AlarmSet } from './alarmSettings';
import type { NamedRefusal } from './robotSettingsTypes';
import { chargersOf } from './chargeModels';
import { useChargerTypes } from './useChargerTypes';
import { useRobotAlarmCatalog } from './useRobotAlarmCatalog';
import { useRobotModelSettings, type SettingsVersion } from './useRobotModelSettings';
import { useSettingWords } from './useSettingWords';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { asStringArray, useCapabilityOptions } from './capabilityList';
import { normalizeChips } from '../../components/chips';
import { usePermission } from '../auth/usePermission';
import { ApiError, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import EditToggleBar from '../../components/master/EditToggleBar';
import { ManufacturerFilter, ManufacturerSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { ROBOT_KINDS, type RobotKind, drivesFor, isFixedKind, robotKindOf, useRobotCatalog } from './robotKind';
import { useBatchPrefix } from '../settings/useSettings';
import { FilterSelect, SearchField } from '../../components/master/FilterField';
import { MONO_FONT } from '../../theme/theme';
import { withUnit } from '../../components/master/withUnit';
import HintLabel from '../../components/master/HintLabel';
import { fs } from '../../theme/tokens';
import { systemName, withNameSearch } from '../../lib/systemNames';
import { formatDate } from '../../lib/dateFormat';
import { apiClient } from '../../api/client';
import type { EveryField } from '../../api/everyField';
import RobotDrivePanel from './RobotDrivePanel';
import { type RobotDriveDraft, type RobotDriveErrors, pairChanges, robotDriveBody, robotDriveDraftOf } from './driveLimits';
import { NO_ROWS, type PayloadLimits, usePairLimits, usePayloadTags, usePayloads } from './useDriveRows';

type RobotModel = components['schemas']['RobotModel'];
type UpsertRobotModel = components['schemas']['UpsertRobotModel'];
/** What the drive tab edits; `bodyOf` leaves it out and the save fills it in. */
type DriveFields =
  | 'drive_profile'
  | 'body_mass_kg'
  | 'support_width_mm'
  | 'deck_height_mm'
  | 'body_cog_height_mm'
  | 'stability_margin';

interface ModelFormValues {
  name: string;
  /** Manufacturer is an organization (see ADR-030): a registry reference, not a free string. */
  manufacturer_id: string;
  /** One of the seven kinds; its family decides the instance fields and the allowed drives. */
  /** Empty only in the add dialog, until a kind is chosen. */
  robot_kind: RobotKind | '';
  /** Drive, from the set the kind's family allows. Locked and empty for the fixed family. */
  drive: string;
  /** Multi-load; when off, the model has one load slot (no cell array). */
  multi_load: boolean;
  /** Capability list, edited as chips in a freeSolo Autocomplete. */
  capabilities: string[];
  /** Dimensions, payload and reach as strings, converted to numbers on submit (one field per axis; the unit is in the label). */
  width_mm: string;
  depth_mm: string;
  height_mm: string;
  max_payload_kg: string;
  reach_mm: string;
  /** Turning radius (mm); shown only for steering drives. Input to the promotion gate `turning_radius_fits`. */
  turning_radius_mm: string;
  battery: string;
  /** Runtime on a full charge and charge time (minutes); inputs to the promotion gate `battery_swap_enough`. */
  runtime_min: string;
  charge_time_min: string;
  /**
   * Path deviation limits (mm, degrees) the fleet hands to every robot of the model; driving kinds only.
   * The promotion gate `deviation_limits_set` refuses a driving model without them.
   */
  path_deviation_mm: string;
  heading_deviation_deg: string;
  /**
   * Tightest radius a curved link may bend to for the model (mm); driving kinds only. The promotion gate
   * `curves_above_radius_floor` refuses a curve tighter than the largest floor among the assigned models.
   */
  curve_radius_floor_mm: string;
  /** How far the model's safety fields reach past its body's sides (mm); driving kinds only. */
  field_side_margin_mm: string;
  /** How far its fields reach past the body the way it comes in to stand (mm); empty = the side margin. */
  field_front_margin_mm: string;
  comm: string;
  /** Serial prefix for this model; empty falls back to the global setting. */
  serial_prefix: string;
  payload_slots: CellArray;
  /** Capability parameters as raw JSON, an advanced field until a schema exists. Last field of the edit form. */
  capabilityParamsJson: string;
}

/** The floor a model has unless one is entered, as the server stores it. */
const DEFAULT_CURVE_RADIUS_FLOOR_MM = 50;

/** The side margin a model has unless one is entered, as the server stores it. */
const DEFAULT_FIELD_SIDE_MARGIN_MM = 300;

const EMPTY_FORM: ModelFormValues = {
  name: '',
  manufacturer_id: '',
  robot_kind: '',
  drive: '',
  multi_load: false,
  capabilities: [],
  width_mm: '',
  depth_mm: '',
  height_mm: '',
  max_payload_kg: '',
  reach_mm: '',
  turning_radius_mm: '',
  battery: '',
  runtime_min: '',
  charge_time_min: '',
  path_deviation_mm: '',
  heading_deviation_deg: '',
  curve_radius_floor_mm: String(DEFAULT_CURVE_RADIUS_FLOOR_MM),
  field_side_margin_mm: String(DEFAULT_FIELD_SIDE_MARGIN_MM),
  field_front_margin_mm: '',
  comm: '',
  serial_prefix: '',
  payload_slots: EMPTY_CELL_ARRAY,
  capabilityParamsJson: '{}',
};

const DIM_FIELDS = ['width_mm', 'depth_mm', 'height_mm'] as const;
const POSITIVE_INT_RE = /^[1-9]\d*$/;
const NON_NEGATIVE_RE = /^\d+(\.\d+)?$/;

function optionalInt(raw: string): number | null {
  const s = raw.trim();
  return s ? Number(s) : null;
}

function fmtDim(model: RobotModel): string | null {
  const dims = [model.width_mm, model.depth_mm, model.height_mm];
  if (dims.every((d) => d == null)) return null;
  return dims.map((d) => (d == null ? '—' : String(d))).join(' × ') + ' mm';
}

/**
 * What a model takes between its enabled slots, read as the fleet reads it: one slot naming
 * none takes any payload, and no usable slot carries nothing. See ADR-086.
 */
function AcceptedPayloads({ slots, payloads }: { slots: CellArray; payloads: readonly PayloadOption[] }) {
  const { t } = useTranslation('solution');
  const ids = acceptedPayloads(slots);
  const text =
    ids === null
      ? t('cellArray.anyPayload')
      : ids.length === 0
        ? t('robots.detail.carriesNone')
        : ids.map((id) => payloads.find((p) => p.id === id)?.name ?? id.slice(0, 8)).join(' · ');
  return <span data-testid="robot-accepted-payloads">{text}</span>;
}

/**
 * The charger types that charge a model, worked out from the lists the types carry: nothing is set
 * here, and each name leads to the type that says so. The units of a type tell one that is there from
 * one only in the catalogue.
 */
function ChargersOfModel({ modelId, chargers }: { modelId: string; chargers: ReturnType<typeof useChargerTypes> }) {
  const { t } = useTranslation('solution');
  if (!chargers.types) return chargers.failed ? <span data-model-chargers="unread">{t('robots.detail.chargersUnread')}</span> : null;
  const takers = chargersOf(modelId, chargers.types);
  if (takers.length === 0) {
    return (
      <Box component="span" data-model-chargers="none" sx={{ color: 'probe.warningText' }}>
        {t('robots.detail.chargersNone')}{' '}
        <Link component={RouterLink} to="/master/equipments">
          {t('robots.detail.chargersAdd')}
        </Link>
      </Box>
    );
  }
  return (
    <Stack component="span" direction="row" data-model-chargers="listed" sx={{ flexWrap: 'wrap', columnGap: 1.5, rowGap: 0.25 }}>
      {takers.map((type) => (
        <Link key={type.id} component={RouterLink} to={`/master/equipments?type=${type.id}`}>
          {t('robots.detail.chargerUnits', { name: systemName(t, type.name, type.is_system), units: type.instance_count })}
        </Link>
      ))}
    </Stack>
  );
}

/**
 * Robot master data view: models (reference tier) with their instances.
 *
 * The list holds models. Selecting one opens its card on the right: the factsheet (capability
 * chips, drive) and the instances of that model (`RobotInstancePanel`, filtered by
 * `model_id`). Both tiers reuse the shared CRUD frame.
 *
 * Kind is one combo of seven; the cell array appears only while "multi-load" is on (see ADR-066); drives come
 * from the kind's allowed set (locked for fixed); battery and comms are catalog combos with a
 * free-entry option; capability chips go last in the form. The three lists come from
 * `/robot-catalog`. Dimensions W/D/H, max payload, and reach (fixed family only). Live values are
 * never inlined here.
 *
 * "+ Add" is a narrow form with the three required fields (name, manufacturer, kind); the created
 * card then opens in edit mode for the rest.
 */
export default function RobotsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<RobotModel, UpsertRobotModel>('robot-models');
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedModel,
    selectedId,
    toggle: toggleSelected,
    select: selectModel,
  } = useMasterDetailSelection(crud.items);

  const formSchema = useMemo(() => {
    const positiveInt = z
      .string()
      .trim()
      .refine((v) => v === '' || POSITIVE_INT_RE.test(v), t('robots.validation.positive'));
    return z
      .object({
        name: z.string().trim().min(1, t('robots.validation.required')),
        manufacturer_id: z.string().trim().min(1, t('robots.validation.required')),
        robot_kind: z.enum([...ROBOT_KINDS, ''] as const).refine((v) => v !== '', t('robots.validation.required')),
        drive: z.string(),
        multi_load: z.boolean(),
        capabilities: z.array(z.string()),
        width_mm: positiveInt,
        depth_mm: positiveInt,
        height_mm: positiveInt,
        reach_mm: positiveInt,
        turning_radius_mm: positiveInt,
        runtime_min: positiveInt,
        charge_time_min: positiveInt,
        path_deviation_mm: positiveInt,
        heading_deviation_deg: positiveInt.refine(
          (v) => v === '' || Number(v) <= 180,
          t('robots.validation.headingRange'),
        ),
        curve_radius_floor_mm: positiveInt,
        field_side_margin_mm: z
          .string()
          .trim()
          .refine((v) => v === '' || (/^\d+$/.test(v) && Number(v) <= 1000), t('robots.validation.sideMarginRange')),
        field_front_margin_mm: z
          .string()
          .trim()
          .refine((v) => v === '' || (/^\d+$/.test(v) && Number(v) <= 5000), t('robots.validation.frontMarginRange')),
        max_payload_kg: z
          .string()
          .trim()
          .refine((v) => v === '' || NON_NEGATIVE_RE.test(v), t('robots.validation.nonNegative')),
        battery: z.string(),
        comm: z.string(),
        serial_prefix: z.string(),
        payload_slots: z.custom<CellArray>(),
        capabilityParamsJson: z.string(),
      })
      .superRefine((values, ctx) => {
        const slots = values.multi_load ? values.payload_slots : singleLoadSlot(values.payload_slots);
        const refused = slots.cells.find(facesRefused);
        if (refused) {
          ctx.addIssue({ code: 'custom', path: ['payload_slots'], message: t('cellArray.facesInvalidAt', { slot: refused.id }) });
        }
        const raw = values.capabilityParamsJson;
        if (!raw.trim()) return;
        let ok = false;
        try {
          const parsed: unknown = JSON.parse(raw);
          ok = typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed);
        } catch {
          ok = false;
        }
        if (!ok) {
          ctx.addIssue({
            code: 'custom',
            path: ['capabilityParamsJson'],
            message: t('robots.validation.json'),
          });
        }
      });
  }, [t]);

  const form = useForm<ModelFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });
  const kindInForm = useWatch({ control: form.control, name: 'robot_kind' });
  const manufacturerInForm = useWatch({ control: form.control, name: 'manufacturer_id' });
  // Nothing is chosen for the user: manufacturer and kind start empty and Add waits for both.
  const unchosen = [
    !manufacturerInForm ? t('organizations.field.manufacturerLabel') : null,
    !kindInForm ? t('robots.form.kind') : null,
  ].filter((name): name is string => name !== null);
  const createBlocked = unchosen.length ? tc('crud.chooseFirst', { fields: unchosen.join(' · ') }) : undefined;
  const multiLoadInForm = useWatch({ control: form.control, name: 'multi_load' });
  // The lists (kinds, drives, batteries, comms) come from the server catalog; the client keeps no copy.
  const catalog = useRobotCatalog();
  const globalPrefix = useBatchPrefix('robot');
  const driveOptions = kindInForm ? drivesFor(catalog, kindInForm) : [];
  const driveInForm = useWatch({ control: form.control, name: 'drive' });
  // A battery is stored as the words picked or typed; a suggestion of the catalog reads in the
  // operator's language, anything else as stored. See ADR-076.
  const batteryLabel = (value: string) =>
    String(t(`robots.form.batteryChoice.${value}` as 'robots.form.battery', { defaultValue: value }));

  // Manufacturer is a second role in the organization registry (see ADR-030), so the organization
  // lookup is reused as is; the combo filter replaces text search.
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);

  const resetForm = useCallback(
    (data: RobotModel | null) => {
      const params =
        data?.capability_params &&
        typeof data.capability_params === 'object' &&
        !Array.isArray(data.capability_params)
          ? data.capability_params
          : {};
      const str = (v: number | null | undefined) => (v == null ? '' : String(v));
      form.reset({
        name: data?.name ?? '',
        manufacturer_id: data?.manufacturer_id ?? '',
        robot_kind: data ? robotKindOf(data.robot_kind) : '',
        drive: data?.drive ?? '',
        multi_load: data?.multi_load ?? false,
        capabilities: asStringArray(data?.capabilities),
        width_mm: str(data?.width_mm),
        depth_mm: str(data?.depth_mm),
        height_mm: str(data?.height_mm),
        max_payload_kg: str(data?.max_payload_kg),
        reach_mm: str(data?.reach_mm),
        turning_radius_mm: str(data?.turning_radius_mm),
        battery: data?.battery ?? '',
        runtime_min: str(data?.runtime_min),
        charge_time_min: str(data?.charge_time_min),
        path_deviation_mm: str(data?.path_deviation_mm),
        heading_deviation_deg: str(data?.heading_deviation_deg),
        curve_radius_floor_mm: str(data?.curve_radius_floor_mm ?? DEFAULT_CURVE_RADIUS_FLOOR_MM),
        field_side_margin_mm: str(data?.field_side_margin_mm ?? DEFAULT_FIELD_SIDE_MARGIN_MM),
        field_front_margin_mm: str(data?.field_front_margin_mm),
        comm: data?.comm ?? '',
        serial_prefix: data?.serial_prefix ?? '',
        payload_slots: parseCellArray(data?.payload_slots),
        capabilityParamsJson: JSON.stringify(params, null, 2),
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<RobotModel, UpsertRobotModel>(crud, resetForm);

  const capabilityOptions = useCapabilityOptions('robot');
  const { setFilters } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    setFilters((prev) => withNameSearch(t, prev, value));
  });

  // The list carries only what is needed to pick: name (with a kind sub-line), capabilities and instance count.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('robots.columns.name'),
        flex: 1,
        minWidth: 130,
        // The kind line is secondary: the cell's accessible name stays the name (row identifier, e2e `rowByName`); the detail header reads the kind.
        renderCell: (params) => (
          <Stack sx={{ minWidth: 0 }}>
            <Typography variant="body2" noWrap>
              {systemName(t, String(params.value), params.row.is_system)}
            </Typography>
            <Typography variant="caption" color="text.secondary" noWrap aria-hidden>
              {t(`robots.kind.${robotKindOf(params.row.robot_kind)}`)}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'capabilities',
        headerName: t('robots.columns.capabilities'),
        flex: 1,
        minWidth: 120,
        sortable: false,
        renderCell: (params) => {
          const caps = asStringArray(params.value);
          if (caps.length === 0) return <Typography variant="caption" color="probe.textFaint">—</Typography>;
          // Plain metadata, so text: the cell ellipsizes and the tooltip carries the whole list.
          return (
            <Typography noWrap title={caps.join(' · ')} sx={{ fontSize: fs.body }}>
              {caps.join(' · ')}
            </Typography>
          );
        },
      },
      {
        field: 'instance_count',
        headerName: t('robots.columns.instanceCount'),
        width: 76,
        align: 'right',
        headerAlign: 'right',
      },
    ],
    [t],
  );

  const bodyOf = (values: ModelFormValues): EveryField<UpsertRobotModel, DriveFields> => {
    // Validation has refused an empty kind before a body is built.
    const kind = robotKindOf(values.robot_kind);
    const fixed = isFixedKind(kind);
    return {
      name: values.name,
      manufacturer_id: values.manufacturer_id,
      robot_kind: kind,
      // Drive only within the kind's allowed set; changing kind drops a drive outside it (fixed: none).
      drive: drivesFor(catalog, kind).includes(values.drive) ? values.drive : null,
      multi_load: values.multi_load,
      capabilities: normalizeChips(values.capabilities),
      capability_params: values.capabilityParamsJson.trim()
        ? (JSON.parse(values.capabilityParamsJson) as Record<string, unknown>)
        : {},
      width_mm: optionalInt(values.width_mm),
      depth_mm: optionalInt(values.depth_mm),
      height_mm: optionalInt(values.height_mm),
      max_payload_kg: values.max_payload_kg.trim() ? Number(values.max_payload_kg) : null,
      // Reach is a fixed-family model property; switching to a mobile kind drops it.
      reach_mm: fixed ? optionalInt(values.reach_mm) : null,
      // Turning radius applies to steering drives only; switching to a turn-in-place drive drops it.
      turning_radius_mm: values.drive === 'steering' ? optionalInt(values.turning_radius_mm) : null,
      battery: values.battery.trim() || null,
      runtime_min: optionalInt(values.runtime_min),
      charge_time_min: optionalInt(values.charge_time_min),
      // A fixed robot does not drive; switching to a fixed kind drops the limits.
      path_deviation_mm: fixed ? null : optionalInt(values.path_deviation_mm),
      heading_deviation_deg: fixed ? null : optionalInt(values.heading_deviation_deg),
      // Left empty, the server stores its default.
      curve_radius_floor_mm: (fixed ? null : optionalInt(values.curve_radius_floor_mm)) ?? undefined,
      field_side_margin_mm: (fixed ? null : optionalInt(values.field_side_margin_mm)) ?? undefined,
      // Left empty, the fleet reads the side margin.
      field_front_margin_mm: fixed ? null : optionalInt(values.field_front_margin_mm),
      comm: values.comm.trim() || null,
      serial_prefix: values.serial_prefix.trim() || null,
      // Multi-load off means one slot, sent as a 1x1x1 cell array that keeps what the slots took.
      payload_slots: serializeCellArray(
        values.multi_load ? values.payload_slots : singleLoadSlot(values.payload_slots),
      ) as unknown as UpsertRobotModel['payload_slots'],
    };
  };
  // Inline card editing: the draft is the same `form`; save sends a PUT with optimistic locking.
  const [editingFor, setEditingFor] = useState<string | null>(null);
  // Add takes the required fields only, then selects the created row and opens its card in edit mode. useCrudResource shows the failure toast.
  const onSubmit = form.handleSubmit(async (values) => {
    try {
      const row = await crud.create(bodyOf(values));
      edit.closeDialog();
      selectModel(row.id);
      resetForm(row);
      setEditingFor(row.id);
    } catch {
      // The dialog stays open.
    }
  });
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selectedModel && editingFor === selectedModel.id;

  // Drive facts: read through their own endpoints, edited in a draft beside the form, written by the
  // card's one save. Overrides are rows of their own, written after the model.
  const [pairsRead, setPairsRead] = useState(0);
  const readPairs = usePairLimits(selectedModel?.id ?? null, pairsRead);
  const pairs = readPairs ?? NO_ROWS;
  // What the draft's overrides are compared with on save: those it began from, not any read since.
  const [pairsAtEdit, setPairsAtEdit] = useState<PayloadLimits[]>([]);
  const payloads = usePayloads();
  const tags = usePayloadTags();
  const [driveDraft, setDriveDraft] = useState<RobotDriveDraft | null>(null);
  const [driveErrors, setDriveErrors] = useState<RobotDriveErrors | undefined>(undefined);
  const [tabFor, setTabFor] = useState<{ id: string; tab: string } | null>(null);
  const tab = selectedModel && tabFor?.id === selectedModel.id ? tabFor.tab : 'instances';
  // The end of the tab row, where the instances tab puts its add button (next to the tab that names
  // the list, rather than on a row of its own under it).
  const [tabAction, setTabAction] = useState<HTMLElement | null>(null);
  const [previewPayloadId, setPreviewPayloadId] = useState<string | null>(null);

  // The settings tab edits by itself: they have a route of their own, and the model's form is long
  // enough. The draft is the model's it was begun on, so picking another model leaves it behind.
  const drivingId = selectedModel && !isFixedKind(robotKindOf(selectedModel.robot_kind)) ? selectedModel.id : null;
  const settings = useRobotModelSettings(tab === 'settings' ? drivingId : null, selectedModel?.updated_at ?? null);
  const alarmCatalog = useRobotAlarmCatalog(tab === 'settings' && drivingId !== null);
  const settingWords = useSettingWords();
  const [settingsEdit, setSettingsEdit] = useState<{
    id: string;
    from: SettingsVersion;
    draft: RobotSettingsDraft;
    alarms: AlarmSet[];
    problems: SettingProblems;
    /** What the last save was refused of the alarms. */
    refusedAlarms: NamedRefusal[];
  } | null>(null);
  const settingsEditing = settingsEdit !== null && settingsEdit.id === drivingId && tab === 'settings' ? settingsEdit : null;
  const settingsShown = (settingsEditing?.from ?? settings.read)?.data;
  const saveSettings = async () => {
    if (!settingsEditing) return;
    const { from, draft, alarms } = settingsEditing;
    const next = settingsToSave(from.data.settings, draft, from.data.limits, alarms);
    if (Object.keys(next.problems).length > 0) {
      setSettingsEdit({ ...settingsEditing, problems: next.problems });
      return;
    }
    if (!next.changed) {
      setSettingsEdit(null);
      return;
    }
    setInlineSaving(true);
    try {
      await settings.save(from, next.settings);
      setSettingsEdit(null);
      dispatch(notificationEnqueued(t('robotSettings.saved'), 'success'));
      // The settings share the model's version, which the list holds for its own next save.
      crud.refresh();
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setSettingsEdit(null);
        settings.refresh();
        crud.refresh();
        return;
      }
      const refused = error instanceof ApiError ? refusedFields(error.problem?.refused, alarms.map((a) => a.code)) : null;
      if (refused) setSettingsEdit({ ...settingsEditing, problems: refused.problems, refusedAlarms: refused.alarms });
      // Said under its field, a refusal needs no toast; one of a value not on screen does.
      if (!refused || refused.elsewhere.length > 0) {
        const message = error instanceof Error ? error.message : String(error);
        const named = refused?.elsewhere.map(({ path, code, name, reason }) => {
          const setting = [path === 'unknown' ? name : settingWords.name(path), code].filter(Boolean).join(' ');
          return `${setting} (${t(`robotSettings.reason.${reason}`)})`;
        });
        const detail = named ? `${message} — ${named.join(', ')}` : message;
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      }
    } finally {
      setInlineSaving(false);
    }
  };

  // A driving model is edited once its overrides are read: begun on none, a save would delete them.
  const canStartEdit = canWrite && !!selectedModel && (isFixedKind(robotKindOf(selectedModel.robot_kind)) || readPairs !== null);
  const startEdit = () => {
    if (!selectedModel || !canStartEdit) return;
    resetForm(selectedModel);
    setPairsAtEdit(pairs);
    setDriveDraft(robotDriveDraftOf(selectedModel, pairs));
    setDriveErrors(undefined);
    setEditingFor(selectedModel.id);
  };
  const saveInline = form.handleSubmit(async (values) => {
    if (!selectedModel) return;
    // A model that does not drive keeps the drive facts it had; the tab is not shown for it.
    const drives = !isFixedKind(robotKindOf(values.robot_kind)) && driveDraft !== null;
    const drive = drives ? robotDriveBody(driveDraft) : null;
    if (drive && 'errors' in drive) {
      setDriveErrors(drive.errors);
      return;
    }
    setInlineSaving(true);
    try {
      const { data, etag } = await crud.getForEdit(selectedModel.id);
      if (data.updated_at !== selectedModel.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      // The PUT replaces the whole row: what the card does not edit goes back as read.
      await crud.update(
        selectedModel.id,
        {
          ...bodyOf(values),
          drive_profile: data.drive_profile,
          body_mass_kg: data.body_mass_kg,
          support_width_mm: data.support_width_mm,
          deck_height_mm: data.deck_height_mm,
          body_cog_height_mm: data.body_cog_height_mm,
          stability_margin: data.stability_margin,
          ...(drive && 'body' in drive ? drive.body : {}),
        },
        etag,
      );
      if (drives) {
        const { put, remove } = pairChanges(pairsAtEdit, driveDraft.pairs);
        const base = `/robot-models/${selectedModel.id}/payload-limits`;
        try {
          await Promise.all([
            ...put.map(([payloadId, declared]) => apiClient.put(`${base}/${payloadId}`, { drive_limits: declared })),
            ...remove.map((payloadId) => apiClient.del(`${base}/${payloadId}`)),
          ]);
        } catch (error) {
          // The model is saved by now; the overrides read back below show which of them were.
          const detail = error instanceof Error ? error.message : String(error);
          dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
        }
        setPairsRead((n) => n + 1);
      }
      setEditingFor(null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
      } else if (
        error instanceof ApiError &&
        error.problem?.reason_code === 'robot_model.heading_deviation_within_departure'
      ) {
        form.setError('heading_deviation_deg', { message: error.message }, { shouldFocus: true });
      }
    } finally {
      setInlineSaving(false);
    }
  });

  // The add dialog takes the required fields; inline card editing covers everything. A model has
  // many fields, and the cell array, JSON and capability chips do not fit grid cells, so while
  // editing the card body becomes this form.
  const requiredFields = (
    <>
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('robots.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        <Controller
          name="manufacturer_id"
          control={form.control}
          render={({ field, fieldState }) => (
            <ManufacturerSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(next) => field.onChange(next ?? '')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
            />
          )}
        />
        <Controller
          name="robot_kind"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              select
              label={t('robots.form.kind')}
              required
              fullWidth
              slotProps={CHOOSE_SELECT_SLOT_PROPS}
            >
              {chooseOption(tc('crud.choose'))}
              {ROBOT_KINDS.map((kind) => (
                <MenuItem key={kind} value={kind}>
                  {t(`robots.kind.${kind}`)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
    </>
  );
  const detailFields = (
    <>
        <Box>
          <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
            {t('robots.form.slots')}
          </Typography>
          {/* Multi-load on its own row (label left, switch right); the cell array appears only while on. */}
          <Controller
              name="multi_load"
              control={form.control}
              render={({ field }) => (
                <FormControlLabel
                  control={
                    <Switch
                      checked={field.value}
                      onChange={(e) => {
                        field.onChange(e.target.checked);
                        // Turning it on with fewer than two slots (empty, or the single-load 1x1) grows to 1x2, the
                        // smallest multi-load shape; the slot it had keeps its values.
                        const slots = form.getValues('payload_slots');
                        if (e.target.checked && summarizeCellArray(slots).count < 2) {
                          form.setValue('payload_slots', resizeCellArray(slots, 1, 2, 1));
                        }
                      }}
                    />
                  }
                  label={t('robots.form.multiLoad')}
                />
              )}
            />
          {multiLoadInForm ? (
            <Controller
              name="payload_slots"
              control={form.control}
              render={({ field, fieldState }) => (
                <>
                  <CellArrayField
                    value={field.value}
                    onChange={field.onChange}
                    limits={LOAD_SLOT_LIMITS}
                    payloadOptions={payloads}
                  />
                  {fieldState.error && <FormHelperText error>{fieldState.error.message}</FormHelperText>}
                </>
              )}
            />
          ) : (
            <Stack spacing={1}>
              <Typography variant="caption" color="text.secondary">
                {t('robots.form.singleLoad')}
              </Typography>
              {/* The one slot has no grid to pick it from, so its payload field stands on its own. */}
              <Controller
                name="payload_slots"
                control={form.control}
                render={({ field }) => {
                  const one = singleLoadSlot(field.value);
                  const cell = one.cells[0];
                  return (
                    <>
                      <SlotPayloadField
                        value={cell.payload_ids ?? []}
                        options={payloads}
                        onChange={(next) => field.onChange(updateCell(one, cell.id, { payload_ids: next }))}
                      />
                      <SlotPlaceFold
                        slot={cell}
                        onChange={(patch) => field.onChange(updateCell(one, cell.id, patch))}
                      />
                    </>
                  );
                }}
              />
            </Stack>
          )}
        </Box>
        {/* Drive from the kind's allowed set; locked for the fixed family, with the reason in a tooltip. */}
        <Controller
          name="drive"
          control={form.control}
          render={({ field }) => (
            <Tooltip title={driveOptions.length === 0 ? t('robots.form.driveLocked') : ''} describeChild>
              <Box component="span" sx={{ display: 'block' }}>
                <TextField
                  {...field}
                  select
                  fullWidth
                  label={t('robots.form.drive')}
                  value={driveOptions.includes(field.value) ? field.value : ''}
                  disabled={driveOptions.length === 0}
                  inputProps={{ 'data-testid': 'robot-drive' }}
                >
                  <MenuItem value="">
                    <em>{t('robots.form.driveNone')}</em>
                  </MenuItem>
                  {driveOptions.map((drive) => (
                    <MenuItem key={drive} value={drive}>
                      {t(`robots.drive.${drive}`, drive)}
                    </MenuItem>
                  ))}
                </TextField>
              </Box>
            </Tooltip>
          )}
        />
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="max_payload_kg"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.maxPayloadKg'), { htmlInput: { inputMode: 'decimal' } })}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          {driveInForm === 'steering' && (
          <Controller
            name="turning_radius_mm"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.turningRadiusMm'), { htmlInput: { inputMode: 'numeric' } })}
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          )}
          {isFixedKind(robotKindOf(kindInForm)) && (
          <Controller
            name="reach_mm"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.reachMm'), { htmlInput: { inputMode: 'numeric' } })}
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          )}
        </Box>
        <Box sx={{ display: 'flex', gap: 1 }}>
          {DIM_FIELDS.map((name) => (
            <Controller
              key={name}
              name={name}
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  {...withUnit(t(`robots.form.${name}`), { htmlInput: { inputMode: 'numeric' } })}
                  fullWidth
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                />
              )}
            />
          ))}
        </Box>
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="battery"
            control={form.control}
            render={({ field }) => (
              <PickOrTypeField
                label={t('robots.form.battery')}
                value={field.value}
                onChange={field.onChange}
                options={catalog.batteries}
                labelOf={batteryLabel}
                placeholder={t('robots.form.batteryPlaceholder')}
                testId="robot-battery"
              />
            )}
          />
          <Controller
            name="comm"
            control={form.control}
            render={({ field }) => (
              <PickOrTypeField
                label={t('robots.form.comm')}
                value={field.value}
                onChange={field.onChange}
                options={catalog.comms}
                placeholder={t('robots.form.commPlaceholder')}
                testId="robot-comm"
              />
            )}
          />
        </Box>
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="runtime_min"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.runtimeMin'), { htmlInput: { inputMode: 'numeric' } })}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          <Controller
            name="charge_time_min"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.chargeTimeMin'), { htmlInput: { inputMode: 'numeric' } })}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
        </Box>
        {!isFixedKind(robotKindOf(kindInForm)) && (
          <Box sx={{ display: 'flex', gap: 1.5 }}>
            <Controller
              name="path_deviation_mm"
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  {...withUnit(t('robots.form.pathDeviationMm'), { htmlInput: { inputMode: 'numeric' } })}
                  fullWidth
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                />
              )}
            />
            <Controller
              name="heading_deviation_deg"
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  {...withUnit(t('robots.form.headingDeviationDeg'), { htmlInput: { inputMode: 'numeric' } })}
                  fullWidth
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                />
              )}
            />
            <Controller
              name="curve_radius_floor_mm"
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  {...withUnit(t('robots.form.curveRadiusFloorMm'), { htmlInput: { inputMode: 'numeric' } })}
                  fullWidth
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                />
              )}
            />
            <Controller
              name="field_side_margin_mm"
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  {...withUnit(t('robots.form.fieldSideMarginMm'), { htmlInput: { inputMode: 'numeric' } })}
                  fullWidth
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                />
              )}
            />
            <Controller
              name="field_front_margin_mm"
              control={form.control}
              render={({ field, fieldState }) => {
                const unit = withUnit(t('robots.form.fieldFrontMarginMm'), { htmlInput: { inputMode: 'numeric' } });
                return (
                  <TextField
                    {...field}
                    {...unit}
                    label={<HintLabel label={unit.label} hint={t('robots.form.fieldFrontMarginHint')} />}
                    fullWidth
                    error={!!fieldState.error}
                    helperText={fieldState.error?.message}
                  />
                );
              }}
            />
          </Box>
        )}
        <Controller
          name="serial_prefix"
          control={form.control}
          render={({ field }) => (
            // Prefix: model, then global setting. When empty, the setting fills batch adds.
            <TextField
              {...field}
              label={
                <HintLabel
                  label={t('robots.form.serialPrefix')}
                  hint={t('robots.form.serialPrefixHelp', { prefix: globalPrefix ?? '' })}
                />
              }
              placeholder={globalPrefix ?? ''}
              slotProps={{ input: { autoComplete: 'off' } }}
            />
          )}
        />
        {/* Capability chips and parameters grow the most, so they go last and full width. */}
        <Controller
          name="capabilities"
          control={form.control}
          render={({ field }) => (
            <Autocomplete
              multiple
              // Keep freeSolo so vendor capabilities outside the catalog (`x-`) are allowed.
              freeSolo
              options={capabilityOptions}
              value={field.value}
              // freeSolo does not filter duplicates or blanks; normalizing prevents duplicate chips (key clashes) and duplicate saves.
              onChange={(_, value) => field.onChange(normalizeChips(value))}
              renderTags={(value, getTagProps) =>
                value.map((option, index) => (
                  <Chip label={option} {...getTagProps({ index })} key={option} />
                ))
              }
              renderInput={(params) => (
                <TextField {...params} label={t('robots.form.capabilities')} />
              )}
            />
          )}
        />
        <Controller
          name="capabilityParamsJson"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('robots.form.capabilityParams')}
              multiline
              minRows={2}
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              slotProps={{ input: { sx: { fontFamily: MONO_FONT, fontSize: fs.body } } }}
            />
          )}
        />
    </>
  );

  const chargers = useChargerTypes();
  const selectedSlots = useMemo(
    () => (selectedModel ? parseCellArray(selectedModel.payload_slots) : EMPTY_CELL_ARRAY),
    [selectedModel],
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('robots.detail.placeholderTitle'),
        }}
        list={
          <CrudTable
            title={t('robots.title')}
            titleAdornment={<PageGuide page="robots" />}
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
              <>
                <SearchField placeholder={t('robots.filterPlaceholder')} onChange={onNameFilterChange} />
                <ManufacturerFilter
                  organizations={orgs.organizations}
                  value={crud.query.filters.manufacturer_id ?? ''}
                  onChange={(value) => crud.patchFilter('manufacturer_id', value)}
                />
                <FilterSelect
                  label={t('robots.columns.kind')}
                  value={crud.query.filters.robot_kind ?? ''}
                  onChange={(value) => crud.patchFilter('robot_kind', value)}
                >
                  <MenuItem value="">{t('robots.kind.all')}</MenuItem>
                  {ROBOT_KINDS.map((kind) => (
                    <MenuItem key={kind} value={kind}>
                      {t(`robots.kind.${kind}`)}
                    </MenuItem>
                  ))}
                </FilterSelect>
              </>
            }
            onAdd={canWrite ? edit.openCreate : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            deleteBlockedReason={(row) =>
              row.is_system
                ? t('common.deleteBlocked.system')
                : row.instance_count > 0
                  ? t('common.deleteBlocked.instances', { count: row.instance_count })
                  : row.solution_count > 0
                    ? t('common.deleteBlocked.solutions', { count: row.solution_count })
                    : null
            }
          />
        }
        detail={
          selectedModel ? (
            <MasterDetailShell
              title={systemName(t, selectedModel.name, selectedModel.is_system)}
              titleAdornment={
                <Chip variant="outlined" label={t(`robots.kind.${robotKindOf(selectedModel.robot_kind)}`)} />
              }
              onEdit={
                tab === 'settings' && drivingId
                  ? canWrite && settings.read
                    ? () => {
                        const from = settings.read!;
                        setSettingsEdit({
                          id: drivingId,
                          from,
                          draft: settingsDraftOf(from.data.settings),
                          alarms: alarmsSet(from.data.settings),
                          problems: {},
                          refusedAlarms: [],
                        });
                      }
                    : undefined
                  : canStartEdit
                    ? startEdit
                    : undefined
              }
              editing={editing || settingsEditing !== null}
              footer={
                settingsEditing ? (
                  <EditToggleBar onCancel={() => setSettingsEdit(null)} onSave={() => void saveSettings()} saving={inlineSaving} />
                ) :
                editing ? (
                  <EditToggleBar
                    onCancel={() => {
                      setEditingFor(null);
                      setDriveDraft(null);
                    }}
                    onSave={() => void saveInline()}
                    saving={inlineSaving}
                  />
                ) : undefined
              }
              // A model that does not drive has no drive tab.
              tabs={
                editing || settingsEditing || isFixedKind(robotKindOf(selectedModel.robot_kind))
                  ? undefined
                  : {
                      value: tab,
                      onChange: (key) => setTabFor({ id: selectedModel.id, tab: key }),
                      placement: 'body',
                      trailing: <Box ref={setTabAction} sx={{ display: 'flex', flex: 'none' }} />,
                      items: [
                        { key: 'instances', label: t('driveLimits.payload.tabInstances'), count: selectedModel.instance_count },
                        { key: 'drive', label: t('driveLimits.robot.tab') },
                        { key: 'settings', label: t('robotSettings.tab') },
                      ],
                    }
              }
              // While editing, the form below carries the same values; do not show the read grid twice.
              attributes={editing || settingsEditing ? undefined : [
                {
                  label: t('organizations.field.manufacturerLabel'),
                  value: orgLabel(selectedModel.manufacturer_id),
                },
                {
                  label: t('robots.detail.drive'),
                  value: selectedModel.drive ? t(`robots.drive.${selectedModel.drive}`, selectedModel.drive) : null,
                },
                { label: t('robots.detail.dims'), value: fmtDim(selectedModel) },
                {
                  label: t('robots.detail.maxPayload'),
                  value: selectedModel.max_payload_kg == null ? null : `${selectedModel.max_payload_kg} kg`,
                },
                {
                  label: t('robots.detail.acceptedPayloads'),
                  value: <AcceptedPayloads slots={selectedSlots} payloads={payloads} />,
                },
                { label: t('robots.detail.battery'), value: selectedModel.battery && batteryLabel(selectedModel.battery) },
                {
                  label: t('robots.detail.batteryCycle'),
                  value:
                    selectedModel.runtime_min == null && selectedModel.charge_time_min == null
                      ? null
                      : t('robots.detail.batteryCycleValue', {
                          runtime: selectedModel.runtime_min ?? '–',
                          charge: selectedModel.charge_time_min ?? '–',
                        }),
                },
                ...(isFixedKind(robotKindOf(selectedModel.robot_kind))
                  ? []
                  : [
                      {
                        label: t('robots.detail.deviation'),
                        advanced: true,
                        value:
                          selectedModel.path_deviation_mm == null && selectedModel.heading_deviation_deg == null
                            ? null
                            : t('robots.detail.deviationValue', {
                                distance: selectedModel.path_deviation_mm ?? '–',
                                heading: selectedModel.heading_deviation_deg ?? '–',
                              }),
                      },
                      {
                        label: t('robots.detail.curveFloor'),
                        advanced: true,
                        value: t('robots.detail.curveFloorValue', { mm: selectedModel.curve_radius_floor_mm }),
                      },
                      {
                        label: t('robots.detail.sideMargin'),
                        advanced: true,
                        value: t('robots.detail.sideMarginValue', { mm: selectedModel.field_side_margin_mm }),
                      },
                      {
                        label: t('robots.detail.frontMargin'),
                        advanced: true,
                        value:
                          selectedModel.field_front_margin_mm == null
                            ? t('robots.detail.frontMarginSide')
                            : t('robots.detail.frontMarginValue', { mm: selectedModel.field_front_margin_mm }),
                      },
                    ]),
                { label: t('robots.detail.comm'), value: selectedModel.comm, advanced: true },
                {
                  // Prefix: model, then global setting. When empty, say that the global value applies.
                  label: t('robots.detail.serialPrefix'),
                  advanced: true,
                  value: selectedModel.serial_prefix ?? t('robots.detail.prefixGlobal', { prefix: globalPrefix ?? '' }),
                },
                ...(isFixedKind(robotKindOf(selectedModel.robot_kind))
                  ? [
                      {
                        label: t('robots.detail.reach'),
                        value: selectedModel.reach_mm == null ? null : `${selectedModel.reach_mm} mm`,
                      },
                    ]
                  : []),
                ...(selectedModel.drive === 'steering'
                  ? [
                      {
                        label: t('robots.detail.turningRadius'),
                        value:
                          selectedModel.turning_radius_mm == null ? null : `${selectedModel.turning_radius_mm} mm`,
                      },
                    ]
                  : []),
                {
                  // Capabilities are data, so grey chips (primary is for main actions and selection). Empty shows the grid's `—`.
                  label: t('robots.columns.capabilities'),
                  value:
                    asStringArray(selectedModel.capabilities).length > 0 ? (
                      <Stack direction="row" sx={{ flexWrap: 'wrap', gap: 0.5 }}>
                        {asStringArray(selectedModel.capabilities).map((c) => (
                          <Chip key={c} label={c} />
                        ))}
                      </Stack>
                    ) : null,
                },
                // An arm does not drive to a charger.
                ...(isFixedKind(robotKindOf(selectedModel.robot_kind))
                  ? []
                  : [
                      {
                        label: t('robots.detail.chargers'),
                        wide: true,
                        value: <ChargersOfModel modelId={selectedModel.id} chargers={chargers} />,
                      },
                    ]),
                {
                  label: t('robots.columns.createdAt'),
                  advanced: true,
                  value: formatDate(selectedModel.created_at),
                },
                {
                  label: t('robots.detail.updatedAt'),
                  advanced: true,
                  value: formatDate(selectedModel.updated_at),
                },
              ]}
              extra={
                editing || settingsEditing ? undefined : (
                  <Box>
                    <Typography variant="subtitle2" sx={{ mb: 0.5 }}>
                      {t('robots.detail.slots')}
                    </Typography>
                    {summarizeCellArray(selectedSlots).count > 0 ? (
                      <CellArrayField key={selectedModel.id} value={selectedSlots} readOnly payloadOptions={payloads} />
                    ) : (
                      <Typography variant="caption" color="probe.textFaint">
                        {t('robots.detail.noSlots')}
                      </Typography>
                    )}
                  </Box>
                )
              }
            >
              {editing ? (
                <>
                  {/* The edit form shares the read grid's left edge, capped at 560 px; one full-width column makes fields too long. */}
                  <Stack spacing={2} sx={{ maxWidth: 560 }}>
                    {requiredFields}
                    {detailFields}
                  </Stack>
                  {/* Editing has no tabs: the card's one save covers the drive facts too, so they follow the form. */}
                  {!isFixedKind(robotKindOf(kindInForm)) && driveDraft && (
                    <Box sx={{ mt: 2, pt: 0.5, borderTop: 1, borderColor: 'divider' }}>
                      <RobotDrivePanel
                        model={selectedModel}
                        pairs={pairs}
                        payloads={payloads}
                        tags={tags}
                        draft={driveDraft}
                        errors={driveErrors}
                        onDraftChange={setDriveDraft}
                        previewPayloadId={previewPayloadId}
                        onPreviewPayload={setPreviewPayloadId}
                      />
                    </Box>
                  )}
                </>
              ) : tab === 'settings' && drivingId ? (
                settingsShown ? (
                  <RobotSettingsPanel
                    read={settingsShown}
                    draft={settingsEditing?.draft}
                    problems={settingsEditing?.problems}
                    // What was wrong is judged again at the next save; typing takes the words away.
                    onDraftChange={(draft) => setSettingsEdit((held) => held && { ...held, draft, problems: {} })}
                    catalog={alarmCatalog}
                    alarms={settingsEditing?.alarms}
                    refusedAlarms={settingsEditing?.refusedAlarms}
                    onAlarmsChange={(alarms) => setSettingsEdit((held) => held && { ...held, alarms, refusedAlarms: [] })}
                  />
                ) : settings.failed !== null ? (
                  <Typography data-robot-settings-unread sx={{ fontSize: fs.body, color: 'probe.warningText', py: 2 }}>
                    {t('robotSettings.readFailed', { detail: settings.failed })}
                  </Typography>
                ) : null
              ) : tab === 'drive' && !isFixedKind(robotKindOf(selectedModel.robot_kind)) ? (
                <RobotDrivePanel
                  model={selectedModel}
                  pairs={pairs}
                  payloads={payloads}
                  tags={tags}
                  previewPayloadId={previewPayloadId}
                  onPreviewPayload={setPreviewPayloadId}
                />
              ) : (
                <RobotInstancePanel
                  key={selectedModel.id}
                  model={selectedModel}
                  canWrite={canWrite}
                  globalPrefix={globalPrefix}
                  // A model that does not drive has no tabs, so the list keeps its own title there.
                  namedByTab={
                    isFixedKind(robotKindOf(selectedModel.robot_kind))
                      ? undefined
                      : { count: selectedModel.instance_count, onCountDrift: crud.refresh, addSlot: tabAction }
                  }
                />
              )}
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('robots.form.createTitle')}
        editTitle={t('robots.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
        blockedReason={createBlocked}
        narrow
      >
        {requiredFields}
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
