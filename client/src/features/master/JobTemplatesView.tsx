import { useCallback, useEffect, useMemo, useState } from 'react';
import { Alert, Box, Button, Chip, Stack, TextField, Typography } from '@mui/material';
import { ArrowDownward as ArrowDownIcon } from '../../components/icons';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import VersionTab from '../../components/master/VersionTab';
import EditToggleBar from '../../components/master/EditToggleBar';
import ReferenceTable from '../../components/master/ReferenceTable';
import { pinNoteFor, sortNewestFirst, toVersionRow, type VersionRow } from '../../components/master/versionRows';
import { downloadJson, fileNameSafe } from '../../components/master/downloadFile';
import PickField from '../../components/master/PickField';
import { fs } from '../../theme/tokens';
import { formatDate } from '../../lib/dateFormat';
import { systemName } from '../../lib/systemNames';
import JobTemplateAddDialog from './JobTemplateAddDialog';
import MissionSkeletonEditor, { type PackOption } from './MissionSkeletonEditor';
import {
  type SkeletonStep,
  isSkeletonValid,
  parseSkeleton,
  serializeSkeleton,
} from './jobTemplateMeta';
import { usePayloads } from './useDriveRows';
import { useReferenceList, useVersionList } from './useVersions';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { ApiError, type components } from '../../api/types';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';
import { SearchField } from '../../components/master/FilterField';
import CountChip from '../../components/CountChip';

type JobTemplate = components['schemas']['JobTemplate'];
type UpsertJobTemplate = components['schemas']['UpsertJobTemplate'];
type WorkInstructionPack = components['schemas']['WorkInstructionPack'];
type JobTemplateVersion = components['schemas']['JobTemplateVersion'];
type JobTemplateReference = components['schemas']['JobTemplateReference'];

/**
 * Work instructions offered as options for PackRef steps. There is no approval state (ADR-065): the
 * version a live solution pins is the one in use, and references point at the head id.
 */
