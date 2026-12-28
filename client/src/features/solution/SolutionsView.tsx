import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, Stack, TextField, Tooltip, Typography } from '@mui/material';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { ContentCopy as CopyIcon, DeleteOutline as DeleteIcon } from '../../components/icons';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import { useNavigate, useParams } from 'react-router-dom';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { usePermission } from '../auth/usePermission';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { type components } from '../../api/types';
import SourceChoice from '../../components/master/SourceChoice';
import { OrganizationFilter, OrganizationSelect } from '../master/OrganizationField';
import { useOrganizationLabel, useOrganizations } from '../master/useOrganizations';
import { useOrganizationFilter } from '../master/useOrganizationFilter';
import { narrowByOrganization } from '../master/organizationScope';
import { isRunning, robotCountOf, updateAvailable } from './solutionMeta';
import LifecycleChip from './LifecycleChip';
import { formatDate } from '../../lib/dateFormat';
import { SimulatorSelect } from './RunModeFields';
import { useSimulatorCandidates } from './runMode';
import FleetInstallFields from './FleetInstallFields';
import {
  DEFAULT_FLEET,
  fleetBody,
  fleetProblems,
  fleetUsage,
  hasProblems,
  isChoiceRefusal,
  problemsFromRefusal,
  useFleetChoiceData,
  type FleetChoice,
  type FleetProblems,
} from './fleetChoice';
import { useMapVersions } from '../master/useMapVersions';
import SolutionDetailView from './SolutionDetailView';
import { SearchField } from '../../components/master/FilterField';
import PageGuide from '../../components/layout/PageGuide';
import PickField from '../../components/master/PickField';
import { fs } from '../../theme/tokens';
import { compareNames } from '../../lib/nameOrder';

type Solution = components['schemas']['Solution'];
type SolutionRow = components['schemas']['SolutionRow'];
type CreateSolution = components['schemas']['CreateSolution'];
type BackgroundMap = components['schemas']['Map'];

/** Status filter chips; empty means all. Filters the lifecycle axis only; the detail speaks for the run axis. */
const LIFECYCLE_FILTERS = ['', 'live', 'draft', 'retired'] as const;

/** Where a new solution starts: empty, or a copy of another (ADR-020: reuse is copying). */
type Seed = 'blank' | 'copy';

interface FormValues {
  seed: Seed;
  /** The solution copied; only with `seed = copy`. */
  source_id: string;
  name: string;
  map_id: string;
  /**
   * Background version to pin; empty when the background has no published version (the server
   * reads that as no pin). The world pack is a promotion artifact, so it is not chosen here
   * (ADR-067).
   */
  map_version_id: string;
  organization_id: string;
  /**
   * The two simulators. Both are needed to start the solution, though it can be created without them.
   *
   * Run mode is not in the form: a new solution is a draft, and a draft runs in simulation.
   * Only the promotion gate takes it live (ADR-070, ADR-022).
   */
  sim_order_sw_instance_id: string;
  sim_robot_sw_instance_id: string;
}

const EMPTY_FORM: FormValues = {
  seed: 'blank',
  source_id: '',
  name: '',
  map_id: '',
  map_version_id: '',
  organization_id: '',
  sim_order_sw_instance_id: '',
  sim_robot_sw_instance_id: '',
};

/**
 * Solution management: list and detail on one page.
 *
 * The left list (452px) carries only what is needed to choose: name, status chip (plus
 * "update available"), organization, background @ version and robot count. The right pane
 * is the detail. The chosen solution lives in the URL, so `/solutions/:id` links from
 * elsewhere and the navigation after a copy all become a selection on this screen. Row
 * actions are copy and delete; delete locks for live or running solutions, matching the
 * server's 409.
 */
