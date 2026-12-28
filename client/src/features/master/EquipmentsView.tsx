import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { useSearchParams } from 'react-router-dom';
import { z } from 'zod';
import {
  Alert,
  Box,
  Button,
  Chip,
  Drawer,
  MenuItem,
  Stack,
  TextField,
  Toolbar,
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
import SchemaFields from '../../components/CrudForm/SchemaFields';
import EditToggleBar from '../../components/master/EditToggleBar';
import CellArrayField from '../../components/master/CellArrayField';
import PickManyField, { type PickOption } from '../../components/master/PickManyField';
import {
  type CellArray,
  EMPTY_CELL_ARRAY,
  parseCellArray,
  serializeCellArray,
  summarizeCellArray,
} from '../../components/master/cellArray';
import {
  SPEC_NUMBER_RE,
  seedSpecValues,
  specFieldsOf,
  specsToProperties,
  type SpecFieldDef,
  type SpecValues,
} from '../../components/CrudForm/schemaSpec';
import EquipmentInstancePanel from './EquipmentInstancePanel';
import EquipmentUnitCard from './EquipmentUnitCard';
import { formatPortSummary } from './equipmentPorts';
import { chargeModelsOf, isChargerKind, sameChargeModels, withChargeModels } from './chargeModels';
import { isFixedKind, robotKindOf } from './robotKind';
import { useRobotModels } from './useDriveRows';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import type { EveryField } from '../../api/everyField';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { ManufacturerFilter, ManufacturerSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { SearchField } from '../../components/master/FilterField';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';
import { withUnit } from '../../components/master/withUnit';
import { formatDate } from '../../lib/dateFormat';
import { systemName, withNameSearch } from '../../lib/systemNames';
import { formatSpecValue, specLabel } from './equipmentSpec';
import { useElementWidth } from './useElementWidth';

type EquipmentType = components['schemas']['EquipmentType'];
type UpsertEquipmentType = components['schemas']['UpsertEquipmentType'];
type Equipment = components['schemas']['Equipment'];
type EquipmentKindDef = components['schemas']['EquipmentKindDef'];

// Kind definitions are static server data, fetched once per session rather than on every mount.
let kindDefsPromise: Promise<EquipmentKindDef[]> | null = null;
function fetchKindDefs(): Promise<EquipmentKindDef[]> {
  kindDefsPromise ??= apiClient.get<EquipmentKindDef[]>('/equipment-kinds').catch((error) => {
    kindDefsPromise = null; // Failures are not cached, so a retry reads again.
    throw error;
  });
  return kindDefsPromise;
}

interface FormValues {
  name: string;
  /** From the server list; a stored value outside the list is kept as is, never coerced. */
  kind: string;
  /** Manufacturer is an organization (ADR-030). Empty for generic (system) types, required for vendor types by a UI rule. */
  manufacturer_id: string;
  /** Dimensions W/D/H in mm, one field per axis, held as strings and converted on submit (the unit is in the label). */
  width_mm: string;
  depth_mm: string;
  height_mm: string;
  /** Port cell array; placing an instance creates its ports from this array (ADR-066). */
  ports: CellArray;
  /** The robot models a charger type charges, as {@link chargeModelsOf} reads them; null for another kind. */
  charge_models: string[] | null;
  /** Spec values in schema mode (number and enum as strings, switch as boolean). */
  specs: SpecValues;
  /** JSON text in fallback (no schema) mode. */
  specJson: string;
}

const EMPTY_FORM: FormValues = {
  name: '',
  kind: 'Charger',
  manufacturer_id: '',
  width_mm: '',
  depth_mm: '',
  height_mm: '',
  ports: EMPTY_CELL_ARRAY,
  charge_models: null,
  specs: {},
  specJson: '{}',
};

const DIM_FIELDS = ['width_mm', 'depth_mm', 'height_mm'] as const;
const POSITIVE_INT_RE = /^[1-9]\d*$/;

/** The add dialog asks only for the three required fields; dimensions, ports and spec are set afterwards in the card's edit mode. */
interface CreateValues {
  name: string;
  kind: string;
  manufacturer_id: string;
}

/** Width of the outer columns: list 452, properties card 440, two 16 px gaps (`MasterDetailLayout`). */
const LIST_AND_ASIDE = 452 + 440 + 32;
/** When the middle column (type header and instance table) would be narrower than this, the properties card opens as a right drawer. */
const MIDDLE_MIN = 560;

function optionalInt(raw: string): number | null {
  const s = raw.trim();
  return s ? Number(s) : null;
}

function fmtDim(type: EquipmentType): string | null {
  const dims = [type.width_mm, type.depth_mm, type.height_mm];
  if (dims.every((d) => d == null)) return null;
  return dims.map((d) => (d == null ? '—' : String(d))).join(' × ') + ' mm';
}

function asObject(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

/**
 * What a charger type charges, as a value. A list that takes no robot is a gap somebody has to fill,
 * so it says so in the colour of a warning.
 */
function ChargeModelsValue({ models, options }: { models: string[] | null; options: readonly PickOption[] }) {
  const { t } = useTranslation('solution');
  if (models?.length === 0) {
    return (
      <Box component="span" data-charge-models="none" sx={{ color: 'probe.warningText' }}>
        {t('equipments.chargeModels.none')}
      </Box>
    );
  }
  const names = models?.map((id) => options.find((o) => o.id === id)?.name);
  return (
    <span data-charge-models={models === null ? 'all' : 'listed'}>
      {!models || !names
        ? t('equipments.chargeModels.all')
        : names.every((name) => name !== undefined)
          ? names.join(' · ')
          : t('equipments.chargeModels.count', { count: models.length })}
    </span>
  );
}

/**
 * Equipment master data view: pattern B, reference plus instance tiers (ADR-062).
 *
 * The left list holds types (the reference tier: kind, manufacturer, shared spec). Picking a row
 * shows that type's spec and the instances (installed units) registered with it
 * (`EquipmentInstancePanel`, `type_id` filter), with the same skeleton as `RobotsView`.
 *
 * Kinds come from the server catalogue (`GET /equipment-kinds`) and the type spec form renders from
 * the kind's JSON Schema. Each kind has one seeded generic (system) type where sites without a
 * chosen manufacturer register instances first; it cannot be deleted and its kind cannot change.
 *
 * Placing instances (which solution layout, where) is not done here: the layout editor places
 * registered instances.
 *
 * The manufacturer is an organization (required for vendor types), dimensions are W/D/H, and the
 * port array is a cell array (ADR-066; ports are disabled, never deleted). There are no power or
 * interface fields: electrical specs belong to installation drawings, media to protocols, and
 * kind-specific specs stay in `spec`.
 *
 * Editing happens in the card: "Edit" unlocks name, manufacturer, kind, dimensions, spec and port
 * array, and the save bar closes it. The number of ports and the cell structure change only on the
 * type, and registered instances follow (ADR-066). Generic (system) types have "Edit" locked with a
 * reason shown, but for the generic charger: which robot models it charges is the site's to say, so
 * its card opens for that list alone.
 *
 * `?type=<id>` opens that type's card, wherever its row is in the list.
 *
 * Three columns: type list, type header with the instance list, and the equipment properties card
 * of the picked instance (`EquipmentUnitCard`, 440 px, `MasterDetailLayout.aside`). When the window
 * leaves the middle column under 560 px, the card opens as a right drawer so the instance table
 * keeps its value and action columns.
 *
 * "+ Add" is a 440 px form taking only name, kind and manufacturer; the new type opens in edit mode.
 */
export default function EquipmentsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<EquipmentType, UpsertEquipmentType>('equipment-types');
  const { selected: listSelected, selectedId, toggle, select } = useMasterDetailSelection(crud.items);
  // A freshly created type opens its card even when it is outside the current filter or page.
  // Once it shows up in the list, the list row (newer) wins.
  const [created, setCreated] = useState<EquipmentType | null>(null);
  const selected = listSelected ?? (created && selectedId === created.id ? created : null);
  const [searchParams] = useSearchParams();
  const linkedId = searchParams.get('type');
  useEffect(() => {
    if (!linkedId) return;
    let cancelled = false;
    apiClient
      .get<EquipmentType>(`/equipment-types/${encodeURIComponent(linkedId)}`)
      .then((row) => {
        if (cancelled) return;
        setCreated(row);
        select(row.id);
      })
      // A type deleted since leaves the list as it is, with nothing picked.
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [linkedId, select]);
  const [rootRef, rootWidth] = useElementWidth();
  const asideAsDrawer = rootWidth > 0 && rootWidth - LIST_AND_ASIDE < MIDDLE_MIN;
  // Right column: the picked instance. Picking another type hides the card.
  const [selectedUnit, setSelectedUnit] = useState<Equipment | null>(null);
  const [unitRefresh, setUnitRefresh] = useState(0);
  const unitForType = selected && selectedUnit?.type_id === selected.id ? selectedUnit : null;

  // The kind list and its schemas, `null` until read; add and edit wait for it. A failed read says so
  // over the list with a retry, as the kinds a type may take are the server's alone.
  const [kindDefs, setKindDefs] = useState<EquipmentKindDef[] | null>(null);
  const [kindsError, setKindsError] = useState<string | null>(null);
  const [kindsAttempt, setKindsAttempt] = useState(0);
  useEffect(() => {
    let cancelled = false;
    fetchKindDefs()
      .then((defs) => {
        if (cancelled) return;
        setKindDefs(defs);
        setKindsError(null);
      })
      .catch((error: unknown) => {
        if (!cancelled) setKindsError(error instanceof Error ? error.message : String(error));
      });
    return () => {
      cancelled = true;
    };
  }, [kindsAttempt]);
  const ready = kindDefs !== null;

  const kindOptions = useMemo(() => (kindDefs ?? []).map((d) => d.kind), [kindDefs]);
  const kindFields = useMemo(() => {
    const entries = (kindDefs ?? [])
      .filter((d) => d.schema != null)
      .map((d) => [d.kind, specFieldsOf(d.schema)] as const)
      .filter(([, fields]) => fields.length > 0);
    return Object.fromEntries(entries) as Record<string, SpecFieldDef[]>;
  }, [kindDefs]);

  // Spec and kind as they were when editing started: the basis for keeping keys outside the schema
  // and for restoring the original values when the user switches back to the original kind. Any
  // other kind starts from an empty base.
  const [original, setOriginal] = useState<{
    kind: string | null;
    spec: Record<string, unknown>;
    isSystem: boolean;
  }>({ kind: null, spec: {}, isSystem: false });

  const formSchema = useMemo(() => {
    const positiveInt = z
      .string()
      .trim()
      .refine((v) => v === '' || POSITIVE_INT_RE.test(v), t('equipments.validation.positive'));
    return z
        .object({
          name: z.string().trim().min(1, t('equipments.validation.nameRequired')),
          kind: z.string().min(1),
          manufacturer_id: z.string(),
          width_mm: positiveInt,
          depth_mm: positiveInt,
          height_mm: positiveInt,
          ports: z.custom<CellArray>(),
          charge_models: z.array(z.string()).nullable(),
          specs: z.record(z.string(), z.union([z.string(), z.boolean()])),
          specJson: z.string(),
        })
        .superRefine((values, ctx) => {
          // Vendor types need a manufacturer; only generic (system) types leave it empty. This is a UI rule; the server treats it as optional.
          if (!original.isSystem && !values.manufacturer_id) {
            ctx.addIssue({
              code: 'custom',
              path: ['manufacturer_id'],
              message: t('equipments.validation.manufacturerRequired'),
            });
          }
          const fields = kindFields[values.kind];
          if (fields) {
            for (const f of fields) {
              if (f.kind === 'boolean') continue;
              const raw = values.specs[f.key];
              const s = typeof raw === 'string' ? raw.trim() : '';
              if (f.required && !s) {
                ctx.addIssue({
                  code: 'custom',
                  path: ['specs', f.key],
                  message: t('equipments.validation.specRequired'),
                });
              } else if (s && f.kind === 'number' && !SPEC_NUMBER_RE.test(s)) {
                ctx.addIssue({
                  code: 'custom',
                  path: ['specs', f.key],
                  message: t('equipments.validation.specNumber'),
                });
              }
            }
            return;
          }
          const raw = values.specJson;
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
              path: ['specJson'],
              message: t('equipments.validation.propertiesJson'),
            });
          }
        });
  }, [t, kindFields, original.isSystem]);

  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const baseFor = useCallback(
    (kind: string) => (kind === original.kind ? original.spec : {}),
    [original],
  );

  const resetForm = useCallback(
    (data: EquipmentType | null) => {
      // Use the stored value as is: coercing an unknown kind to the default would make a rename-only save
      // rewrite the kind and spec.
      const kind = data?.kind ?? kindOptions[0];
      const spec = asObject(data?.spec);
      setOriginal({ kind: data ? kind : null, spec, isSystem: data?.is_system ?? false });
      const fields = kindFields[kind];
      const str = (v: number | null | undefined) => (v == null ? '' : String(v));
      form.reset({
        name: data?.name ?? '',
        kind,
        manufacturer_id: data?.manufacturer_id ?? '',
        width_mm: str(data?.width_mm),
        depth_mm: str(data?.depth_mm),
        height_mm: str(data?.height_mm),
        ports: parseCellArray(data?.ports),
        charge_models: chargeModelsOf(kind, spec),
        specs: fields ? seedSpecValues(fields, spec) : {},
        specJson: JSON.stringify(withChargeModels(kind, spec, null), null, 2),
      });
    },
    [form, kindFields, kindOptions],
  );
  // The dialog handles only create and delete confirmation; editing happens in the card.
  const edit = useCrudEditDialog<EquipmentType, UpsertEquipmentType>(crud, resetForm);
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const grid = useCrudGridModels(crud);

  // Inline card editing: the draft lives in the same `form`, and "Save" sends the PUT.
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selected && editingFor === selected.id;
  /** A generic charger opens for its charge list alone. */
  const modelsOnly = !!selected && selected.is_system && isChargerKind(selected.kind);
  const editingAll = editing && !modelsOnly;
  const canEditSelected = !!selected && canWrite && ready && (!selected.is_system || modelsOnly);
  const startEdit = () => {
    if (!selected || !canEditSelected) return;
    resetForm(selected);
    setEditingFor(selected.id);
  };
  const cancelEdit = () => setEditingFor(null);

  // Add takes only the required fields; spec schema validation belongs to card editing, so the form is separate.
  const createSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('equipments.validation.nameRequired')),
        kind: z.string().min(1, t('equipments.validation.kindRequired')),
        // New types are vendor types; generic (system) types are only seeded.
        manufacturer_id: z.string().min(1, t('equipments.validation.manufacturerRequired')),
      }),
    [t],
  );
  const createForm = useForm<CreateValues>({
    resolver: zodResolver(createSchema),
    defaultValues: { name: '', kind: '', manufacturer_id: '' },
  });
  // Nothing is chosen for the user: kind and manufacturer start empty and Add waits for both.
  const [createKind, createManufacturer] = useWatch({ control: createForm.control, name: ['kind', 'manufacturer_id'] });
  const unchosen = [
    !createKind ? t('equipments.form.kind') : null,
    !createManufacturer ? t('organizations.field.manufacturerLabel') : null,
  ].filter((name): name is string => name !== null);
  const createBlocked = unchosen.length ? tc('crud.chooseFirst', { fields: unchosen.join(' · ') }) : undefined;
  const openCreate = () => {
    setEditingFor(null);
    edit.openCreate();
    createForm.reset({ name: '', kind: '', manufacturer_id: '' });
  };
  // Select the new row and open its card in edit mode for dimensions, ports and spec. `useCrudResource` shows the failure toast.
  const onCreate = createForm.handleSubmit(async (values) => {
    try {
      const row = await crud.create({
        name: values.name.trim(),
        kind: values.kind,
        manufacturer_id: values.manufacturer_id,
        // A charger starts with a list of none: left out, it would charge every model unasked.
        spec: withChargeModels(values.kind, {}, []),
      });
      edit.closeDialog();
      setCreated(row);
      select(row.id);
      resetForm(row);
      setEditingFor(row.id);
    } catch {
      // Keep the dialog open.
    }
  });

  const { setFilters } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    setFilters((prev) => withNameSearch(t, prev, value));
  });

  const currentKind = useWatch({ control: form.control, name: 'kind' });
  const activeFields = kindFields[currentKind];
  const draftModels = useWatch({ control: form.control, name: 'charge_models' });
  const { dirtyFields } = form.formState;
  const models = useRobotModels();
  // An arm does not drive to a charger, so it is not offered; one already listed keeps its name.
  const modelOptions = useMemo(() => {
    const named = models.map((m) => ({ id: m.id, name: systemName(t, m.name, m.is_system), fixed: isFixedKind(robotKindOf(m.robot_kind)) }));
    return { all: named, driving: named.filter((m) => !m.fixed || draftModels?.includes(m.id)) };
  }, [models, draftModels, t]);
  // Keep the edited row's kind visible and selectable even when the server list lacks it (legacy or API-created).
  const kindSelectOptions = useMemo(
    () =>
      original.kind && !kindOptions.includes(original.kind)
        ? [...kindOptions, original.kind]
        : kindOptions,
    [kindOptions, original.kind],
  );
  const kindLabel = useCallback(
    (kind: string) => t(`equipments.kinds.${kind}`, { defaultValue: kind }),
    [t],
  );

  // Left 452 px: only what is needed to pick a row: name, kind, generic badge, instance count.
  // The name cell stays plain text because its accessible name identifies the row (e2e `rowByName`).
  const columns: GridColDef[] = useMemo(
    () => [
      // The action column must fit in 452 px too, so the generic chip shares the kind cell instead of an untitled column.
      {
        field: 'name',
        headerName: t('equipments.columns.name'),
        flex: 1,
        minWidth: 140,
        valueGetter: (_v, row) => systemName(t, (row as EquipmentType).name, (row as EquipmentType).is_system),
      },
      {
        field: 'kind',
        headerName: t('equipments.columns.kind'),
        width: 160,
        // Kind and the standard mark are plain metadata, read as text like the protocol list does.
        renderCell: (params) => (
          <Typography component="span" noWrap sx={{ fontSize: fs.body }}>
            {kindLabel(String(params.value))}
            {params.row.is_system && (
              <Box component="span" sx={{ color: 'text.secondary' }}>
                {` · ${t('equipments.system.badge')}`}
              </Box>
            )}
          </Typography>
        ),
      },
      {
        field: 'instance_count',
        headerName: t('equipments.columns.instanceCount'),
        width: 72,
        align: 'right',
        headerAlign: 'right',
      },
    ],
    [t, kindLabel],
  );

  /**
   * Spec of the selected type. The kind schema sets labels and order; kinds without a schema show
   * the stored keys as they are (the values the JSON fallback edits).
   */
  const selectedSpecs = useMemo(() => {
    if (!selected) return [];
    const spec = withChargeModels(selected.kind, asObject(selected.spec), null);
    const fields = kindFields[selected.kind];
    const render = (value: unknown) =>
      typeof value === 'boolean'
        ? t(value ? 'equipments.detail.on' : 'equipments.detail.off')
        : value === null || value === undefined || value === ''
          ? '—'
          : String(value);
    if (fields) {
      // Numbers carry their unit and options use display words, matching the equipment properties card.
      return fields.map((f) => ({ label: specLabel(f, f.key, t), value: formatSpecValue(f, f.key, spec[f.key], t) }));
    }
    return Object.entries(spec).map(([key, value]) => ({ label: key, value: render(value) }));
  }, [selected, kindFields, t]);

  const bodyOf = (values: FormValues): EveryField<UpsertEquipmentType> => {
    const fields = kindFields[values.kind];
    const spec = fields
      ? specsToProperties(fields, values.specs, baseFor(values.kind))
      : values.specJson.trim()
        ? (JSON.parse(values.specJson) as Record<string, unknown>)
        : {};
    return {
      name: values.name,
      kind: values.kind,
      manufacturer_id: values.manufacturer_id || null,
      width_mm: optionalInt(values.width_mm),
      depth_mm: optionalInt(values.depth_mm),
      height_mm: optionalInt(values.height_mm),
      ports: serializeCellArray(values.ports) as unknown as UpsertEquipmentType['ports'],
      spec: withChargeModels(values.kind, spec, values.charge_models),
    };
  };
  /** A charger as it is stored, but for the models it charges. */
  const bodyWithModels = (row: EquipmentType, listed: string[] | null): EveryField<UpsertEquipmentType> => ({
    name: row.name,
    kind: row.kind,
    manufacturer_id: row.manufacturer_id ?? null,
    width_mm: row.width_mm ?? null,
    depth_mm: row.depth_mm ?? null,
    height_mm: row.height_mm ?? null,
    ports: row.ports,
    spec: withChargeModels(row.kind, asObject(row.spec), listed),
  });
  const persist = async (body: EveryField<UpsertEquipmentType>) => {
    if (!selected) return;
    setInlineSaving(true);
    try {
      // Optimistic locking: write with the ETag only when the server row still matches the row the card showed.
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      const row = await crud.update(selected.id, body, etag);
      setEditingFor(null);
      if (created?.id === row.id) setCreated(row);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
      }
    } finally {
      setInlineSaving(false);
    }
  };
  /**
   * With nothing but the models changed, the rest goes back as it is stored and is not judged: a
   * charger registered without its maker or its rated power must still take a new model, or the
   * solution that brings the model cannot be promoted.
   */
  const saveInline = async () => {
    if (!selected) return;
    const listed = form.getValues('charge_models');
    const changed = !sameChargeModels(listed, chargeModelsOf(selected.kind, asObject(selected.spec)));
    const alone = Object.keys(dirtyFields).every((name) => name === 'charge_models');
    if (modelsOnly || (changed && alone)) await persist(bodyWithModels(selected, listed));
    else await form.handleSubmit((values) => persist(bodyOf(values)))();
  };

  /** Switching kinds reseeds both representations (schema fields and JSON fallback) so the previous kind's spec does not linger. */
  const reseedForKind = (kind: string) => {
    const base = baseFor(kind);
    const fields = kindFields[kind];
    form.setValue('specs', fields ? seedSpecValues(fields, base) : {});
    form.setValue('specJson', JSON.stringify(withChargeModels(kind, base, null), null, 2));
    // Turned into a charger, it starts with a list of none, as a new one does.
    form.setValue('charge_models', kind === original.kind ? chargeModelsOf(kind, base) : isChargerKind(kind) ? [] : null);
  };
  /** Spec editor for card editing: schema fields, or JSON when the kind has no schema. */
  const specEditor = activeFields ? (
    <SchemaFields<FormValues>
      fields={activeFields}
      control={form.control}
      namePrefix="specs"
      getLabel={(f) => t(`equipments.props.${f.key}`, { defaultValue: f.title ?? f.key })}
      getHelp={(f) => t(`equipments.propHelp.${f.key}`, { defaultValue: '' })}
      getOptionLabel={(f, option) => t(`equipments.propOptions.${f.key}.${option}`, { defaultValue: option })}
    />
  ) : (
    <>
      <Alert severity="warning" icon={false} sx={{ py: 0.5 }}>
        <Typography variant="caption">{t('equipments.form.noSchema')}</Typography>
      </Alert>
      <Controller
        name="specJson"
        control={form.control}
        render={({ field, fieldState }) => (
          <TextField
            {...field}
            label={t('equipments.form.specJson')}
            multiline
            minRows={4}
            error={!!fieldState.error}
            helperText={fieldState.error?.message}
            slotProps={{ input: { sx: { fontFamily: MONO_FONT, fontSize: fs.body } } }}
          />
        )}
      />
    </>
  );

  /** The robot models a charger charges. The field says what an empty one means, which is not the same without a list. */
  const chargeModelsEditor = (
    <Controller
      name="charge_models"
      control={form.control}
      render={({ field }) => (
        <PickManyField
          label={t('equipments.chargeModels.label')}
          value={field.value ?? []}
          options={modelOptions.driving}
          placeholder={t(field.value === null ? 'equipments.chargeModels.all' : 'equipments.chargeModels.pick')}
          helperText={
            field.value === null ? (
              t('equipments.chargeModels.allHelp')
            ) : field.value.length === 0 ? (
              <Box component="span" data-charge-models="none" sx={{ color: 'probe.warningText' }}>
                {t('equipments.chargeModels.none')}
              </Box>
            ) : undefined
          }
          onChange={field.onChange}
        />
      )}
    />
  );
  /** Said where it is saved: the fleet goes by the list it was handed at the last promotion. */
  const modelsNote =
    editing && selected.instance_count > 0 && !sameChargeModels(draftModels, chargeModelsOf(selected.kind, asObject(selected.spec)))
      ? t('equipments.chargeModels.promote')
      : undefined;

  /** Dimensions W, D, H: one field per axis plus a unit cell. The grid cells are too narrow while editing, so it is a full-width row. */
  const dimsEditor = (
    <Box sx={{ display: 'flex', gap: 1.5, maxWidth: 560 }}>
      {DIM_FIELDS.map((name) => (
        <Controller
          key={name}
          name={name}
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              {...withUnit(t(`equipments.form.${name}`), { htmlInput: { inputMode: 'numeric' } })}
              fullWidth
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
            />
          )}
        />
      ))}
    </Box>
  );

  const unitCard =
    selected && unitForType ? (
      <EquipmentUnitCard
        key={unitForType.id}
        unit={unitForType}
        type={selected}
        fields={kindFields[selected.kind]}
        canWrite={canWrite}
        onClose={() => setSelectedUnit(null)}
        onSaved={(unit) => {
          setSelectedUnit(unit);
          setUnitRefresh((n) => n + 1);
        }}
        onSwapped={() => {
          setSelectedUnit(null);
          setUnitRefresh((n) => n + 1);
        }}
      />
    ) : null;

  const selectedPorts = useMemo(
    () => (selected ? parseCellArray(selected.ports) : EMPTY_CELL_ARRAY),
    [selected],
  );

  return (
    <Box ref={rootRef} sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        aside={asideAsDrawer ? null : unitCard}
        placeholder={{
          title: t('equipments.detail.placeholderTitle'),
        }}
        list={
          <>
            {kindsError !== null && (
              <Alert
                severity="error"
                data-testid="equipment-kinds-failed"
                sx={{ m: 1, mb: 0, flex: 'none' }}
                action={
                  <Button color="inherit" size="small" onClick={() => setKindsAttempt((n) => n + 1)} sx={{ whiteSpace: 'nowrap' }}>
                    {tc('error.retry')}
                  </Button>
                }
              >
                {tc('crud.failed', { detail: kindsError })}
              </Alert>
            )}
            <CrudTable
              title={t('equipments.title')}
              titleAdornment={<PageGuide page="equipments" />}
              titleBadge={crud.total}
              fillHeight
              columns={columns}
              rows={crud.items}
              rowCount={crud.total}
              loading={crud.loading}
              {...grid}
              onRowClick={toggle}
              selectedRowId={selectedId}
              toolbarSlot={
                <>
                  <SearchField placeholder={t('equipments.filterPlaceholder')} onChange={onNameFilterChange} />
                  <ManufacturerFilter
                    organizations={orgs.organizations}
                    value={crud.query.filters.manufacturer_id ?? ''}
                    onChange={(value) => crud.patchFilter('manufacturer_id', value)}
                  />
                </>
              }
              onAdd={canWrite && ready ? openCreate : undefined}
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
          </>
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={systemName(t, selected.name, selected.is_system)}
              headerEditor={
                editingAll ? (
                  <Controller
                    name="name"
                    control={form.control}
                    render={({ field, fieldState }) => (
                      <TextField
                        {...field}
                        fullWidth
                        required
                        label={t('equipments.form.name')}
                        error={!!fieldState.error}
                        helperText={fieldState.error?.message}
                      />
                    )}
                  />
                ) : undefined
              }
              editing={editing}
              editLocked={canWrite && selected.is_system && !modelsOnly ? t('equipments.detail.systemLocked') : undefined}
              footer={
                editing ? (
                  <EditToggleBar
                    note={modelsNote}
                    onCancel={cancelEdit}
                    onSave={() => void saveInline()}
                    saving={inlineSaving}
                  />
                ) : undefined
              }
              // The grid shows manufacturer and kind; the header carries only the generic badge, which the grid lacks.
              titleAdornment={
                selected.is_system ? (
                  <Chip variant="outlined" label={t('equipments.system.badge')} sx={{ borderStyle: 'dashed' }} />
                ) : undefined
              }
              onEdit={canEditSelected ? startEdit : undefined}
              attributeMinWidth={150}
              attributes={[
                {
                  label: t('organizations.field.manufacturerLabel'),
                  value: orgLabel(selected.manufacturer_id),
                  editor: editingAll ? (
                    <Controller
                      name="manufacturer_id"
                      control={form.control}
                      render={({ field, fieldState }) => (
                        <ManufacturerSelect
                          organizations={orgs.organizations}
                          value={field.value}
                          onChange={(value) => field.onChange(value ?? '')}
                          required
                          error={!!fieldState.error}
                          helperText={fieldState.error?.message}
                        />
                      )}
                    />
                  ) : undefined,
                },
                {
                  label: t('equipments.columns.kind'),
                  value: kindLabel(selected.kind),
                  editor: editingAll ? (
                    <Controller
                      name="kind"
                      control={form.control}
                      render={({ field }) => (
                        <TextField
                          {...field}
                          select
                          fullWidth
                          label={t('equipments.form.kind')}
                          onChange={(e) => {
                            field.onChange(e);
                            reseedForKind(e.target.value);
                          }}
                        >
                          {kindSelectOptions.map((kind) => (
                            <MenuItem key={kind} value={kind}>
                              {kindLabel(kind)}
                            </MenuItem>
                          ))}
                        </TextField>
                      )}
                    />
                  ) : undefined,
                },
                { label: t('equipments.detail.ports'), value: formatPortSummary(selected.ports, t) },
                // Dimensions and spec read as grid cells; while editing, the full-width row and spec section below hold them.
                ...(editingAll ? [] : [{ label: t('equipments.detail.dims'), value: fmtDim(selected) }, ...selectedSpecs]),
                ...(isChargerKind(editingAll ? currentKind : selected.kind)
                  ? [
                      {
                        label: t('equipments.chargeModels.label'),
                        wide: true,
                        value: (
                          <ChargeModelsValue models={chargeModelsOf(selected.kind, asObject(selected.spec))} options={modelOptions.all} />
                        ),
                        editor: editing ? chargeModelsEditor : undefined,
                      },
                    ]
                  : []),
                { label: t('equipments.columns.createdAt'), value: formatDate(selected.created_at) },
                { label: t('equipments.detail.updatedAt'), value: formatDate(selected.updated_at) },
              ]}
              extra={
                editingAll ? (
                  <Stack spacing={1.5}>
                    {dimsEditor}
                    <Box>
                      <Typography variant="subtitle2" sx={{ mb: 0.5 }}>
                        {t('equipments.detail.ports')}
                      </Typography>
                      {/* The number of ports and the cell structure change only on the type; existing instances follow (ADR-066). */}
                      <Controller
                        name="ports"
                        control={form.control}
                        render={({ field }) => (
                          <CellArrayField value={field.value} onChange={field.onChange} cellKind="port" />
                        )}
                      />
                    </Box>
                    <Stack spacing={1.5} data-testid="type-spec-editor">
                      <Typography variant="subtitle2">{t('equipments.form.specSection')}</Typography>
                      {specEditor}
                    </Stack>
                  </Stack>
                ) : summarizeCellArray(selectedPorts).count > 0 ? (
                  // With no ports, the grid's port cell already says so; no empty section.
                  <Box>
                    <Typography variant="subtitle2" sx={{ mb: 0.5 }}>
                      {t('equipments.detail.ports')}
                    </Typography>
                    <CellArrayField key={selected.id} value={selectedPorts} readOnly cellKind="port" />
                  </Box>
                ) : undefined
              }
            >
              <EquipmentInstancePanel
                key={selected.id}
                type={selected}
                canWrite={canWrite}
                selectedUnitId={unitForType?.id ?? null}
                onSelectUnit={setSelectedUnit}
                refreshToken={unitRefresh}
              />
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('equipments.form.createTitle')}
        editTitle={t('equipments.form.editTitle')}
        onSubmit={(e) => void onCreate(e)}
        blockedReason={createBlocked}
        narrow
      >
        <Controller
          name="name"
          control={createForm.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('equipments.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        <Controller
          name="kind"
          control={createForm.control}
          render={({ field }) => (
            <TextField
              {...field}
              select
              fullWidth
              label={t('equipments.form.kind')}
              required
              slotProps={CHOOSE_SELECT_SLOT_PROPS}
            >
              {chooseOption(tc('crud.choose'))}
              {kindOptions.map((kind) => (
                <MenuItem key={kind} value={kind}>
                  {kindLabel(kind)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="manufacturer_id"
          control={createForm.control}
          render={({ field, fieldState }) => (
            <ManufacturerSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(value) => field.onChange(value ?? '')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
            />
          )}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />

      {/* Narrow window: the properties card is a right drawer, offset by the app bar height. */}
      <Drawer
        anchor="right"
        open={asideAsDrawer && !!unitCard}
        onClose={() => setSelectedUnit(null)}
        sx={{ '& .MuiDrawer-paper': { width: 440, maxWidth: '92vw' } }}
      >
        <Toolbar variant="dense" />
        {asideAsDrawer && unitCard}
      </Drawer>
    </Box>
  );
}