function usePacks(): PackOption[] {
  const [packs, setPacks] = useState<PackOption[]>([]);
  useEffect(() => {
    let cancelled = false;
    void fetchAllPages<WorkInstructionPack>('/work-instructions', { sort: 'created_at:desc' })
      .then((rows) => {
        if (cancelled) return;
        setPacks(rows.map((p) => ({ id: p.id, name: p.name })));
      })
      .catch(() => {
        if (!cancelled) setPacks([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  return packs;
}

/**
 * Read-only view of the mission skeleton as a step chain.
 *
 * It shows the server's `mission_skeleton` as is. The mockup's DAG with branches and syncs, the
 * parameter slots and the mission preview are not drawn: the skeleton is by contract a sequential
 * array, and drawing branches that do not exist would make the screen promise more than the contract.
 */
function MissionSkeletonChain({
  steps,
  packNameById,
}: {
  steps: SkeletonStep[];
  packNameById: Map<string, string>;
}) {
  const { t } = useTranslation('solution');
  if (steps.length === 0) {
    return (
      <Typography variant="body2" color="probe.textFaint">
        {t('jobTemplates.detail.noSteps')}
      </Typography>
    );
  }
  return (
    <Stack alignItems="flex-start">
      {steps.map((step, index) => (
        <Box key={step.key} sx={{ width: '100%', maxWidth: 420 }}>
          <Stack
            spacing={0.75}
            sx={{ px: 1.75, py: 1.25, border: '1px solid', borderColor: 'divider', borderRadius: 1.25 }}
          >
            <Stack direction="row" alignItems="center" spacing={1}>
              <Chip
                label={index + 1}
                sx={{ height: 20, minWidth: 20, fontWeight: 700 }}
              />
              <Typography
                sx={{
                  fontSize: fs.badge,
                  fontWeight: 700,
                  letterSpacing: '.03em',
                  textTransform: 'uppercase',
                  color: step.kind === 'PackRef' ? 'secondary.main' : 'text.secondary',
                }}
              >
                {t(`jobTemplates.steps.kinds.${step.kind}`)}
              </Typography>
            </Stack>
            <Typography sx={{ fontSize: fs.body, fontWeight: 600 }}>
              {step.kind === 'PackRef'
                ? // A broken (deleted) pack reference says so; a blank would read as an empty step.
                  (packNameById.get(step.pack_id) ?? t('jobTemplates.detail.unknownPack'))
                : step.action || '—'}
            </Typography>
            {step.target && (
              // The node is a literal id or a `{placeholder}`, which the order fills in.
              <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>
                @ {step.target}
              </Typography>
            )}
          </Stack>
          {index < steps.length - 1 && (
            <ArrowDownIcon sx={{ fontSize: 18, color: 'probe.textFaint', ml: 2, my: 0.25 }} />
          )}
        </Box>
      ))}
    </Stack>
  );
}

/** Local draft for card editing, bound to the head row (id and version). */
interface TemplateDraft {
  id: string;
  version: number;
  name: string;
  description: string;
  organization_id: string;
  /** Payload type the orders carry; `''` = none said. */
  payload_id: string;
  steps: SkeletonStep[];
}

const draftOf = (row: JobTemplate): TemplateDraft => ({
  id: row.id,
  version: row.version,
  name: row.name,
  description: row.description ?? '',
  organization_id: row.organization_id ?? '',
  payload_id: row.payload_id ?? '',
  steps: parseSkeleton(row.mission_skeleton),
});

/**
 * Job template master data view: one master list plus mission skeleton editing (ADR-021).
 *
 * A job template is a stored, reusable mission skeleton with no instance tier; operations fill in
 * its parameters to create missions. The skeleton is a sequence of steps (Primitive = standard
 * action, PackRef = reference to a work instruction head) and is edited in the card: the header's
 * "Edit" unlocks name, description, organization, payload type and skeleton, and the save bar
 * announces "saving creates v{n+1}", since every save of a job template is a new version (ADR-065).
 * The versions tab holds the lineage and restore. Creation goes through `JobTemplateAddDialog` (file or blank).
 *
 * The skeleton is a sequential step list only; a visual DAG (branches, syncs, compensation) is not
 * supported yet.
 */
export default function JobTemplatesView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<JobTemplate, UpsertJobTemplate>('job-templates');
  const grid = useCrudGridModels(crud);
  const packs = usePacks();
  const { selected, selectedId, toggle, select } = useMasterDetailSelection(crud.items);
  const [addOpen, setAddOpen] = useState(false);

  const packNameById = useMemo(
    () => new Map(packs.map((p) => [p.id, p.name])),
    [packs],
  );

  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);
  // The dialog is only for delete confirmation; editing happens in the card.
  const noopReset = useCallback(() => undefined, []);
  const edit = useCrudEditDialog<JobTemplate, UpsertJobTemplate>(crud, noopReset);

  // The versions tab, the referencing solutions table and the save bar note read the same lists.
  const versions = useVersionList<JobTemplateVersion>('job-templates', selectedId);
  const references = useReferenceList<JobTemplateReference>('job-templates', selectedId);
  const versionRows = useMemo(
    () => (versions.items ? sortNewestFirst(versions.items).map(toVersionRow) : null),
    [versions.items],
  );
  // Read with the versions, so that a version's payload type is judged gone by a list no older.
  const payloads = usePayloads(versions.items);
  const payloadName = (id: string) => {
    const found = payloads.find((p) => p.id === id);
    return found ? systemName(t, found.name, found.is_system) : '…';
  };
  /** A version whose payload type was deleted is refused, so its restore says so beforehand. */
  const restoreBlocked = (row: VersionRow) => {
    const said = versions.items?.find((v) => v.version === row.version)?.payload_id;
    // An empty list is one not read: the generic types are always there.
    return said && payloads.length > 0 && !payloads.some((p) => p.id === said)
      ? t('jobTemplates.versions.payloadGone')
      : null;
  };
  const [tabFor, setTabFor] = useState<{ id: string; tab: string } | null>(null);
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const tab = selected && tabFor?.id === selected.id ? tabFor.tab : 'compose';
  const editing = !!selected && editingFor === selected.id;

  // Inline card editing: the draft is local state (outside react-hook-form; arrays and reordering are simpler that way), and "Save" sends the PUT.
  const [draft, setDraft] = useState<TemplateDraft | null>(null);
  // Skeleton errors show only after a save attempt, so a just-added empty step is not red.
  const [saveTried, setSaveTried] = useState(false);
  const [saving, setSaving] = useState(false);
  const dirty = !!selected && draft?.id === selected.id && draft.version === selected.version;
  const current: TemplateDraft | null = selected ? (dirty && draft ? draft : draftOf(selected)) : null;
  const patchDraft = (patch: Partial<TemplateDraft>) => {
    if (!selected) return;
    setDraft({ ...(dirty && draft ? draft : draftOf(selected)), ...patch });
  };
  const stepsValid = current ? isSkeletonValid(current.steps) : true;
  // Every save is a new version, so the pin note reads "n pins -> v{n+1}" or "saving creates v{n+1}".
  const pinNote = selected
    ? (pinNoteFor(references.items ?? [], selected.version) ?? { count: 0, next: selected.version + 1 })
    : undefined;

  const startEdit = () => {
    if (!selected || !canWrite) return;
    setTabFor({ id: selected.id, tab: 'compose' });
    setEditingFor(selected.id);
    setSaveTried(false);
  };
  const cancelEdit = () => {
    setDraft(null);
    setEditingFor(null);
    setSaveTried(false);
  };
  const saveInline = async () => {
    if (!selected || !dirty || !draft || !draft.name.trim()) return;
    setSaveTried(true);
    if (!isSkeletonValid(draft.steps)) return;
    setSaving(true);
    try {
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDraft(null);
        crud.refresh();
        return;
      }
      await crud.update(
        selected.id,
        {
          name: draft.name.trim(),
          description: draft.description.trim() || null,
          mission_skeleton: serializeSkeleton(draft.steps),
          organization_id: draft.organization_id || null,
          payload_id: draft.payload_id || null,
        },
        etag,
      );
      setDraft(null);
      setEditingFor(null);
      versions.refresh();
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDraft(null);
        crud.refresh();
      }
      // Other failures get their toast from `useCrudResource`; the draft is kept.
    } finally {
      setSaving(false);
    }
  };
  /** Restore: the old skeleton becomes a new version (always v{n+1} for job templates). */
  const restoreVersion = async (row: VersionRow) => {
    if (!selected) return;
    try {
      const head = await apiClient.post<JobTemplate>(`/job-templates/${selected.id}/versions/${row.version}/restore`, {});
      dispatch(notificationEnqueued(tc('versions.restored', { from: row.version, to: head.version }), 'success'));
      setDraft(null);
      crud.refresh();
      versions.refresh();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      throw error;
    }
  };

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // Left 452 px: name (with description), step count, version. The creation date lives in the detail properties.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('jobTemplates.columns.name'),
        flex: 1,
        minWidth: 170,
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0 }}>
            <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600, lineHeight: 1.3 }}>
              {String(params.row.name)}
            </Typography>
            {/* The sub-line is excluded from the cell's accessible name. */}
            <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'probe.textFaint' }}>
              {typeof params.row.description === 'string' && params.row.description
                ? params.row.description
                : '—'}
            </Typography>
          </Stack>
        ),
      },
      // Steps and version live in the detail; the list gives the name its width, as work instructions do.
      {
        field: 'updated_at',
        headerName: t('jobTemplates.columns.updatedAt'),
        width: 120,
        valueFormatter: (value: string) => formatDate(value),
      },
    ],
    [t],
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('jobTemplates.detail.placeholderTitle'),
        }}
        list={
          <CrudTable
            title={t('jobTemplates.title')}
            titleAdornment={<PageGuide page="jobTemplates" />}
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
                <SearchField placeholder={t('jobTemplates.filterPlaceholder')} onChange={onNameFilterChange} />
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canWrite ? () => setAddOpen(true) : undefined}
            // Editing happens in the card (header "Edit"); list rows only offer delete.
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            // The server rejects deleting a referenced template with 409; the action is shown disabled up front and the tooltip says why.
            deleteBlockedReason={(row) => (row.referenced_by_count > 0 ? t('jobTemplates.detail.referencedHint') : null)}
          />
        }
        detail={
          selected && current ? (
            <MasterDetailShell
              title={selected.name}
              headerEditor={
                editing ? (
                  <Stack spacing={1}>
                    <TextField
                      fullWidth
                      required
                      label={t('jobTemplates.form.name')}
                      value={current.name}
                      error={!current.name.trim()}
                      onChange={(e) => patchDraft({ name: e.target.value })}
                    />
                    <TextField
                      fullWidth
                      label={t('jobTemplates.form.description')}
                      value={current.description}
                      onChange={(e) => patchDraft({ description: e.target.value })}
                    />
                  </Stack>
                ) : undefined
              }
              // The version only: how many solutions use it is the references tab's count.
              titleAdornment={<Chip variant="outlined" label={`v${selected.version}`} />}
              subtitle={selected.description ?? undefined}
              editing={editing}
              tabs={{
                value: tab,
                onChange: (key) => setTabFor({ id: selected.id, tab: key }),
                items: [
                  { key: 'compose', label: tc('detail.compose') },
                  { key: 'versions', label: tc('versions.tab') },
                  // References are the third tab.
                  { key: 'references', label: t('references.tab'), count: references.items?.length },
                ],
              }}
              onEdit={canWrite ? startEdit : undefined}
              footer={
                editing ? (
                  <EditToggleBar
                    pinNote={pinNote}
                    head={selected.version}
                    onCancel={cancelEdit}
                    onSave={() => void saveInline()}
                    saving={saving}
                    saveDisabled={!dirty || !current.name.trim()}
                  />
                ) : undefined
              }
              attributes={
                tab !== 'compose'
                  ? undefined
                  : [
                      {
                        label: t('organizations.field.label'),
                        value: orgLabel(selected.organization_id),
                        editor: editing ? (
                          <OrganizationSelect
                            organizations={orgs.organizations}
                            value={current.organization_id}
                            onChange={(value) => patchDraft({ organization_id: value ?? '' })}
                          />
                        ) : undefined,
                      },
                      {
                        label: t('jobTemplates.form.payload'),
                        hint: t('jobTemplates.form.payloadHint'),
                        value: selected.payload_id ? payloadName(selected.payload_id) : t('jobTemplates.form.payloadNone'),
                        editor: editing ? (
                          <PickField
                            value={current.payload_id}
                            onChange={(id) => patchDraft({ payload_id: id })}
                            options={payloads.map((p) => ({ id: p.id, label: systemName(t, p.name, p.is_system) }))}
                            name={t('jobTemplates.form.payload')}
                            label={t('jobTemplates.form.payload')}
                            noneLabel={t('jobTemplates.form.payloadNone')}
                            unlistedLabel={payloadName}
                            dataAttr="data-template-payload"
                          />
                        ) : undefined,
                      },
                      { label: t('jobTemplates.columns.version'), value: `v${selected.version}` },
                      { label: t('jobTemplates.columns.createdAt'), value: formatDate(selected.created_at) },
                      { label: t('jobTemplates.detail.updatedAt'), value: formatDate(selected.updated_at) },
                    ]
              }
              actions={
                !editing && tab === 'compose' ? (
                  <Stack direction="row" spacing={0.5}>
                    {/* Export writes the shape the add dialog imports, the payload type by its stored name, so a file round-trips. */}
                    <Button
                      variant="outlined"
                      color="inherit"
                      data-testid="job-template-export"
                      onClick={() =>
                        downloadJson(`${fileNameSafe(selected.name)}-v${selected.version}.json`, {
                          name: selected.name,
                          description: selected.description ?? null,
                          // Its id where the list is not read, which this server still finds it by.
                          payload: payloads.find((p) => p.id === selected.payload_id)?.name ?? selected.payload_id ?? null,
                          mission_skeleton: selected.mission_skeleton,
                        })
                      }
                    >
                      {t('jobTemplates.detail.export')}
                    </Button>
                  </Stack>
                ) : null
              }
            >
              {tab === 'versions' ? (
                <VersionTab
                  rows={versionRows}
                  error={versions.error}
                  label={t('jobTemplates.versions.title')}
                  canRestore={canWrite && !editing}
                  restoreOutcome={{ bump: true, next: selected.version + 1 }}
                  onRestore={restoreVersion}
                  restoreBlocked={restoreBlocked}
                />
              ) : tab === 'references' ? (
                <Box data-testid="job-template-references">
                    <ReferenceTable
                      rows={
                        references.items
                          ? references.items.map((ref) => ({
                              solutionId: ref.solution_id,
                              solutionName: ref.solution_name,
                              lifecycle: ref.lifecycle,
                              version: ref.version ?? null,
                            }))
                          : null
                      }
                      error={references.error}
                      latest={selected.version}
                    />
                </Box>
              ) : (
                <Stack spacing={2}>
                  {editing ? (
                    <Box>
                      <MissionSkeletonEditor
                        steps={current.steps}
                        onChange={(next) => patchDraft({ steps: next })}
                        packs={packs}
                        showErrors={saveTried}
                      />
                      {saveTried && !stepsValid && (
                        <Alert severity="error" sx={{ mt: 1 }}>
                          {t('jobTemplates.steps.invalid')}
                        </Alert>
                      )}
                    </Box>
                  ) : (
                    <Box>
                      {/* The step count is the badge next to the title. */}
                      <Stack direction="row" spacing={1} sx={{ alignItems: 'center', mb: 1.25 }}>
                        <Typography variant="subtitle2">{t('jobTemplates.steps.title')}</Typography>
                        <CountChip count={current.steps.length} />
                      </Stack>
                      <MissionSkeletonChain key={selected.id} steps={current.steps} packNameById={packNameById} />
                    </Box>
                  )}
                  {selected.placeholders && selected.placeholders.length > 0 && (
                    // Placeholders the server derives from step targets, filled in by the order. Every chip is of kind
                    // node, because step node targets are the only source (ADR-060).
                    <Box>
                      <Typography variant="subtitle2" sx={{ mb: 0.75 }}>
                        {t('jobTemplates.detail.slots')}
                      </Typography>
                      <Stack direction="row" sx={{ flexWrap: 'wrap', gap: 0.75 }}>
                        {selected.placeholders.map((name) => (
                          <Chip
                            key={name}
                            data-template-slot={name}
                            label={
                              <>
                                {name}
                                <Box component="span" sx={{ ml: 0.5, opacity: 0.65 }}>
                                  · {t('jobTemplates.detail.slotKindNode')}
                                </Box>
                              </>
                            }
                          />
                        ))}
                      </Stack>
                    </Box>
                  )}
                </Stack>
              )}
            </MasterDetailShell>
          ) : null
        }
      />

      {addOpen && (
        <JobTemplateAddDialog
          open
          onClose={() => setAddOpen(false)}
          payloads={payloads}
          onCreated={(created) => {
            setAddOpen(false);
            // Sort newest first so the new template lands on the first page, then select it.
            crud.setSort('updated_at:desc');
            select(created.id);
          }}
        />
      )}
      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
