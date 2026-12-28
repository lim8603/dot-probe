import { useCallback, useMemo, useState } from 'react';
import { type Control, Controller, useForm, useFormState, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Autocomplete, Box, Chip, FormHelperText, MenuItem, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink } from 'react-router-dom';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import BatchCreateDialog from '../../components/master/BatchCreateDialog';
import InstanceRuntimeLink from '../../components/master/InstanceRuntimeLink';
import TypeSwapDialog, { type SwapOption } from '../../components/master/TypeSwapDialog';
import { parseCellArray, summarizeCellArray } from '../../components/master/cellArray';
import { Dns, History, SwapHoriz } from '../../components/icons';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useCountDrift } from '../../hooks/useCountDrift';
import { asStringArray } from './capabilityList';
import { normalizeChips } from '../../components/chips';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';
import type { EveryField } from '../../api/everyField';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizationLabel, useOrganizations } from './useOrganizations';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { isFixedKind, robotKindOf } from './robotKind';
import { withUnit } from '../../components/master/withUnit';
import HintLabel from '../../components/master/HintLabel';
import { systemName } from '../../lib/systemNames';
import { actionColumnWidth, fitColumns, useElementWidth } from './useElementWidth';
import CountChip from '../../components/CountChip';
import PickField from '../../components/master/PickField';
import RobotCountersDialog from './RobotCountersDialog';
import RobotDeleteBlockedDialog from './RobotDeleteBlockedDialog';
import { livePlacements, placementsOf, placementsRefusing, type Placement } from './robotPlacements';

type RobotModel = components['schemas']['RobotModel'];
type RobotInstance = components['schemas']['RobotInstance'];
type UpsertRobotInstance = components['schemas']['UpsertRobotInstance'];

interface InstanceFormValues {
  serial_number: string;
  /** Capability override; empty inherits the model's capabilities (stored as null). */
  capabilities_override: string[];
  /** Initial (mobile) or installed (fixed) position; all three empty means unset (null). Strings, converted to numbers on submit. */
  seed_x: string;
  seed_y: string;
  seed_theta: string;
  /** Organization label; set on instances only, since models are the vendor catalog (see ADR-030). */
  organization_id: string;
}

const EMPTY_FORM: InstanceFormValues = {
  serial_number: '',
  capabilities_override: [],
  seed_x: '',
  seed_y: '',
  seed_theta: '',
  organization_id: '',
};

/** Server `seed_pose` JSON as numbers when it has the `{x, y, theta}` shape, otherwise null (unset). */
function asSeedPose(pose: unknown): { x: number; y: number; theta: number } | null {
  if (typeof pose === 'object' && pose !== null) {
    const p = pose as Record<string, unknown>;
    if (typeof p.x === 'number' && typeof p.y === 'number' && typeof p.theta === 'number') {
      return { x: p.x, y: p.y, theta: p.theta };
    }
  }
  return null;
}

/** The three strings for a form reset; all empty when unset. */
function seedPoseToForm(pose: unknown): Pick<InstanceFormValues, 'seed_x' | 'seed_y' | 'seed_theta'> {
  const parsed = asSeedPose(pose);
  return parsed
    ? { seed_x: String(parsed.x), seed_y: String(parsed.y), seed_theta: String(parsed.theta) }
    : { seed_x: '', seed_y: '', seed_theta: '' };
}

/** The model's prefix when it has one, otherwise the global setting (undefined until it arrives). */
function selectedPrefix(modelPrefix: string | null | undefined, globalPrefix: string | undefined): string | undefined {
  const own = modelPrefix?.trim();
  return own ? own : globalPrefix;
}

/** The three position fields, shared by mobile and fixed families; the section title says initial or installed position. */
const POSE_FIELDS = [
  { name: 'seed_x', label: 'robots.instances.form.seedX' },
  { name: 'seed_y', label: 'robots.instances.form.seedY' },
  { name: 'seed_theta', label: 'robots.instances.form.seedTheta' },
] as const;

