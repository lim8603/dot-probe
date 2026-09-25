import { useCallback, useEffect, useMemo, useState } from 'react';
import { useLocation, useNavigate } from 'react-router-dom';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Button, Chip, Stack, TextField, Tooltip, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { UploadFile as UploadIcon } from '../../components/icons';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import VersionTab from '../../components/master/VersionTab';
import ReferenceTable from '../../components/master/ReferenceTable';
import type { VersionRow } from '../../components/master/versionRows';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { useMapVersions } from './useMapVersions';
import BackgroundImportWizard from './BackgroundImportWizard';
import BackgroundAddDialog, { type StagedBackground } from './BackgroundAddDialog';
import { originOf } from './mapVersionJobs';
import type { BackgroundEditorReturn } from '../background/BackgroundEditorView';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { apiClient, buildPageQuery } from '../../api/client';
import type { Paged } from '../../api/types';
import { ApiError, type components } from '../../api/types';
import EditToggleBar from '../../components/master/EditToggleBar';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';
import { SearchField } from '../../components/master/FilterField';
import { formatDate } from '../../lib/dateFormat';
import { fs } from '../../theme/tokens';

type BackgroundMap = components['schemas']['Map'];
type UpsertMap = components['schemas']['UpsertMap'];
type MapVersion = components['schemas']['MapVersion'];
type Solution = components['schemas']['Solution'];

interface BackgroundFormValues {
  name: string;
  /** Description of the background itself, independent of versions (ADR-065). */
  description: string;
  organization_id: string;
}

const EMPTY_FORM: BackgroundFormValues = {
  name: '',
  description: '',
  organization_id: '',
};

/**
 * Solutions pinning this background. The "Referencing solutions" table and each version row's
 * reference count read this one list, so a count never disagrees with the list. It needs no server
 * support of its own: `/solutions` takes an exact `map_id` filter and the pin is `map_version_id`.
 *
 * When the background changes, the previous result is dropped during render; resetting it in an
 * effect would serve the previous background's solutions as the new one's for a frame.
 */
function useMapSolutions(mapId: string | null): { rows: Solution[] | null; error: string | null } {
  const [fetched, setFetched] = useState<{ mapId: string; rows: Solution[]; error: string | null } | null>(null);
  const [prevMapId, setPrevMapId] = useState(mapId);
  if (mapId !== prevMapId) {
    setPrevMapId(mapId);
    if (fetched) setFetched(null);
  }
  useEffect(() => {
    if (!mapId) return undefined;
    let cancelled = false;
    void apiClient
      .get<Paged<Solution>>(
        `/solutions${buildPageQuery({ page: 0, pageSize: 50, sort: 'updated_at:desc', filters: { map_id: mapId } })}`,
      )
      .then((paged) => {
        if (!cancelled) setFetched({ mapId, rows: paged.items, error: null });
      })
      .catch((err: unknown) => {
        if (!cancelled) setFetched({ mapId, rows: [], error: err instanceof Error ? err.message : String(err) });
      });
    return () => {
      cancelled = true;
    };
  }, [mapId]);
  const current = mapId && fetched?.mapId === mapId ? fetched : null;
  return { rows: current && !current.error ? current.rows : null, error: current?.error ?? null };
}

/**
 * Background (`Map`) master data view: one master list plus a version lineage.
 *
 * A background is global master data: a versioned series of source CAD, drawing or BIM, derived
 * tiles and a coordinate system (ADR-020). One physical site is one background, and many solutions
 * pin its published versions. Published versions are immutable, so the version table is read-only
 * and an older version becomes current only by restoring it, which republishes it (ADR-065).
 *
 * "+ Add" covers import too (source = file or blank background, `BackgroundAddDialog`). A new
 * version of an existing background comes from "Publish new version" in the detail header, which
 * opens the wizard. World packs are promotion outputs (ADR-067), so their lineage is not shown here.
 *
 * The card uses the shared version UX: compose, versions and references tabs; the versions tab is
 * `VersionTab` (origin from `originOf`, reference counts from the pinning solutions) and references
 * are a `ReferenceTable`. Only here does "Edit" mean "Open editor": the page is replaced by the
 * editor, and on return the same row is selected again.
 *
 * Naming follows ADR-024: the UI says "background", code and API say `Map`/`maps`. The client alias
 * `BackgroundMap` avoids shadowing the global `Map`.
 */
