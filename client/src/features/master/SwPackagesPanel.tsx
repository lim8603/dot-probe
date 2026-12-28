import { useEffect, useMemo, useState } from 'react';
import {
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogContentText,
  DialogTitle,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { Dns, LocalOffer } from '../../components/icons';
import { SwDrillCard } from './swParts';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import EditToggleBar from '../../components/master/EditToggleBar';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';
import { apiClient } from '../../api/client';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { fetchAllPages } from '../../api/pages';
import type { EveryField } from '../../api/everyField';
import SwAutostartSection from './SwAutostartSection';
import {
  changedFields,
  draftOf,
  draftValid,
  draftValues,
  keptInstalls,
  type AutostartDraft,
  type AutostartValues,
  useAutostartFormat,
} from './swAutostart';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';
import { SW_TARGET_DEVICE_TYPES, parseOsList, type SwTargetDeviceType } from './swPackageMeta';
import type { SwPanelProps } from './softwareScope';
import { FilterSelect, SearchField } from '../../components/master/FilterField';
import { fs } from '../../theme/tokens';
import { formatDate } from '../../lib/dateFormat';

type SwPackage = components['schemas']['SwPackage'];
type UpsertSwPackage = components['schemas']['UpsertSwPackage'];
type SwInstance = components['schemas']['SwInstance'];

/** Hosts named in the save confirmation before the rest are counted, so the dialog never scrolls. */
const KEPT_SHOWN = 5;

/** Form state; registration and editing share the same shape. */
interface PackageDraft {
  name: string;
  target_device_type: SwTargetDeviceType;
  manufacturer_id: string | null;
  description: string;
}

const EMPTY_DRAFT: PackageDraft = {
  name: '',
  target_device_type: 'server',
  manufacturer_id: null,
  description: '',
};

/**
 * Packages tab: the model layer (see ADR-046). "+ Add" creates a name, not a file or a
 * version.
 *
 * # Editing opens only two fields
 *
 * Name and category are the package's identity and cannot change here. Renaming would diverge
 * from the releases whose manifests carry that name (it must match in all three places), and the
 * category is a property that does not change across versions, which is why it lives on this
 * layer. Editing opens manufacturer and description.
 */
export default function SwPackagesPanel({ scope, onDrill }: SwPanelProps) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  // Registering a package is Developer only; Administrator cannot (see ADR-046).
  const canRegister = usePermission('solution:package:register');
  // The start options take what installing does (server `require_sw_install`), a rung below registering.
  const canSetAutostart = usePermission('solution:sw:install');
  const crud = useCrudResource<SwPackage, UpsertSwPackage>('sw-packages');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  // For the manufacturer picker; list and detail already get the name from the view's `manufacturer_name`.
  const { organizations } = useOrganizations();

  const [draft, setDraft] = useState<PackageDraft | null>(null);
  /**
   * Package being edited; `null` means a new registration (dialog). Editing happens inside the
   * card with the same draft, where the grid's manufacturer and description cells become inputs.
   */
  const [editingId, setEditingId] = useState<string | null>(null);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState<SwPackage | null>(null);
  const [removing, setRemoving] = useState(false);
  const [autostartEdit, setAutostartEdit] = useState<AutostartDraft | null>(null);
  const [confirmAutostart, setConfirmAutostart] = useState(false);
  const [autostartTick, setAutostartTick] = useState(0);
  /** Every package's start options, for the start-order line; the list holds one page only. */
  const [allPackages, setAllPackages] = useState<SwPackage[]>([]);
  /** The selected package's installs: the hosts a save reaches and the fields they keep. */
  const [installs, setInstalls] = useState<{ id: string; rows: SwInstance[] } | null>(null);
  const formatAutostart = useAutostartFormat();
  const dispatch = useAppDispatch();

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // When another tab drilled into a package, select that row; a scope with no selection would
  // leave the detail empty and make the user click again.
  const { packageId } = scope;
  useEffect(() => {
    if (packageId && selectedId !== packageId) {
      const row = crud.items.find((p) => p.id === packageId);
      if (row) toggle(row.id);
    }
    // Only when the scope changes; never undo a selection the user made by hand.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [packageId, crud.items]);

  useEffect(() => {
    let cancelled = false;
    void fetchAllPages<SwPackage>('/sw-packages', { sort: 'name:asc' })
      .then((rows) => {
        if (!cancelled) setAllPackages(rows);
      })
      .catch(() => {
        if (!cancelled) setAllPackages([]);
      });
    return () => {
      cancelled = true;
    };
  }, [autostartTick]);

  const selectedPackageId = selected?.id ?? null;
  useEffect(() => {
    if (!selectedPackageId) return undefined;
    let cancelled = false;
    void fetchAllPages<SwInstance>('/sw-instances', { filters: { package_id: selectedPackageId } })
      .then((rows) => {
        if (!cancelled) setInstalls({ id: selectedPackageId, rows });
      })
      .catch(() => {
        if (!cancelled) setInstalls(null);
      });
    return () => {
      cancelled = true;
    };
  }, [selectedPackageId, autostartTick]);

  const installRows = installs && installs.id === selectedPackageId ? installs.rows : null;
  // The agent's own package: every install of it is an agent row, which no agent starts, so its
  // start options would reach nothing.
  const isAgentPackage = !!installRows?.some((row) => !!row.agent_id);
  const autostartOpen = !!selected && !!installRows && !isAgentPackage;
  const autostartHosts = installRows?.filter((row) => !!row.autostart) ?? [];
  const autostartNext: AutostartValues | null =
    selected && autostartEdit ? draftValues(autostartEdit, selected.autostart) : null;
  const autostartChanges = selected && autostartNext ? changedFields(selected.autostart, autostartNext) : [];
  const kept = keptInstalls(autostartHosts, autostartChanges);

  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('software.packages.columns.name'),
        flex: 1,
        minWidth: 120,
        renderCell: (params) => (
          <Typography noWrap sx={{ fontSize: fs.bodyStrong, fontWeight: 600 }}>
            {String(params.value)}
          </Typography>
        ),
      },
      // No category column: the detail grid shows it and the filter combo narrows by it.
      {
        field: 'release_count',
        headerName: t('software.packages.columns.releases'),
        width: 72,
        align: 'right',
        headerAlign: 'right',
        sortable: false,
      },
      {
        field: 'latest_version',
        headerName: t('software.packages.columns.latest'),
        width: 88,
        sortable: false,
        renderCell: (params) =>
          params.value ? (
            <Typography sx={{ fontSize: fs.body }}>{String(params.value)}</Typography>
          ) : (
            // Package with no release yet: a single `—` rather than a negative sentence.
            <Typography sx={{ fontSize: fs.body, color: 'probe.textFaint' }}>—</Typography>
          ),
      },
      {
        field: 'instance_count',
        headerName: t('software.packages.columns.instances'),
        width: 72,
        align: 'right',
        headerAlign: 'right',
        sortable: false,
      },
    ],
    [t],
  );

  const inlineEditing =
    !!selected && editingId === selected.id && (draft !== null || autostartEdit !== null);
  function closeDraft() {
    setDraft(null);
    setAutostartEdit(null);
    setEditingId(null);
  }
  /**
   * Saves the registration dialog or the card. On the card the identity fields and the start
   * options go to their own endpoints; the start options are sent to the hosts at once.
   */
  function submit() {
    setSaving(true);
    async function save() {
      if (draft) {
        const body: EveryField<UpsertSwPackage> = {
          name: draft.name.trim(),
          target_device_type: draft.target_device_type,
          manufacturer_id: draft.manufacturer_id,
          description: draft.description.trim() || null,
        };
        await (editingId ? crud.update(editingId, body) : crud.create(body));
      }
      if (editingId && autostartNext && autostartChanges.length > 0) {
        try {
          await apiClient.put<AutostartValues>(`/sw-packages/${editingId}/autostart`, autostartNext);
        } catch (error) {
          // This call does not go through the resource's write wrapper, so it reports its own failure.
          const detail = error instanceof Error ? error.message : String(error);
          dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
          throw error;
        }
        crud.refresh();
        setAutostartTick((n) => n + 1);
      }
    }
    save()
      .then(closeDraft)
      .catch(() => {
        /* The failure toast is already shown; the input is kept. */
      })
      .finally(() => {
        setSaving(false);
        setConfirmAutostart(false);
      });
  }

  return (
    <>
      <MasterDetailLayout
        placeholder={{
          title: t('software.packages.placeholderTitle'),
        }}
        list={
          <CrudTable
            title={t('software.packages.title')}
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
                <SearchField placeholder={t('software.packages.filterPlaceholder')} onChange={onNameFilterChange} />
                <FilterSelect
                  label={t('software.packages.columns.target')}
                  value={crud.query.filters.target_device_type ?? ''}
                  onChange={(value) => patchFilter('target_device_type', value)}
                >
                  <MenuItem value="">{t('swPackages.filter.allTargets')}</MenuItem>
                  {SW_TARGET_DEVICE_TYPES.map((target) => (
                    <MenuItem key={target} value={target}>
                      {t(`swPackages.targets.${target}`)}
                    </MenuItem>
                  ))}
                </FilterSelect>
              </>
            }
            onAdd={
              canRegister
                ? () => {
                    setEditingId(null);
                    setDraft(EMPTY_DRAFT);
                  }
                : undefined
            }
            onDelete={
              canRegister
                ? (id) => setDeleting(crud.items.find((p) => p.id === id) ?? null)
                : undefined
            }
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.name}
              editing={inlineEditing}
              footer={
                inlineEditing ? (
                  <EditToggleBar
                    onCancel={closeDraft}
                    // A new package value reaches every host at once, so it is confirmed first.
                    onSave={() => (autostartChanges.length > 0 ? setConfirmAutostart(true) : submit())}
                    saving={saving}
                    saveDisabled={!!autostartEdit && !draftValid(autostartEdit)}
                  />
                ) : undefined
              }
              titleAdornment={
                <Chip
                  variant="outlined"
                  label={t(`swPackages.targets.${selected.target_device_type}`, {
                    defaultValue: selected.target_device_type,
                  })}
                />
              }
              subtitle={selected.description ?? undefined}
              onEdit={
                canRegister || (canSetAutostart && autostartOpen)
                  ? () => {
                      setEditingId(selected.id);
                      if (canRegister) {
                        setDraft({
                          name: selected.name,
                          target_device_type: selected.target_device_type as SwTargetDeviceType,
                          manufacturer_id: selected.manufacturer_id ?? null,
                          description: selected.description ?? '',
                        });
                      }
                      if (canSetAutostart && autostartOpen) setAutostartEdit(draftOf(selected.autostart));
                    }
                  : undefined
              }
              attributes={[
                {
                  // Manufacturer is the supplier organization, a different axis from the organization that owns
                  // an installation; overlapping the two mixed organizations up.
                  label: t('software.packages.manufacturer'),
                  value: selected.manufacturer_name ?? null,
                  editor:
                    inlineEditing && draft ? (
                      <OrganizationSelect
                        label={t('software.packages.manufacturer')}
                        organizations={organizations}
                        value={draft.manufacturer_id}
                        onChange={(value) => setDraft({ ...draft, manufacturer_id: value })}
                      />
                    ) : undefined,
                },
                {
                  // Attribute order: manufacturer, category, supported OS, ...
                  label: t('software.packages.columns.target'),
                  value: t(`swPackages.targets.${selected.target_device_type}`, { defaultValue: selected.target_device_type }),
                },
                {
                  // Supported OS = union of the releases' artifact `os` values; read-only, not editable. `null`
                  // (shown as `—`) when there is no release.
                  label: t('software.packages.supportedOs'),
                  value:
                    parseOsList(selected.os_list)
                      .map((os) => t(`swPackages.os.${os}`, { defaultValue: os }))
                      .join(' · ') || null,
                },
                {
                  label: t('software.packages.columns.releases'),
                  value: String(selected.release_count),
                },
                {
                  label: t('software.packages.columns.latest'),
                  value: selected.latest_version ?? null,
                },
                {
                  label: t('software.packages.columns.instances'),
                  value: String(selected.instance_count),
                },
                {
                  label: t('swPackages.columns.createdAt'),
                  value: formatDate(selected.created_at),
                },
                // The description is the subtitle when reading and becomes a grid cell only while editing.
                ...(inlineEditing && draft
                  ? [
                      {
                        label: t('swPackages.detail.description'),
                        value: '',
                        editor: (
                          <TextField
                            fullWidth
                            multiline
                            minRows={2}
                            label={t('swPackages.detail.description')}
                            value={draft.description}
                            onChange={(e) => setDraft({ ...draft, description: e.target.value })}
                          />
                        ),
                      },
                    ]
                  : []),
              ]}
            >
              {autostartOpen && (
                <SwAutostartSection
                  base={selected.autostart}
                  draft={autostartEdit}
                  onDraft={setAutostartEdit}
                  chip={t('software.autostart.hosts', { count: autostartHosts.length })}
                  neighbors={{
                    scope: 'package',
                    rows: allPackages.flatMap((pkg) =>
                      pkg.id !== selected.id && pkg.autostart.enabled
                        ? [{ name: pkg.name, order: pkg.autostart.start_order }]
                        : [],
                    ),
                  }}
                />
              )}
              <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                {t('software.packages.drillTitle')}
              </Typography>
              <Stack direction="row" spacing={1.25} sx={{ flexWrap: 'wrap', gap: 1.25 }}>
                <SwDrillCard
                  icon={LocalOffer}
                  label={t('software.packages.drillReleases', { count: selected.release_count })}
                  sub={t('software.packages.drillReleasesSub')}
                  onClick={() =>
                    onDrill('releases', {
                      packageId: selected.id,
                      packageName: selected.name,
                      releaseId: undefined,
                      releaseLabel: undefined,
                    })
                  }
                />
                <SwDrillCard
                  icon={Dns}
                  label={t('software.packages.drillInstances', { count: selected.instance_count })}
                  sub={t('software.packages.drillInstancesSub')}
                  onClick={() =>
                    onDrill('instances', {
                      packageId: selected.id,
                      packageName: selected.name,
                      releaseId: undefined,
                      releaseLabel: undefined,
                    })
                  }
                />
              </Stack>
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudFormDialog
        open={draft !== null && editingId === null}
        title={t('software.packages.form.addTitle')}
        submitLabel={tc('action.add')}
        saving={saving}
        onClose={closeDraft}
        onSubmit={(e) => {
          e.preventDefault();
          submit();
        }}
      >
        {draft && (
          <Stack spacing={2}>
            <TextField
              autoFocus={!editingId}
              required
              fullWidth
              label={t('software.packages.form.name')}
              value={draft.name}
              onChange={(e) => setDraft({ ...draft, name: e.target.value })}
            />
            <TextField
              select
              required
              fullWidth
              label={t('software.packages.columns.target')}
              value={draft.target_device_type}
              onChange={(e) =>
                setDraft({ ...draft, target_device_type: e.target.value as SwTargetDeviceType })
              }
            >
              {SW_TARGET_DEVICE_TYPES.map((target) => (
                <MenuItem key={target} value={target}>
                  {t(`swPackages.targets.${target}`)}
                </MenuItem>
              ))}
            </TextField>
            <OrganizationSelect
              label={t('software.packages.manufacturer')}
              organizations={organizations}
              value={draft.manufacturer_id}
              onChange={(value) => setDraft({ ...draft, manufacturer_id: value })}
            />
            <TextField
              fullWidth
              multiline
              minRows={2}
              label={t('swPackages.detail.description')}
              value={draft.description}
              onChange={(e) => setDraft({ ...draft, description: e.target.value })}
            />
          </Stack>
        )}
      </CrudFormDialog>

      <Dialog open={confirmAutostart && !!selected} onClose={() => setConfirmAutostart(false)}>
        <DialogTitle>{t('software.autostart.confirm.title')}</DialogTitle>
        <DialogContent>
          <DialogContentText sx={{ mb: 1.5 }}>
            {t('software.autostart.confirm.lead', { name: selected?.name ?? '', count: autostartHosts.length })}
          </DialogContentText>
          <Stack spacing={0.5} sx={{ p: 1.25, border: 1, borderColor: 'divider', borderRadius: 1 }}>
            {selected &&
              autostartNext &&
              autostartChanges.map((key) => (
                <Stack key={key} direction="row" spacing={1} sx={{ fontSize: fs.body }}>
                  <Box sx={{ flex: 1, color: 'text.secondary', fontWeight: 600 }}>
                    {t(`software.autostart.field.${key}`)}
                  </Box>
                  <Box sx={{ color: 'text.secondary' }}>{formatAutostart(key, selected.autostart[key])}</Box>
                  <Box sx={{ color: 'text.secondary' }}>→</Box>
                  <Box sx={{ fontWeight: 700 }} data-testid={`autostart-change-${key}`}>
                    {formatAutostart(key, autostartNext[key])}
                  </Box>
                </Stack>
              ))}
          </Stack>
          {kept.length > 0 && (
            <Stack spacing={0.5} sx={{ mt: 1.5, p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }} data-testid="autostart-kept">
              <Typography sx={{ fontSize: fs.label, fontWeight: 600 }}>{t('software.autostart.confirm.kept')}</Typography>
              {kept.slice(0, KEPT_SHOWN).map((row) => (
                <Stack key={row.host} direction="row" spacing={1} sx={{ fontSize: fs.label, color: 'text.secondary' }}>
                  <Box sx={{ color: 'text.primary' }}>{row.host}</Box>
                  <Box>{row.fields.map((key) => t(`software.autostart.field.${key}`)).join(' · ')}</Box>
                </Stack>
              ))}
              {kept.length > KEPT_SHOWN && (
                <Typography sx={{ fontSize: fs.label, color: 'text.secondary' }}>
                  {t('software.autostart.confirm.more', { count: kept.length - KEPT_SHOWN })}
                </Typography>
              )}
            </Stack>
          )}
        </DialogContent>
        <DialogActions>
          <Button variant="outlined" color="inherit" onClick={() => setConfirmAutostart(false)} disabled={saving}>
            {tc('action.cancel')}
          </Button>
          <Button variant="contained" onClick={submit} disabled={saving} data-testid="autostart-confirm-save">
            {tc('action.save')}
          </Button>
        </DialogActions>
      </Dialog>

      <ConfirmDeleteDialog
        open={deleting !== null}
        targetName={deleting?.name ?? ''}
        onConfirm={() => {
          if (!deleting) return;
          setRemoving(true);
          crud
            .remove(deleting.id)
            .then(() => setDeleting(null))
            .catch(() => {
              /* When references remain, the server returns the reason; the dialog stays open. */
            })
            .finally(() => setRemoving(false));
        }}
        onClose={() => setDeleting(null)}
        deleting={removing}
      />
    </>
  );
}