/** Columns dropped first on a narrow card, in order: capabilities, position, organization. */
const NARROW_DROP = ['capabilities_override', 'seed_pose', 'organization_id'];

interface InstalledSoftware {
  package_name: string;
  version: string;
  state: string;
}

/**
 * Node combo in the edit dialog: lists the overlay nodes of the solutions this instance is
 * placed in (`placements`) as "number - name (x, y)" and fills x and y on pick; theta stays
 * manual. With several placements, the solution is picked first; editing x or y by hand returns to
 * manual entry. Not shown in the add dialog: a new instance is in no solution yet, so there is no
 * node source.
 */
function SeedNodePicker({
  placements,
  control,
  onPick,
}: {
  placements: Placement[];
  control: Control<InstanceFormValues>;
  onPick: (x: number, y: number) => void;
}) {
  const { t } = useTranslation('solution');
  const [solutionId, setSolutionId] = useState(placements[0]?.solution_id);
  const { doc } = useOverlayDocument(solutionId);
  const [x, y] = useWatch({ control, name: ['seed_x', 'seed_y'] });
  const current = doc.nodes.find((n) => String(n.position.x) === x && String(n.position.y) === y)?.id ?? '';
  return (
    <Box sx={{ display: 'flex', gap: 1, mb: 1 }}>
      {placements.length > 1 && (
        <TextField
          select
          label={t('robots.instances.form.nodeSolution')}
          value={solutionId ?? ''}
          onChange={(e) => setSolutionId(e.target.value)}
          sx={{ minWidth: 160 }}
        >
          {placements.map((p) => (
            <MenuItem key={p.solution_id} value={p.solution_id}>
              {p.solution_name}
            </MenuItem>
          ))}
        </TextField>
      )}
      {/* The empty choice is "typed by hand": the position fields below hold a pose no node has. */}
      <PickField
        value={current}
        onChange={(id) => {
          const node = doc.nodes.find((n) => n.id === id);
          if (node) onPick(node.position.x, node.position.y);
        }}
        options={doc.nodes.map((n) => ({
          id: n.id,
          label: n.label ? `${n.id} · ${n.label}` : n.id,
          hint: `(${n.position.x}, ${n.position.y})`,
        }))}
        name={t('robots.instances.form.node')}
        label={t('robots.instances.form.node')}
        noneLabel={t('robots.instances.form.nodeManual')}
        sx={{ minWidth: 240, flex: 1 }}
      />
    </Box>
  );
}

/**
 * One line under the three position fields: the first error, when there is one. What an empty
 * position means is on the section title's tooltip.
 */
function PoseHelpLine({ control }: { control: Control<InstanceFormValues> }) {
  const { errors } = useFormState({ control, name: ['seed_x', 'seed_y', 'seed_theta'] });
  const message = errors.seed_x?.message ?? errors.seed_y?.message ?? errors.seed_theta?.message;
  if (!message) return null;
  return (
    <FormHelperText error sx={{ mx: 0 }}>
      {message}
    </FormHelperText>
  );
}

function softwareOf(row: RobotInstance): InstalledSoftware[] {
  return Array.isArray(row.software)
    ? (row.software as unknown[]).filter(
        (s): s is InstalledSoftware =>
          typeof s === 'object' && s !== null && typeof (s as InstalledSoftware).package_name === 'string',
      )
    : [];
}

/**
 * Robot instances (physical units) of the selected model, filtered by `model_id`.
 *
 * The parent renders this with `key={model.id}`, so switching models remounts the panel and the
 * initial `useCrudResource` filter locks to the new model.
 *
 * Adding opens the batch dialog (default prefix: model, then global setting). The line under the
 * serial shows installed software versions (read-only), the placement column links the assigned
 * solutions, and an icon button leads to the software screen. Live measurement and localization
 * state belong to operations; runtime values are never copied here.
 */