export default function SolutionsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const navigate = useNavigate();
  const dispatch = useAppDispatch();
  const { id: selectedId = null } = useParams();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<SolutionRow, CreateSolution>('solutions');
  const grid = useCrudGridModels(crud);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);

  // Background choices for the create form; list rows get the background name from the server.
  const [maps, setMaps] = useState<BackgroundMap[]>([]);
  useEffect(() => {
    let cancelled = false;
    void fetchAllPages<BackgroundMap>('/maps')
      .then((rows) => {
        if (!cancelled) setMaps(rows);
      })
      .catch(() => {
        /* The form says there is no registered background; the list itself is unaffected. */
      });
    return () => {
      cancelled = true;
    };
  }, []);

  const formSchema = useMemo(
    () =>
      z
        .object({
          seed: z.enum(['blank', 'copy']),
          source_id: z.string(),
          name: z.string().trim().min(1, t('solutions.validation.required')),
          map_id: z.string(),
          map_version_id: z.string(),
          // Organization is required by screen rule; the server treats it as an optional label (ADR-030).
          organization_id: z.string().min(1, t('solutions.validation.required')),
          sim_order_sw_instance_id: z.string(),
          sim_robot_sw_instance_id: z.string(),
        })
        // A copy keeps its source's background pin, so only an empty solution chooses one.
        .superRefine((values, ctx) => {
          const missing = values.seed === 'copy' ? 'source_id' : 'map_id';
          if (!values[missing]) {
            ctx.addIssue({ code: 'custom', path: [missing], message: t('solutions.validation.required') });
          }
        }),
    [t],
  );
  const form = useForm<FormValues>({ resolver: zodResolver(formSchema), defaultValues: EMPTY_FORM });

  const simulators = useSimulatorCandidates();
  const mapIdValue = useWatch({ control: form.control, name: 'map_id' });
  const seedValue = useWatch({ control: form.control, name: 'seed' });
  const sourceIdValue = useWatch({ control: form.control, name: 'source_id' });

  // The chosen organization narrows the candidates below; `narrowByOrganization` explains why
  // the narrowing happens in the form and what it keeps.
  const orgIdValue = useWatch({ control: form.control, name: 'organization_id' });
  const simOrderValue = useWatch({ control: form.control, name: 'sim_order_sw_instance_id' });
  const simRobotValue = useWatch({ control: form.control, name: 'sim_robot_sw_instance_id' });
  const mapCandidates = useMemo(
    () => narrowByOrganization(maps, orgIdValue, [mapIdValue]),
    [maps, orgIdValue, mapIdValue],
  );
  const orderSimCandidates = useMemo(
    () => narrowByOrganization(simulators.items, orgIdValue, [simOrderValue]),
    [simulators.items, orgIdValue, simOrderValue],
  );
  const robotSimCandidates = useMemo(
    () => narrowByOrganization(simulators.items, orgIdValue, [simRobotValue]),
    [simulators.items, orgIdValue, simRobotValue],
  );
  /** How many candidates were narrowed out, so the user need not hunt for why there are few. */
  const narrowedOut = useMemo(() => {
    if (!orgIdValue) return 0;
    const elsewhere = (rows: { organization_id?: string | null }[]) =>
      rows.filter((row) => row.organization_id && row.organization_id !== orgIdValue).length;
    return elsewhere(maps) + elsewhere(simulators.items);
  }, [maps, simulators.items, orgIdValue]);
  // Background version to pin; defaults to the newest once the list arrives (ADR-020: drafts pin too).
  const { versions, loading: versionsLoading, error: versionsError } = useMapVersions(mapIdValue);
  const mapVersionValue = useWatch({ control: form.control, name: 'map_version_id' });
  useEffect(() => {
    if (!mapVersionValue && versions.length > 0) form.setValue('map_version_id', versions[0].id);
  }, [form, mapVersionValue, versions]);

  // The fleet choice sits beside the form: its rules read the pair records and every
  // solution, not the form's own values.
  const [fleet, setFleet] = useState<FleetChoice>(DEFAULT_FLEET);
  const [fleetRefusal, setFleetRefusal] = useState<FleetProblems | null>(null);
  const resetForm = useCallback(() => {
    form.reset(EMPTY_FORM);
    setFleet(DEFAULT_FLEET);
    setFleetRefusal(null);
  }, [form]);
  // `openEdit` is intentionally not wired: definition edits go through the detail's lifecycle
  // gate, and this form's `CreateSolution` body differs from the server's `UpdateSolution`.
  const edit = useCrudEditDialog<SolutionRow, CreateSolution>(crud, resetForm);
  const fleetData = useFleetChoiceData(edit.dialog === 'create');
  const usage = useMemo(
    () => fleetUsage(fleetData.pairs, fleetData.solutions, null),
    [fleetData.pairs, fleetData.solutions],
  );
  const fleetIssues = useMemo(
    () => fleetRefusal ?? fleetProblems(fleet, usage, fleetData.installs),
    [fleetRefusal, fleet, usage, fleetData.installs],
  );
  const fleetBlocked = hasProblems(fleetIssues)
    ? fleetIssues.missing
      ? t('solutions.fleet.missing')
      : t('solutions.fleet.blockedCreate')
    : undefined;

  const { patchFilter, refresh } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });
  const lifecycleFilter = crud.query.filters.lifecycle ?? '';

  /**
   * Copy from a row or the detail: the add dialog opens on "copy" with that source chosen, since
   * the copy chooses its own fleet and simulators. One way in for one act.
   */
  const { openCreate } = edit;
  /**
   * The row a copy was opened from. The source list is read once, so a solution made a moment ago
   * may not be in it yet; the select keeps this one as an option so the field does not go blank.
   */
  const [cloneSource, setCloneSource] = useState<{ id: string; name: string } | null>(null);
  const openClone = useCallback(
    (source: { id: string; name: string; organization_id?: string | null }) => {
      setCloneSource({ id: source.id, name: source.name });
      openCreate();
      form.reset({
        ...EMPTY_FORM,
        seed: 'copy',
        source_id: source.id,
        name: t('detail.cloneName', { name: source.name }),
        organization_id: source.organization_id ?? '',
      });
    },
    [form, openCreate, t],
  );
  const sources = useMemo(
    () => [...fleetData.solutions].sort((a, b) => compareNames(a.name, b.name)),
    [fleetData.solutions],
  );
  const source = sources.find((row) => row.id === sourceIdValue) ?? null;
  const carryLines: { key: 'follows' | 'chooses' | 'unusable'; warn: boolean }[] = [
    { key: 'follows', warn: false },
    { key: 'chooses', warn: false },
    ...(source?.lifecycle === 'live' && source.fleet_sw_instance_id ? [{ key: 'unusable' as const, warn: true }] : []),
  ];
  const [cloning, setCloning] = useState(false);

  const { openDelete } = edit;
  const deleteRow = useCallback(
    (rowId: string) => {
      // Deleting the one on screen would leave the right pane with nothing to show, so the
      // selection is released as soon as the confirmation opens (the dialog holds the name).
      if (rowId === selectedId) void navigate('/solutions');
      void openDelete(rowId);
    },
    [navigate, openDelete, selectedId],
  );

  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('solutions.columns.name'),
        flex: 1,
        minWidth: 150,
        renderCell: (params) => {
          const row = params.row as SolutionRow;
          const version =
            row.map_version_no != null ? `@ v${row.map_version_no}` : t('solutions.unpinned');
          return (
            <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
              {/*
               * Status sits inline next to the name. The chip and sub-line are left out of the cell's
               * accessible name, so E2E code and screen readers find the row by its name alone; the
               * detail header reads the status.
               */}
              <Stack direction="row" alignItems="center" spacing={0.75} sx={{ minWidth: 0 }}>
                <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3, minWidth: 0 }}>
                  {row.name}
                </Typography>
                <LifecycleChip lifecycle={row.lifecycle} small decorative />
                {updateAvailable(row) && (
                  <Tooltip
                    title={t('solutions.updateAvailableHint', {
                      latest: row.map_latest_version_no,
                      pinned: row.map_version_no,
                    })}
                  >
                    <Chip
                      aria-hidden
                      color="warning"
                      variant="outlined"
                      label={t('solutions.updateAvailable')}
                      sx={{ height: 20, fontSize: fs.tag, flex: 'none' }}
                      data-testid="solution-update-available"
                    />
                  </Tooltip>
                )}
              </Stack>
              <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                {t('solutions.rowMeta', {
                  org: orgLabel(row.organization_id),
                  map: row.map_name,
                  version,
                  count: robotCountOf(row.robot_assignments),
                })}
              </Typography>
            </Stack>
          );
        },
      },
      {
        // Row actions: copy and delete in one column. CrudTable's icon column reserves 100px including
        // edit, which ate into the name in the 452px list; editing belongs to the detail here.
        field: '_actions',
        // The last column carries a header name, like the other ledger lists.
        headerName: tc('action.actions'),
        align: 'center',
        headerAlign: 'center',
        width: 92,
        sortable: false,
        filterable: false,
        disableColumnMenu: true,
        renderCell: (params) => {
          if (!canWrite) return null;
          const row = params.row as SolutionRow;
          // The server refuses live or running solutions with 409; lock before the press and give the
          // reason in the tooltip.
          const deleteReason =
            row.lifecycle === 'live'
              ? t('solutions.deleteBlocked.live')
              : isRunning(row.state)
                ? t('solutions.deleteBlocked.running')
                : null;
          return (
            // Row actions use `RowIconButton`, like other ledger rows. Clicks do not propagate to row selection.
            <Stack direction="row" alignItems="center" spacing={0.5} sx={{ height: '100%' }}>
              <RowIconButton
                title={t('detail.clone')}
                onClick={(event) => {
                  event.stopPropagation();
                  openClone(row);
                }}
              >
                <CopyIcon />
              </RowIconButton>
              <RowIconButton
                title={tc('action.delete')}
                tooltip={deleteReason ?? undefined}
                color="error"
                disabled={deleteReason !== null}
                onClick={(event) => {
                  event.stopPropagation();
                  deleteRow(row.id);
                }}
              >
                <DeleteIcon />
              </RowIconButton>
            </Stack>
          );
        },
      },
    ],
    [t, tc, orgLabel, canWrite, openClone, deleteRow],
  );

  /**
   * A copy in one request: the server takes the chosen organization, simulators and fleet with
   * the copy, so a refused fleet leaves no copy behind and goes back under its field.
   */
  const cloneFrom = async (values: FormValues) => {
    setCloning(true);
    try {
      const copy = await apiClient.post<Solution>(`/solutions/${values.source_id}/clone`, {
        name: values.name,
        organization_id: values.organization_id || null,
        sim_order_sw_instance_id: values.sim_order_sw_instance_id || null,
        sim_robot_sw_instance_id: values.sim_robot_sw_instance_id || null,
        ...fleetBody(fleet),
      });
      edit.closeDialog();
      refresh();
      void navigate(`/solutions/${copy.id}`);
    } catch (error) {
      if (isChoiceRefusal(error)) setFleetRefusal(problemsFromRefusal(fleet, error));
      else dispatch(notificationEnqueued(error instanceof Error ? error.message : String(error), 'error'));
    } finally {
      setCloning(false);
    }
  };

  const onSubmit = form.handleSubmit(async (values) => {
    if (fleetBlocked || cloning) return;
    if (values.seed === 'copy') {
      await cloneFrom(values);
      return;
    }
    // `environment_profile` is not sent: the screen does not decide it, so the server default
    // (SIMULATION) stands. Promotion sets live.
    const failed = await edit.submit({
      name: values.name,
      map_id: values.map_id,
      map_version_id: values.map_version_id || null,
      organization_id: values.organization_id || null,
      sim_order_sw_instance_id: values.sim_order_sw_instance_id || null,
      sim_robot_sw_instance_id: values.sim_robot_sw_instance_id || null,
      ...fleetBody(fleet),
    });
    if (failed) setFleetRefusal(problemsFromRefusal(fleet, failed));
  });

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('solutions.detailPlaceholderTitle'),
        }}
        list={
          <CrudTable
            title={t('solutions.title')}
            titleAdornment={<PageGuide page="solutions" />}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={(rowId) =>
              void navigate(String(rowId) === selectedId ? '/solutions' : `/solutions/${String(rowId)}`)
            }
            selectedRowId={selectedId}
            toolbarSlot={
              // Two rows: status chips and controls, neither wrapping.
              <Stack spacing={1} sx={{ flex: 1, minWidth: 0 }}>
                <Stack direction="row" spacing={0.75} data-testid="solution-lifecycle-filter">
                  {LIFECYCLE_FILTERS.map((value) => (
                    <Chip
                      key={value || 'all'}
                      clickable
                      label={value ? t(`solutions.lifecycle.${value}`) : t('solutions.filterAll')}
                      color={lifecycleFilter === value ? 'primary' : 'default'}
                      variant="outlined"
                      onClick={() => patchFilter('lifecycle', value)}
                    />
                  ))}
                </Stack>
                {/* Search, then organization: the same order as other lists. */}
                <Stack direction="row" spacing={1} sx={{ minWidth: 0 }}>
                  <SearchField placeholder={t('solutions.filterPlaceholder')} onChange={onNameFilterChange} />
                  <OrganizationFilter
                    organizations={orgs.organizations}
                    value={orgFilter.value}
                    onChange={orgFilter.onChange}
                  />
                </Stack>
              </Stack>
            }
            onAdd={canWrite ? edit.openCreate : undefined}
          />
        }
        detail={
          selectedId ? (
            // The detail scrolls inside itself: header and tabs stay put and the save bar sticks to the bottom.
            <Box sx={{ flex: 1, minHeight: 0, display: 'flex', flexDirection: 'column' }} data-testid="solution-detail">
              <SolutionDetailView onChanged={refresh} onClone={canWrite ? openClone : undefined} />
            </Box>
          ) : null
        }
      />

      {/* Create only (editing belongs to the detail), so the edit state never occurs and both titles match. */}
      <CrudEditFormDialog
        narrow
        edit={edit}
        createTitle={t('solutions.form.createTitle')}
        editTitle={t('solutions.form.createTitle')}
        onSubmit={(e) => void onSubmit(e)}
        blockedReason={fleetBlocked}
        busy={cloning}
      >
        <SourceChoice<Seed>
          label={t('solutions.form.seed')}
          value={seedValue}
          options={[
            { key: 'blank', label: t('solutions.form.seedBlank') },
            { key: 'copy', label: t('solutions.form.seedCopy') },
          ]}
          onChange={(next) => form.setValue('seed', next)}
        />
        {seedValue === 'copy' && (
          <Stack spacing={1}>
            <Controller
              name="source_id"
              control={form.control}
              render={({ field, fieldState }) => (
                <PickField
                  value={field.value ?? ''}
                  name={t('solutions.form.source')}
                  label={t('solutions.form.source')}
                  required
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                  testId="solution-clone-source"
                  onChange={(id) => {
                    field.onChange(id);
                    const picked = sources.find((row) => row.id === id);
                    if (picked) {
                      form.setValue('name', t('detail.cloneName', { name: picked.name }));
                      form.setValue('organization_id', picked.organization_id ?? '');
                    }
                  }}
                  // The solution the copy was opened from stays a choice even when the list leaves it out.
                  options={[
                    ...sources.map((row) => ({ id: row.id, label: row.name })),
                    ...(cloneSource && !sources.some((row) => row.id === cloneSource.id)
                      ? [{ id: cloneSource.id, label: cloneSource.name }]
                      : []),
                  ]}
                />
              )}
            />
            {/* What the copy takes along and what it chooses anew; a live source's fleet is not for it. */}
            <Stack
              spacing={0.5}
              sx={{ px: 1.5, py: 1, borderRadius: 1, bgcolor: 'probe.bgSubtle', border: 1, borderColor: 'divider' }}
              data-testid="solution-clone-carries"
            >
              {carryLines.map((line) => (
                <Stack key={line.key} direction="row" spacing={1.25} alignItems="baseline">
                  <Typography
                    variant="caption"
                    sx={{ width: 64, flex: 'none', fontWeight: 700, color: line.warn ? 'error.main' : 'text.secondary' }}
                  >
                    {t(`solutions.form.carries.${line.key}`)}
                  </Typography>
                  <Typography variant="caption" sx={{ fontWeight: 600, color: line.warn ? 'error.main' : 'text.primary' }}>
                    {t(`solutions.form.carries.${line.key}Value`, { source: source?.name ?? '' })}
                  </Typography>
                </Stack>
              ))}
            </Stack>
          </Stack>
        )}
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('solutions.form.name')}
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
          render={({ field, fieldState }) => (
            <OrganizationSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(value) => field.onChange(value ?? '')}
              required
              error={!!fieldState.error}
              helperText={
                fieldState.error?.message ??
                (narrowedOut > 0 ? t('solutions.form.orgNarrowed', { n: narrowedOut }) : undefined)
              }
            />
          )}
        />
        {/*
         * The two simulators. A new solution is a draft and a draft runs in simulation, so the mode is
         * not asked (the promotion gate takes it live; ADR-070, ADR-022). Saving works even when
         * they are empty: the server blocks start, not create (422 if either is missing). Blocking
         * creation on a site with no installs yet would make the screen stricter than the server,
         * so the fields only mark themselves required and leave the way open.
         */}
        <Stack spacing={0.75}>
          <Stack direction="row" spacing={1} flexWrap="wrap" useFlexGap>
            <Controller
              name="sim_order_sw_instance_id"
              control={form.control}
              render={({ field }) => (
                <SimulatorSelect
                  which="order"
                  value={field.value}
                  onChange={field.onChange}
                  items={orderSimCandidates}
                  loading={simulators.loading}
                />
              )}
            />
            <Controller
              name="sim_robot_sw_instance_id"
              control={form.control}
              render={({ field }) => (
                <SimulatorSelect
                  which="robot"
                  value={field.value}
                  onChange={field.onChange}
                  items={robotSimCandidates}
                  loading={simulators.loading}
                />
              )}
            />
          </Stack>
        </Stack>
        <FleetInstallFields
          value={fleet}
          onChange={(next) => {
            setFleet(next);
            setFleetRefusal(null);
          }}
          installs={fleetData.installs}
          usage={usage}
          problems={fleetIssues}
          loading={fleetData.loading}
        />
        {/* Background and version on one row; the page help explains version pinning. A copy keeps its source's. */}
        {seedValue === 'blank' && (
        <Stack direction="row" spacing={1.5} alignItems="flex-start">
        <Controller
          name="map_id"
          control={form.control}
          render={({ field, fieldState }) => (
            <PickField
              value={field.value ?? ''}
              name={t('solutions.form.background')}
              label={t('solutions.form.background')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              sx={{ flex: '2 1 0' }}
              onChange={(id) => {
                field.onChange(id);
                form.setValue('map_version_id', '');
              }}
              options={mapCandidates.map((l) => ({ id: l.id, label: l.name }))}
              noOptionsText={mapCandidates.length === 0 ? t('solutions.form.noBackgrounds') : undefined}
            />
          )}
        />
        <Controller
          name="map_version_id"
          control={form.control}
          render={({ field }) => (
            <PickField
              value={field.value ?? ''}
              onChange={field.onChange}
              name={t('solutions.form.mapVersion')}
              label={t('solutions.form.mapVersion')}
              disabled={!mapIdValue || versionsLoading || versions.length === 0}
              // An empty list says why on the closed field: still loading, nothing published, or the
              // read failed (opening the form again reads it again).
              placeholder={
                mapIdValue && versions.length === 0 && !versionsError
                  ? versionsLoading
                    ? t('solutions.form.mapVersionLoading')
                    : t('solutions.form.noMapVersions')
                  : undefined
              }
              error={versionsError !== null}
              helperText={versionsError !== null ? tc('crud.failed', { detail: versionsError }) : undefined}
              sx={{ flex: '1 1 0' }}
              testId="solution-map-version"
              options={versions.map((v) => ({ id: v.id, label: `v${v.version_no} · ${formatDate(v.created_at)}` }))}
            />
          )}
        />
        </Stack>
        )}
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