export default function BackgroundsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const navigate = useNavigate();
  const location = useLocation();
  // Returning from the editor reselects the same row (on the versions tab after a save); read once as
  // initial state. The list is paged, so the name filter is set too: a row outside the first page
  // could not be selected.
  const returned = location.state as BackgroundEditorReturn | null;
  const crud = useCrudResource<BackgroundMap, UpsertMap>(
    'maps',
    returned?.name ? { filters: { name: returned.name } } : undefined,
  );
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedBackground,
    selectedId,
    toggle: toggleSelected,
    select: selectBackground,
  } = useMasterDetailSelection(crud.items, returned?.selectId ?? null);

  const [addOpen, setAddOpen] = useState(false);
  /** Wizard for a new version, a full-page screen shown instead of the list and detail while open. */
  const [wizard, setWizard] = useState<{
    seq: number;
    mapId: string;
    mapName: string;
    nextVersionNo: number;
    staged: StagedBackground | null;
  } | null>(null);
  // The tab belongs to the selected row; picking another row returns to the compose tab.
  const [tabFor, setTabFor] = useState<{ id: string; tab: string } | null>(
    returned?.tab ? { id: returned.selectId, tab: returned.tab } : null,
  );
  // Consumed once, so a page reload does not repeat it.
  useEffect(() => {
    if (returned) navigate(location.pathname, { replace: true, state: null });
  }, [returned, navigate, location.pathname]);
  const tab = selectedId && tabFor?.id === selectedId ? tabFor.tab : 'compose';

  // The version lineage and referencing solutions are read once in the view, so the version table,
  // properties, reference table and reference counts all see the same data.
  const mapVersions = useMapVersions(selectedId ? String(selectedId) : null);
  const latestVersion = mapVersions.versions[0] ?? null;
  // The editor opens a version, so there must be one. Rasters (PNG) open too, for calibration only.
  const editorBlocked = latestVersion ? null : t('backgrounds.detail.openEditorNoVersion');
  // Restoring does not change the reference table: pins do not move (ADR-065).
  const mapSolutions = useMapSolutions(selectedId ? String(selectedId) : null);
  const versionRows: VersionRow[] | null = useMemo(() => {
    if (mapVersions.loading) return null;
    return mapVersions.versions.map((version) => {
      const origin = originOf(version);
      return {
        version: version.version_no,
        publishedAt: version.created_at,
        publishedBy: version.created_by_name ?? null,
        origin:
          origin.kind === 'restored'
            ? { kind: 'restored', from: origin.from }
            : origin.kind === 'import'
              ? { kind: 'import', format: origin.format }
              : origin.kind === 'blank'
                ? { kind: 'blank' }
                : { kind: 'editor' },
        references: mapSolutions.rows ? mapSolutions.rows.filter((s) => s.map_version_id === version.id).length : null,
      };
    });
  }, [mapVersions.loading, mapVersions.versions, mapSolutions.rows]);
  const referenceRows = useMemo(
    () =>
      mapSolutions.rows
        ? mapSolutions.rows.map((solution) => ({
            solutionId: solution.id,
            solutionName: solution.name,
            lifecycle: solution.lifecycle,
            version: mapVersions.versions.find((v) => v.id === solution.map_version_id)?.version_no ?? null,
          }))
        : null,
    [mapSolutions.rows, mapVersions.versions],
  );

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('backgrounds.validation.required')),
        description: z.string(),
        organization_id: z.string(),
      }),
    [t],
  );

  const form = useForm<BackgroundFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // Editing covers name, description and organization only. Source type and file name are catalogue
  // values filled by publishing, so the form leaves them alone and sends them back unchanged.
  const [editingRow, setEditingRow] = useState<BackgroundMap | null>(null);
  const resetForm = useCallback(
    (data: BackgroundMap | null) => {
      setEditingRow(data);
      form.reset({
        name: data?.name ?? '',
        description: data?.description ?? '',
        organization_id: data?.organization_id ?? '',
      });
    },
    [form],
  );
  // The dialog is only for delete confirmation; name, description and organization are edited in the card.
  const edit = useCrudEditDialog<BackgroundMap, UpsertMap>(crud, resetForm);
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selectedBackground && editingFor === selectedBackground.id;
  const startEdit = () => {
    if (!selectedBackground || !canWrite) return;
    resetForm(selectedBackground);
    setEditingFor(selectedBackground.id);
  };
  const cancelEdit = () => setEditingFor(null);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // Left 452 px: only what is needed to pick a row. Source type and file name share a sub-line under
  // the name (both say which drawing it is); the creation date lives in the detail properties.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('backgrounds.columns.name'),
        flex: 1,
        minWidth: 200,
        renderCell: (params) => {
          const sub = [params.row.cad_source_type, params.row.cad_source_filename]
            .filter(Boolean)
            .join(' · ');
          return (
            <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
              <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3 }}>
                {String(params.row.name)}
              </Typography>
              {/*
               * The sub-line is excluded from the cell's accessible name, so code that finds rows by name (e2e
               * included) and screen readers address the cell by name alone.
               */}
              <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
                {sub || '—'}
              </Typography>
            </Stack>
          );
        },
      },
      {
        field: 'organization_id',
        headerName: t('organizations.field.label'),
        width: 120,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
    ],
    [t, orgLabel],
  );

  const bodyOf = (values: BackgroundFormValues): UpsertMap => ({
    name: values.name,
    description: values.description.trim() || null,
    cad_source_type: editingRow?.cad_source_type ?? null,
    cad_source_filename: editingRow?.cad_source_filename ?? null,
    organization_id: values.organization_id || null,
  });
  const saveInline = form.handleSubmit(async (values) => {
    if (!selectedBackground) return;
    setInlineSaving(true);
    try {
      // Optimistic locking: write with the ETag only when the server row still matches the row the card showed.
      const { data, etag } = await crud.getForEdit(selectedBackground.id);
      if (data.updated_at !== selectedBackground.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      await crud.update(selectedBackground.id, bodyOf(values), etag);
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

  const openWizard = (target: Omit<NonNullable<typeof wizard>, 'seq'>) =>
    setWizard((prev) => ({ seq: (prev?.seq ?? 0) + 1, ...target }));

  /** Restore: a background is always republished as a new version (sharing the asset folder, ADR-065). */
  const restore = async (row: VersionRow) => {
    const target = mapVersions.versions.find((v) => v.version_no === row.version);
    if (!target || !selectedBackground) return;
    try {
      const published = await apiClient.post<MapVersion>(`/maps/${selectedBackground.id}/versions/${target.id}/restore`, {});
      dispatch(notificationEnqueued(tc('versions.restored', { from: row.version, to: published.version_no }), 'success'));
      mapVersions.refresh();
      crud.refresh();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      throw error;
    }
  };

  return (
    <Box
      sx={{
        px: 3.5,
        py: 2,
        height: '100%',
        boxSizing: 'border-box',
        display: 'flex',
        flexDirection: 'column',
        gap: 1.5,
      }}
    >
      {addOpen && (
        <BackgroundAddDialog
          open
          onClose={() => setAddOpen(false)}
          onStaged={(staged) => {
            setAddOpen(false);
            crud.refresh();
            // A background just created: its first publish is v1.
            openWizard({ mapId: staged.map.id, mapName: staged.map.name, nextVersionNo: 1, staged });
          }}
          onBlankCreated={() => {
            setAddOpen(false);
            crud.refresh();
          }}
        />
      )}

      {wizard ? (
        <BackgroundImportWizard
          // Each open starts fresh: remount instead of a reset effect.
          key={`import-${wizard.seq}`}
          mapId={wizard.mapId}
          mapName={wizard.mapName}
          nextVersionNo={wizard.nextVersionNo}
          initialStaged={wizard.staged ? { file: wizard.staged.file, analysis: wizard.staged.analysis } : null}
          onClose={() => setWizard(null)}
          onBrowseList={() => {
            const mapId = wizard.mapId;
            setWizard(null);
            crud.refresh();
            selectBackground(mapId);
          }}
          onPublished={() => {
            // Publishing updates the catalogue row (source type, file name, version).
            crud.refresh();
            mapVersions.refresh();
          }}
        />
      ) : (
      <MasterDetailLayout
        placeholder={{
          title: t('backgrounds.detail.placeholderTitle'),
          description: t('backgrounds.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('backgrounds.title')}
            titleAdornment={<PageGuide page="backgrounds" />}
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
              // Passed without a wrapper element so the `fillHeight` layout holds.
              <>
                <SearchField placeholder={t('backgrounds.filterPlaceholder')} defaultValue={returned?.name ?? ''} onChange={onNameFilterChange} />
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canWrite ? () => setAddOpen(true) : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            // The server rejects deleting a pinned background with 409; lock the action up front and say why.
            deleteBlockedReason={(row) =>
              row.solution_count > 0 ? t('backgrounds.deleteBlocked', { count: row.solution_count }) : null
            }
          />
        }
        detail={
          selectedBackground ? (
            <MasterDetailShell
              title={selectedBackground.name}
              // The badge is the published version, read straight from the lineage so it never disagrees with the
              // version table below. Says so when nothing is published.
              titleAdornment={
                <Chip
                  color={latestVersion ? 'primary' : 'default'}
                  variant="outlined"
                  label={
                    latestVersion
                      ? t('backgrounds.detail.currentVersion', { version: latestVersion.version_no })
                      : t('backgrounds.detail.notPublished')
                  }
                />
              }
              subtitle={selectedBackground.description ?? undefined}
              headerEditor={
                editing ? (
                  <Controller
                    name="name"
                    control={form.control}
                    render={({ field, fieldState }) => (
                      <TextField
                        {...field}
                        fullWidth
                        label={t('backgrounds.form.name')}
                        error={!!fieldState.error}
                        helperText={fieldState.error?.message}
                      />
                    )}
                  />
                ) : undefined
              }
              editing={editing}
              footer={
                editing ? (
                  <EditToggleBar onCancel={cancelEdit} onSave={() => void saveInline()} saving={inlineSaving} />
                ) : undefined
              }
              tabs={{
                value: tab,
                onChange: (key) => setTabFor({ id: selectedBackground.id, tab: key }),
                items: [
                  { key: 'compose', label: tc('detail.compose') },
                  { key: 'versions', label: tc('versions.tab'), count: versionRows?.length },
                  // References are the third tab; compose holds only the property grid.
                  { key: 'references', label: t('references.tab'), count: referenceRows?.length },
                ],
              }}
              actions={
                canWrite ? (
                  <>
                    {/* For backgrounds, "Edit" is "Open editor", starting from the latest version. When it cannot open, the tooltip says why. */}
                    <Tooltip title={editorBlocked ?? ''}>
                      <span>
                        <Button
                          variant="outlined"
                          color="inherit"
                          disabled={mapVersions.loading || editorBlocked !== null}
                          data-testid="background-open-editor"
                          onClick={() => navigate(`/master/backgrounds/${selectedBackground.id}/editor`)}
                        >
                          {t('backgrounds.detail.openEditor')}
                        </Button>
                      </span>
                    </Tooltip>
                    {/* A new version of an existing background comes only from a file import (wizard); it is the primary action, so filled. */}
                    <Button
                      variant="contained"
                      startIcon={<UploadIcon />}
                      onClick={() =>
                        openWizard({
                          mapId: selectedBackground.id,
                          mapName: selectedBackground.name,
                          nextVersionNo: (latestVersion?.version_no ?? 0) + 1,
                          staged: null,
                        })
                      }
                    >
                      {t('backgrounds.detail.newVersion')}
                    </Button>
                  </>
                ) : undefined
              }
              onEdit={canWrite ? startEdit : undefined}
              attributes={tab !== 'compose' ? undefined : [
                {
                  label: t('organizations.field.label'),
                  value: orgLabel(selectedBackground.organization_id),
                  editor: editing ? (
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
                  ) : undefined,
                },
                {
                  label: t('backgrounds.detail.sourceFile'),
                  value: latestVersion?.source_filename ?? selectedBackground.cad_source_filename,
                },
                {
                  label: t('backgrounds.detail.sourceType'),
                  value: latestVersion?.source_format ?? selectedBackground.cad_source_type,
                },
                // Coordinate system, origin and scale belong to the published version, not the background (ADR-028).
                {
                  label: t('backgrounds.detail.crs'),
                  value: latestVersion
                    ? `${latestVersion.crs.y_axis_down ? 'Y↓' : 'Y↑'} · m`
                    : t('backgrounds.detail.notPublished'),
                },
                {
                  label: t('backgrounds.detail.origin'),
                  value: latestVersion
                    ? `(${latestVersion.crs.origin_x.toFixed(1)}, ${latestVersion.crs.origin_y.toFixed(1)})`
                    : t('backgrounds.detail.notPublished'),
                },
                {
                  label: t('backgrounds.detail.scale'),
                  value: latestVersion
                    ? t('backgrounds.detail.scaleValue', { metres: latestVersion.crs.unit_scale })
                    : t('backgrounds.detail.notPublished'),
                },
                {
                  label: t('backgrounds.detail.extent'),
                  value: latestVersion
                    ? t('backgrounds.import.crs.extentValue', {
                        width: (latestVersion.extent.max_x - latestVersion.extent.min_x).toFixed(1),
                        height: (latestVersion.extent.max_y - latestVersion.extent.min_y).toFixed(1),
                      })
                    : t('backgrounds.detail.notPublished'),
                },
                {
                  label: t('backgrounds.detail.createdAt'),
                  value: formatDate(selectedBackground.created_at),
                },
              ]}
              // Read mode shows the description as the subtitle; while editing it is a full-width field after the grid.
              extra={
                editing ? (
                  <Controller
                    name="description"
                    control={form.control}
                    render={({ field }) => (
                      <TextField
                        {...field}
                        fullWidth
                        multiline
                        minRows={2}
                        label={t('backgrounds.form.description')}
                        placeholder={t('backgrounds.form.descriptionPlaceholder')}
                      />
                    )}
                  />
                ) : undefined
              }
            >
              {tab === 'versions' ? (
                <VersionTab
                  rows={versionRows}
                  error={mapVersions.error}
                  label={t('backgrounds.versions.title')}
                  canRestore={canWrite}
                  restoreOutcome={{ bump: true, next: (latestVersion?.version_no ?? 0) + 1 }}
                  onRestore={restore}
                  rowEdit={
                    canWrite
                      ? {
                          onEdit: (row) => {
                            const target = mapVersions.versions.find((v) => v.version_no === row.version);
                            if (target) navigate(`/master/backgrounds/${selectedBackground.id}/editor?from=${target.id}`);
                          },
                        }
                      : undefined
                  }
                  truncated={mapVersions.truncated}
                />
              ) : tab === 'references' ? (
                <Box data-testid="background-references">
                  <ReferenceTable rows={referenceRows} error={mapSolutions.error} latest={latestVersion?.version_no ?? null} />
                </Box>
              ) : null}
            </MasterDetailShell>
          ) : null
        }
      />
      )}

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