export default function RobotInstancePanel({
  model,
  canWrite,
  globalPrefix,
  namedByTab,
}: {
  model: RobotModel;
  canWrite: boolean;
  /** Global robot batch prefix, read once by the parent so a model switch does not refetch settings. */
  globalPrefix: string | undefined;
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
  const crud = useCrudResource<RobotInstance, UpsertRobotInstance>('robot-instances', {
    filters: { model_id: model.id },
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
  const fixed = isFixedKind(robotKindOf(model.robot_kind));
  const [batchOpen, setBatchOpen] = useState(false);
  // Prefix prefill order: model, then global setting.
  const defaultPrefix = selectedPrefix(model.serial_prefix, globalPrefix);

  // Model swap (see ADR-069): candidates are other models of the same kind. Generic models are
  // candidates only while this instance is still on a generic model (real -> generic is a 409 on the
  // server too). Read once on open.
  const [swapFor, setSwapFor] = useState<RobotInstance | null>(null);
  const [swapOptions, setSwapOptions] = useState<SwapOption[]>([]);
  const [swapBusy, setSwapBusy] = useState(false);
  const openSwap = useCallback(
    async (row: RobotInstance) => {
      setSwapFor(row);
      setSwapOptions([]);
      try {
        const candidates = await fetchAllPages<RobotModel>('/robot-models', {
          sort: 'name:asc',
          filters: { robot_kind: model.robot_kind },
        });
        setSwapOptions(
          candidates
            .filter((m) => m.id !== model.id && (!m.is_system || model.is_system))
            .map((m) => {
              const slots = summarizeCellArray(parseCellArray(m.payload_slots));
              return {
                id: m.id,
                name: systemName(t, m.name, m.is_system),
                generic: m.is_system,
                meta: [
                  m.drive ? t(`robots.drive.${m.drive}`, { defaultValue: m.drive }) : null,
                  slots.count > 0 ? t('robots.instances.swap.slots', { count: slots.count }) : null,
                  m.max_payload_kg != null ? `${m.max_payload_kg} kg` : null,
                ]
                  .filter(Boolean)
                  .join(' · '),
              };
            }),
        );
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      }
    },
    [model, t, tc, dispatch],
  );
  const applySwap = useCallback(
    async (modelId: string) => {
      if (!swapFor) return;
      setSwapBusy(true);
      try {
        await apiClient.put<RobotInstance>(`/robot-instances/${swapFor.id}/model`, { model_id: modelId });
        const target = swapOptions.find((o) => o.id === modelId)?.name ?? modelId;
        dispatch(
          notificationEnqueued(t('robots.instances.swap.done', { serial: swapFor.serial_number, model: target }), 'success'),
        );
        setSwapFor(null);
        // This panel shows only the current model's instances; the swapped instance moves to the new model's list.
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

  // Preserve on save what the form does not edit: `capability_params_override`.
  const [originalParamsOverride, setOriginalParamsOverride] = useState<unknown>(null);

  const formSchema = useMemo(() => {
    const seedField = z
      .string()
      .trim()
      .refine((v) => v === '' || Number.isFinite(Number(v)), t('robots.instances.validation.seedNumber'));
    return z
      .object({
        serial_number: z.string().trim().min(1, t('robots.instances.validation.serialRequired')),
        capabilities_override: z.array(z.string()),
        seed_x: seedField,
        seed_y: seedField,
        seed_theta: seedField,
        organization_id: z.string(),
      })
      .refine(
        (v) => {
          const filled = [v.seed_x, v.seed_y, v.seed_theta].filter((s) => s.trim() !== '').length;
          return filled === 0 || filled === 3;
        },
        { message: t('robots.instances.validation.seedAllOrNone'), path: ['seed_theta'] },
      );
  }, [t]);
  const form = useForm<InstanceFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const resetForm = useCallback(
    (data: RobotInstance | null) => {
      setOriginalParamsOverride(data?.capability_params_override ?? null);
      form.reset({
        serial_number: data?.serial_number ?? '',
        capabilities_override: asStringArray(data?.capabilities_override),
        ...seedPoseToForm(data?.seed_pose),
        organization_id: data?.organization_id ?? '',
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<RobotInstance, UpsertRobotInstance>(crud, resetForm);
  // The row says that a live solution holds the robot, so no delete is asked for then. That a running
  // simulation does shows only when the server refuses; the row is read again at that point, as the
  // robot may have been assigned since.
  const [refused, setRefused] = useState<{ row: RobotInstance; solutions: Placement[] } | null>(null);
  const onDeleteRefused = async (row: RobotInstance, error: unknown) => {
    if (!placementsRefusing(error, row)) return;
    const now = await crud.getForEdit(row.id).then((read) => read.data, () => row);
    const solutions = placementsRefusing(error, now) ?? [];
    if (solutions.length > 0) setRefused({ row: now, solutions });
  };
  const closeDelete = () => {
    setRefused(null);
    edit.closeDelete();
  };
  const deletingRow = edit.deleting?.row;
  const heldLive = deletingRow ? livePlacements(deletingRow) : [];
  const deleteBlocked = refused ?? (deletingRow && heldLive.length > 0 ? { row: deletingRow, solutions: heldLive } : null);
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  // Solutions the edited instance is placed in, the node combo's source (empty while adding).
  const editingRow = edit.editing ? crud.items.find((r) => r.id === edit.editing?.id) : undefined;
  const editingPlacements = editingRow ? placementsOf(editingRow) : [];

  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'serial_number',
        headerName: t('robots.instances.columns.serial'),
        flex: 1,
        minWidth: 140,
        renderCell: (params) => {
          const software = softwareOf(params.row as RobotInstance);
          return (
            <Stack sx={{ minWidth: 0, justifyContent: 'center', height: '100%' }}>
              <Typography variant="body2" noWrap>
                {String(params.value)}
              </Typography>
              {/*
 * The sub-line is excluded from the cell's accessible name, so code that finds rows by serial
 * (e2e `rowByName`) and screen readers address the cell by the serial alone.
 */}
              <Typography
                variant="caption"
                color={software.length ? 'text.secondary' : 'probe.textFaint'}
                noWrap
                aria-hidden
              >
                {software.length
                  ? software.map((s) => `${s.package_name} ${s.version}`).join(' · ')
                  : t('robots.instances.noSoftware')}
              </Typography>
            </Stack>
          );
        },
      },
      {
        field: 'capabilities_override',
        headerName: t('robots.instances.columns.override'),
        width: 96,
        sortable: false,
        renderCell: (params) => {
          const overrides = asStringArray(params.value);
          // A fact, not a condition: text, the inherited case fainter.
          return overrides.length > 0 ? (
            <Typography variant="caption">{t('robots.instances.overridden', { count: overrides.length })}</Typography>
          ) : (
            <Typography variant="caption" color="probe.textFaint">
              {t('robots.instances.inherited')}
            </Typography>
          );
        },
      },
      {
        // Persistent seed pose: registration data, not the runtime position. For the fixed family the
        // same value is the installed position.
        field: 'seed_pose',
        headerName: fixed ? t('robots.instances.columns.installPose') : t('robots.instances.columns.seedPose'),
        width: 112,
        sortable: false,
        renderCell: (params) => {
          const pose = asSeedPose(params.value);
          return pose ? (
            <Typography variant="caption" sx={{ fontVariantNumeric: 'tabular-nums' }}>
              {`(${pose.x.toFixed(1)}, ${pose.y.toFixed(1)})`}
            </Typography>
          ) : (
            <Typography variant="caption" color="probe.textFaint">
              {t('robots.instances.seedUnset')}
            </Typography>
          );
        },
      },
      {
        field: 'organization_id',
        headerName: t('robots.instances.columns.organization'),
        flex: 1,
        minWidth: 100,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
      {
        // Solutions whose assignment rows point at this instance.
        field: 'placements',
        headerName: t('robots.instances.columns.placement'),
        flex: 1,
        minWidth: 100,
        sortable: false,
        renderCell: (params) => {
          const placements = placementsOf(params.row as RobotInstance);
          if (placements.length === 0) {
            return (
              <Typography variant="caption" color="probe.textFaint">
                {t('robots.instances.unplaced')}
              </Typography>
            );
          }
          const first = placements[0];
          return (
            <Stack sx={{ minWidth: 0, justifyContent: 'center', height: '100%' }}>
              <Typography
                variant="body2"
                noWrap
                component={RouterLink}
                to={`/solutions/${first.solution_id}`}
                sx={{ color: 'primary.main', textDecoration: 'none' }}
              >
                {first.solution_name}
              </Typography>
              <Typography variant="caption" color="text.secondary" noWrap>
                {t(`solutions.lifecycle.${first.lifecycle}`, first.lifecycle)}
                {placements.length > 1
                  ? ` · ${t('robots.instances.morePlacements', { count: placements.length - 1 })}`
                  : ''}
              </Typography>
            </Stack>
          );
        },
      },
      {
        // Header reads "operations", not "state": live state is not copied, only linked.
        field: '_runtime',
        headerName: t('robots.instances.columns.runtime'),
        width: 72,
        sortable: false,
        filterable: false,
        renderCell: (params) => (
          <InstanceRuntimeLink to={`/fleet?robot=${encodeURIComponent(String(params.row.id))}`} />
        ),
      },
    ],
    [t, fixed, orgLabel],
  );
  const [countersOf, setCountersOf] = useState<RobotInstance | null>(null);
  // Row actions: swap, counters, software, edit, delete with write permission; otherwise counters and software.
  const visibleColumns = useMemo(
    () => fitColumns(columns, boxWidth - 2, NARROW_DROP, actionColumnWidth(canWrite ? 5 : 2)),
    [columns, boxWidth, canWrite],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    // An empty override is stored as "inherit from model" (null).
    const merged = normalizeChips(values.capabilities_override);
    const seedFilled = values.seed_x.trim() !== '';
    const body: EveryField<UpsertRobotInstance> = {
      model_id: model.id,
      serial_number: values.serial_number,
      capabilities_override: merged.length > 0 ? merged : null,
      capability_params_override: originalParamsOverride,
      seed_pose: seedFilled
        ? { x: Number(values.seed_x), y: Number(values.seed_y), theta: Number(values.seed_theta) }
        : null,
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
                {t('robots.instances.title')}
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
        // Row actions in order: swap, counters, software, edit, delete. Swap is secondary, so it is grey.
        rowActionCount={canWrite ? 3 : 2}
        rowActions={(row) => (
          <>
            {canWrite && (
              // Model swap uses the `swap` glyph (icon-map); the tooltip carries the meaning.
              <RowIconButton
                title={t('robots.instances.swap.action')}
                tooltip={`${t('robots.instances.swap.action')} — ${t('robots.instances.swap.tip')}`}
                onClick={(e) => {
                  e.stopPropagation();
                  void openSwap(row);
                }}
              >
                <SwapHoriz />
              </RowIconButton>
            )}
            <RowIconButton
              title={t('robots.instances.counters.action')}
              onClick={(e) => {
                e.stopPropagation();
                setCountersOf(row);
              }}
            >
              <History />
            </RowIconButton>
            {/*
 * Manage in software (`server` glyph, icon-map). The software screen keeps tab and scope out of
 * the URL, so the link only reaches the screen; a deep link to the instances tab would come with
 * changing that.
 */}
            <RowIconButton component={RouterLink} to="/master/sw-packages" title={t('robots.instances.softwareLink')}>
              <Dns />
            </RowIconButton>
          </>
        )}
      />

      <BatchCreateDialog
        // The settings may arrive after the first render; re-key so the default prefix is applied when it changes.
        key={defaultPrefix ?? ''}
        open={batchOpen}
        onClose={() => setBatchOpen(false)}
        onCreated={() => crud.refresh()}
        resource="robot-instances"
        ownerKey="model_id"
        ownerId={model.id}
        ownerName={systemName(t, model.name, model.is_system)}
        defaultPrefix={defaultPrefix}
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('robots.instances.form.createTitle', { model: systemName(t, model.name, model.is_system) })}
        editTitle={t('robots.instances.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="serial_number"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('robots.instances.form.serial')}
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
          name="capabilities_override"
          control={form.control}
          render={({ field }) => (
            <Autocomplete
              multiple
              freeSolo
              options={asStringArray(model.capabilities)}
              value={field.value}
              onChange={(_, value) => field.onChange(normalizeChips(value))}
              renderTags={(value, getTagProps) =>
                value.map((option, index) => (
                  <Chip label={option} {...getTagProps({ index })} key={option} />
                ))
              }
              renderInput={(params) => (
                <TextField
                  {...params}
                  label={<HintLabel label={t('robots.instances.form.override')} hint={t('robots.instances.form.overrideHelp')} />}
                />
              )}
            />
          )}
        />
        <Box>
          <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: 0.5 }}>
            {fixed ? (
              model.reach_mm != null ? (
                <HintLabel
                  label={t('robots.instances.form.installPoseTitle')}
                  hint={t('robots.instances.form.reachNote', { reach: model.reach_mm })}
                />
              ) : (
                t('robots.instances.form.installPoseTitle')
              )
            ) : (
              <HintLabel label={t('robots.instances.form.seedPoseTitle')} hint={t('robots.instances.form.seedHelp')} />
            )}
          </Typography>
          {editingPlacements.length > 0 && (
            <SeedNodePicker
              key={editingRow?.id}
              placements={editingPlacements}
              control={form.control}
              onPick={(x, y) => {
                form.setValue('seed_x', String(x), { shouldDirty: true, shouldValidate: true });
                form.setValue('seed_y', String(y), { shouldDirty: true, shouldValidate: true });
              }}
            />
          )}
          <Box sx={{ display: 'flex', gap: 1 }}>
            {POSE_FIELDS.map(({ name, label }) => (
              <Controller
                key={name}
                name={name}
                control={form.control}
                render={({ field, fieldState }) => (
                  <TextField
                    {...field}
                    {...withUnit(t(label), { htmlInput: { inputMode: 'decimal' } })}
                    fullWidth
                    error={!!fieldState.error}
                  />
                )}
              />
            ))}
          </Box>
          {/* Help and errors of the three fields go on one line below them, so they do not wrap inside the narrow fields. */}
          <PoseHelpLine control={form.control} />
        </Box>
      </CrudEditFormDialog>

      {deleteBlocked ? (
        <RobotDeleteBlockedDialog
          serial={deleteBlocked.row.serial_number}
          solutions={deleteBlocked.solutions}
          onClose={closeDelete}
        />
      ) : (
        <CrudConfirmDeleteDialog
          edit={edit}
          targetName={(row) => row.serial_number}
          onRefused={(row, error) => void onDeleteRefused(row, error)}
        />
      )}

      {countersOf && (
        <RobotCountersDialog key={countersOf.id} robot={countersOf} onClose={() => setCountersOf(null)} />
      )}

      <TypeSwapDialog
        open={swapFor !== null}
        title={t('robots.instances.swap.title')}
        subtitle={t('robots.instances.swap.subtitle', { serial: swapFor?.serial_number ?? '' })}
        note={t('robots.instances.swap.note')}
        emptyText={t('robots.instances.swap.empty')}
        pickLabel={t('robots.instances.swap.pick')}
        applyLabel={t('robots.instances.swap.apply')}
        options={swapOptions}
        busy={swapBusy}
        onClose={() => setSwapFor(null)}
        onApply={(id) => void applySwap(id)}
      />
    </Box>
  );
}
