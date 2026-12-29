import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Box,
  Button,
  Chip,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  FormControlLabel,
  MenuItem,
  Stack,
  Switch,
  TextField,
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
import ProtocolBodyEditor from './ProtocolBodyEditor';
import VersionTab from '../../components/master/VersionTab';
import EditToggleBar from '../../components/master/EditToggleBar';
import ReferenceTable from '../../components/master/ReferenceTable';
import { pinNoteFor, sortNewestFirst, toVersionRow, type VersionRow } from '../../components/master/versionRows';
import { useVersionList } from './useVersions';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationFilter, OrganizationSelect } from './OrganizationField';
import { useOrganizationFilter } from './useOrganizationFilter';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import {
  EMPTY_PROTOCOL_BODY,
  PROTOCOL_MEDIA,
  TAKEN_OVER,
  bodyToSave,
  canWaitForPerson,
  movesPayload,
  cloneBody,
  localStageNames,
  stageLabels,
  useProtocolCatalog,
  useProtocolReferences,
  type Protocol,
  type ProtocolBody,
  type ProtocolMedium,
} from './useProtocols';
import { FilterSelect, SearchField } from '../../components/master/FilterField';
import { fs } from '../../theme/tokens';
import { systemName, systemStageName, withNameSearch } from '../../lib/systemNames';

type UpsertProtocol = components['schemas']['UpsertProtocol'];
type CloneProtocol = components['schemas']['CloneProtocol'];
type ProtocolVersion = components['schemas']['ProtocolVersion'];

interface FormValues {
  name: string;
  organization_id: string;
  medium: string;
  /** Starting template in the create dialog: a system protocol id or `custom`. */
  template_id: string;
  active_low: boolean;
}

const EMPTY_FORM: FormValues = {
  name: '',
  organization_id: '',
  medium: 'RF',
  template_id: '',
  active_low: false,
};

/** Local draft for inline card editing, bound to the head row (id and version); dropped when another row is selected or the server bumps the version. */
interface ProtocolDraft {
  id: string;
  version: number;
  name: string;
  organization_id: string;
  medium: string;
  active_low: boolean;
  body: ProtocolBody;
}

const draftOf = (p: Protocol): ProtocolDraft => ({
  id: p.id,
  version: p.version,
  name: p.name,
  organization_id: p.organization_id ?? '',
  medium: p.medium,
  active_low: p.active_low,
  body: cloneBody(p.body),
});

/**
 * Protocol master data view (see ADR-063).
 *
 * List: name (with a sub-line of standard template or owning organization, and direction), medium,
 * reference count and version; filters by name, organization and medium. Detail card: header,
 * three tabs (compose, versions, references), attribute grid and the stage sequence panels.
 * Standard templates are read-only and can only be cloned; organization protocols can be edited,
 * cloned and deleted (the server returns 409 while referenced).
 *
 * The card opens read-only. The header's edit button unlocks name, medium, contact polarity,
 * organization and the panels together; the save bar (`EditToggleBar`) at the bottom holds cancel,
 * save and the pin note: when a non-draft solution pins the head, saving creates a new version
 * (a server rule the screen only announces). The versions tab (`VersionTab`) shows the lineage
 * and restores. "+ Add" takes only the starting template, name, organization, medium and contact
 * polarity, then opens the card: the stage grid is too large for a dialog.
 */
export default function ProtocolsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Protocol, UpsertProtocol>('protocols');
  const grid = useCrudGridModels(crud);
  const { selected: listSelected, selectedId, toggle: toggleSelected } = useMasterDetailSelection(crud.items);
  // A freshly created row opens its card even when it is outside the current filter or page.
  // Once it shows up in the list, the list row (newer) wins.
  const [created, setCreated] = useState<Protocol | null>(null);
  const selected = listSelected ?? (created && selectedId === created.id ? created : null);
  const organizations = useOrganizations();
  const orgLabel = useOrganizationLabel(organizations.byId);
  const orgFilter = useOrganizationFilter(crud);
  // Starting templates are the standard templates, regardless of organization.
  const templates = useProtocolCatalog(null);
  const systemTemplates = useMemo(() => templates.protocols.filter((p) => p.is_system), [templates.protocols]);
  // The references tab, the save bar's pin note and the restore outcome all read this list.
  const references = useProtocolReferences(selectedId);
  // Versions tab: the lineage is read once per selected row and re-read after save or restore.
  const versions = useVersionList<ProtocolVersion>('protocols', selectedId);
  const versionRows = useMemo(
    () => (versions.items ? sortNewestFirst(versions.items).map(toVersionRow) : null),
    [versions.items],
  );
  // Tab and edit toggle are bound to the selected row; selecting another row returns to read mode on the compose tab.
  const [tabFor, setTabFor] = useState<{ id: string; tab: string } | null>(null);
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const tab = selected && tabFor?.id === selected.id ? tabFor.tab : 'compose';
  const editing = !!selected && editingFor === selected.id;

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('protocols.validation.required')),
        organization_id: z.string().min(1, t('protocols.validation.required')),
        medium: z.string().refine((v) => (PROTOCOL_MEDIA as readonly string[]).includes(v)),
        template_id: z.string().min(1, t('protocols.validation.required')),
        active_low: z.boolean(),
      }),
    [t],
  );
  const form = useForm<FormValues>({ resolver: zodResolver(formSchema), defaultValues: EMPTY_FORM });

  // Create dialog's body, starting template and direction; saved as is in the body.
  const [body, setBody] = useState<ProtocolBody>(EMPTY_PROTOCOL_BODY);
  const [origin, setOrigin] = useState<{ template: string; direction: string | null }>({ template: 'custom', direction: null });

  const resetForm = useCallback(
    (data: Protocol | null) => {
      form.reset({
        name: data?.name ?? '',
        organization_id: data?.organization_id ?? '',
        medium: data?.medium ?? 'RF',
        template_id: '',
        active_low: data?.active_low ?? false,
      });
      setBody(data ? cloneBody(data.body) : cloneBody(EMPTY_PROTOCOL_BODY));
      setOrigin({ template: data?.template ?? 'custom', direction: data?.direction ?? null });
    },
    [form],
  );
  // The dialog handles only create and delete confirmation; editing happens inside the card.
  const edit = useCrudEditDialog<Protocol, UpsertProtocol>(crud, resetForm);

  // Inline card editing: the draft is local and save sends a PUT.
  const [draft, setDraft] = useState<ProtocolDraft | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const canAuthor = canWrite && !!selected && !selected.is_system;
  const inlineDirty = !!selected && draft?.id === selected.id && draft.version === selected.version;
  const current: ProtocolDraft | null = selected ? (inlineDirty && draft ? draft : draftOf(selected)) : null;
  const patchDraft = (patch: Partial<ProtocolDraft>) => {
    if (!selected) return;
    setDraft({ ...(inlineDirty && draft ? draft : draftOf(selected)), ...patch });
  };
  const pinNote = selected ? pinNoteFor(references.references, selected.version) : null;

  const startEdit = () => {
    if (!selected || !canAuthor) return;
    setTabFor({ id: selected.id, tab: 'compose' });
    setEditingFor(selected.id);
  };
  const cancelEdit = () => {
    setDraft(null);
    setEditingFor(null);
  };
  const saveInline = async () => {
    if (!selected || !inlineDirty || !draft || !draft.name.trim() || !draft.organization_id) return;
    setInlineSaving(true);
    try {
      // Optimistic locking: write with the ETag only when the server row still matches what the card
      // showed. If someone else changed it meanwhile, drop the draft and reload, as on a 412.
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDraft(null);
        crud.refresh();
        return;
      }
      const row = await crud.update(
        selected.id,
        {
          name: draft.name.trim(),
          organization_id: draft.organization_id,
          medium: draft.medium,
          template: selected.template,
          direction: selected.direction ?? null,
          active_low: draft.active_low,
          body: bodyToSave(draft.medium, draft.body),
        },
        etag,
      );
      setDraft(null);
      setEditingFor(null);
      versions.refresh();
      if (created?.id === row.id) setCreated(row);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDraft(null);
        crud.refresh();
      }
      // useCrudResource shows other failure toasts; the draft is kept.
    } finally {
      setInlineSaving(false);
    }
  };
  /** Restore: the old snapshot becomes the head (in place when unpinned, v{n+1} when pinned; a server rule). */
  const restoreVersion = async (row: VersionRow) => {
    if (!selected) return;
    try {
      const head = await apiClient.post<Protocol>(`/protocols/${selected.id}/versions/${row.version}/restore`, {});
      dispatch(notificationEnqueued(tc('versions.restored', { from: row.version, to: head.version }), 'success'));
      setDraft(null);
      if (created?.id === head.id) setCreated(head);
      crud.refresh();
      versions.refresh();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      throw error;
    }
  };

  // Nothing is chosen for the user: a template and an owner start empty and Add waits for both.
  const [templateValue, organizationValue] = useWatch({ control: form.control, name: ['template_id', 'organization_id'] });
  const unchosen = [
    !templateValue ? t('protocols.form.template') : null,
    !organizationValue ? t('organizations.field.label') : null,
  ].filter((name): name is string => name !== null);
  const createBlocked = unchosen.length ? tc('crud.chooseFirst', { fields: unchosen.join(' · ') }) : undefined;

  /** Picking a starting template in the create dialog copies its body, direction, medium and polarity. */
  const pickTemplate = (templateId: string) => {
    form.setValue('template_id', templateId);
    const source = systemTemplates.find((p) => p.id === templateId);
    if (!source) {
      setBody(cloneBody(EMPTY_PROTOCOL_BODY));
      setOrigin({ template: 'custom', direction: null });
      return;
    }
    setBody(localStageNames(cloneBody(source.body), (name) => systemStageName(t, name, true)));
    setOrigin({ template: source.template, direction: source.direction ?? null });
    form.setValue('medium', source.medium);
    form.setValue('active_low', source.active_low);
  };

  const onSubmit = form.handleSubmit(async (values) => {
    const payload: UpsertProtocol = {
      name: values.name,
      organization_id: values.organization_id,
      medium: values.medium,
      template: origin.template,
      direction: origin.direction,
      active_low: values.active_low,
      body: bodyToSave(values.medium, body),
    };
    // Creating opens the detail card; the body is authored there.
    try {
      const row = await crud.create(payload);
      edit.closeDialog();
      setDraft(null);
      setCreated(row);
      if (selectedId !== row.id) toggleSelected(row.id);
    } catch {
      // useCrudResource shows the failure toast; the dialog stays open.
    }
  });

  const { patchFilter, setFilters } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => setFilters((prev) => withNameSearch(t, prev, value)));

  // Clone dialog: a standard template into an organization protocol, or a branch of any protocol.
  const [cloneOf, setCloneOf] = useState<Protocol | null>(null);
  const [cloneForm, setCloneForm] = useState<{ name: string; organization_id: string; medium: string }>({ name: '', organization_id: '', medium: 'RF' });
  const [cloning, setCloning] = useState(false);
  const openClone = (source: Protocol) => {
    setCloneOf(source);
    setCloneForm({ name: `${systemName(t, source.name, source.is_system)} (copy)`, organization_id: source.organization_id ?? '', medium: source.medium });
  };
  const submitClone = async () => {
    if (!cloneOf || !cloneForm.name.trim() || !cloneForm.organization_id) return;
    setCloning(true);
    try {
      const request: CloneProtocol = {
        name: cloneForm.name.trim(),
        organization_id: cloneForm.organization_id,
        medium: cloneForm.medium,
        // The copy is the organization's own and keeps the stage names its author read.
        ...(cloneOf.is_system ? { stage_names: stageLabels(cloneOf.body, (name) => systemStageName(t, name, true)) } : {}),
      };
      await apiClient.post<Protocol>(`/protocols/${cloneOf.id}/clone`, request);
      dispatch(notificationEnqueued(t('protocols.clone.done'), 'success'));
      setCloneOf(null);
      crud.refresh();
    } catch (error) {
      const detail = error instanceof Error ? error.message : String(error);
      dispatch(notificationEnqueued(t('protocols.clone.failed', { detail }), 'error'));
    } finally {
      setCloning(false);
    }
  };

  // i18n keys are checked statically, so server vocabulary maps to keys through a table rather than directly.
  const directionLabel = useCallback(
    (direction: string | null | undefined) => {
      if (direction === 'equipment_to_robot') return t('protocols.direction.equipment_to_robot');
      if (direction === 'robot_to_equipment') return t('protocols.direction.robot_to_equipment');
      // Bidirectional: the robot speaks first and the equipment's answer picks the branch.
      if (direction === 'both') return t('protocols.direction.both');
      // No direction: omit the piece; the attribute cell draws its own `—` placeholder.
      return null;
    },
    [t],
  );
  const templateLabel = (template: string) => {
    switch (template) {
      case 'transfer':
        return t('protocols.template.transfer');
      case 'load':
        return t('protocols.template.load');
      case 'bidirectional':
        return t('protocols.template.bidirectional');
      case 'door':
        return t('protocols.template.door');
      case 'charger':
        return t('protocols.template.charger');
      case 'custom':
        return t('protocols.template.custom');
      default:
        return template;
    }
  };

  /** A choice about safety: each one says what follows from it in the list, and the one chosen under the field. */
  const consequenceSelect = <V extends string>(
    label: string,
    chosen: V,
    choices: ReadonlyArray<{ value: V; name: string; then: string }>,
    choose: (value: V) => void,
  ) => {
    const now = choices.find((choice) => choice.value === chosen);
    return (
      <TextField
        select
        fullWidth
        label={label}
        value={chosen}
        onChange={(e) => choose(e.target.value as V)}
        helperText={now?.then}
        slotProps={{ htmlInput: { 'aria-label': label }, select: { renderValue: () => now?.name } }}
      >
        {choices.map((choice) => (
          <MenuItem key={choice.value} value={choice.value} sx={{ whiteSpace: 'normal', maxWidth: 460 }}>
            <Box>
              {choice.name}
              <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{choice.then}</Typography>
            </Box>
          </MenuItem>
        ))}
      </TextField>
    );
  };
  const takenOverEditor = (edited: ProtocolBody) =>
    consequenceSelect(
      t('protocols.takenOver.label'),
      edited.taken_over ?? 'error',
      TAKEN_OVER.map((value) => ({
        value,
        name: t(`protocols.takenOver.${value}.name`),
        then: t(`protocols.takenOver.${value}.then`),
      })),
      (taken_over) => patchDraft({ body: { ...edited, taken_over } }),
    );
  const midwayEditor = (edited: ProtocolBody) =>
    consequenceSelect(
      t('protocols.midway.label'),
      edited.finish_midway ? 'yes' : 'no',
      (['no', 'yes'] as const).map((value) => ({
        value,
        name: t(`protocols.midway.${value}.name`),
        then: t(`protocols.midway.${value}.then`),
      })),
      (value) => patchDraft({ body: { ...edited, finish_midway: value === 'yes' } }),
    );
  const followOnEditor = (edited: ProtocolBody) =>
    consequenceSelect(
      t('protocols.followOn.label'),
      edited.follow_on ? 'yes' : 'no',
      (['no', 'yes'] as const).map((value) => ({
        value,
        name: t(`protocols.followOn.${value}.name`),
        then: t(`protocols.followOn.${value}.then`),
      })),
      (value) => patchDraft({ body: { ...edited, follow_on: value === 'yes' } }),
    );

  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('protocols.columns.name'),
        flex: 1,
        minWidth: 180,
        // Name on one line, with a sub-line of standard template or owning organization plus direction.
        // Missing pieces are omitted, and the sub-line is excluded from the accessible name.
        renderCell: (params) => (
          <Stack sx={{ justifyContent: 'center', height: '100%', minWidth: 0, width: '100%' }}>
            <Box
              component="span"
              data-testid="protocol-name"
              sx={{ overflow: 'hidden', textOverflow: 'ellipsis', whiteSpace: 'nowrap', fontWeight: 600, lineHeight: 1.3 }}
            >
              {systemName(t, String(params.value), params.row.is_system)}
            </Box>
            <Typography aria-hidden noWrap sx={{ fontSize: fs.help, color: 'text.secondary' }}>
              {[
                params.row.is_system ? t('protocols.system.badge') : orgLabel(params.row.organization_id),
                directionLabel(params.row.direction),
              ]
                .filter(Boolean)
                .join(' · ')}
            </Typography>
          </Stack>
        ),
      },
      // The medium is in the filter and the detail, so the name keeps the width.
      {
        field: 'referenced_by_count',
        headerName: t('protocols.columns.references'),
        width: 70,
        align: 'right',
        headerAlign: 'right',
        // A bare number does not say what it counts, and it reads apart from the column header, so the value carries the unit.
        renderCell: (params) =>
          Number(params.value) > 0
            ? t('protocols.list.refCount', { count: Number(params.value) })
            : t('protocols.list.refNone'),
      },
      {
        field: 'version',
        headerName: t('protocols.columns.version'),
        width: 64,
        renderCell: (params) => `v${String(params.value)}`,
      },
    ],
    [t, directionLabel, orgLabel],
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('protocols.detail.placeholderTitle'),
        }}
        list={
          <CrudTable
            title={t('protocols.title')}
            titleAdornment={<PageGuide page="protocols" />}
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
                <SearchField placeholder={t('protocols.filterPlaceholder')} onChange={onNameFilterChange} />
                <OrganizationFilter organizations={organizations.organizations} value={orgFilter.value} onChange={orgFilter.onChange} />
                <FilterSelect
                  label={t('protocols.columns.medium')}
                  value={crud.query.filters.medium ?? ''}
                  onChange={(value) => patchFilter('medium', value)}
                >
                  <MenuItem value="">{t('protocols.medium.all')}</MenuItem>
                  {PROTOCOL_MEDIA.map((m) => (
                    <MenuItem key={m} value={m}>
                      {t(`protocols.medium.${m}`)}
                    </MenuItem>
                  ))}
                </FilterSelect>
              </>
            }
            onAdd={canWrite ? edit.openCreate : undefined}
            // Editing happens in the card (header edit), so list rows offer delete only. Standard templates
            // and referenced protocols get a disabled delete with the reason in a tooltip rather than an empty
            // slot.
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            deleteBlockedReason={(row) =>
              row.is_system
                ? // This screen calls system-provided rows "standard templates", as its chip does,
                  // so the hint uses the screen's vocabulary instead of the shared text.
                  t('protocols.detail.systemDeleteHint')
                : row.referenced_by_count > 0
                  ? t('protocols.detail.referencedHint', { count: row.referenced_by_count })
                  : null
            }
          />
        }
        detail={
          selected && current ? (
            <MasterDetailShell
              title={systemName(t, selected.name, selected.is_system)}
              headerEditor={
                editing ? (
                  <TextField
                    fullWidth
                    required
                    label={t('protocols.form.name')}
                    value={current.name}
                    error={!current.name.trim()}
                    onChange={(e) => patchDraft({ name: e.target.value })}
                  />
                ) : undefined
              }
              titleAdornment={
                // Medium, direction and owning organization are attribute cells; the header does not repeat them.
                <Stack direction="row" spacing={0.5}>
                  <Chip variant="outlined" label={`v${selected.version}`} />
                  {selected.is_system && (
                    <Chip variant="outlined" label={t('protocols.system.badge')} sx={{ borderStyle: 'dashed' }} />
                  )}
                </Stack>
              }
              editing={editing}
              tabs={{
                value: tab,
                onChange: (key) => setTabFor({ id: selected.id, tab: key }),
                items: [
                  { key: 'compose', label: tc('detail.compose') },
                  { key: 'versions', label: tc('versions.tab') },
                  // References are the third tab.
                  {
                    key: 'references',
                    label: t('references.tab'),
                    count: references.loading || references.error ? undefined : references.references.length,
                  },
                ],
              }}
              onEdit={canAuthor ? startEdit : undefined}
              // Standard templates lock edit and show the reason.
              editLocked={canWrite && selected.is_system ? t('protocols.detail.systemLocked') : undefined}
              footer={
                editing ? (
                  <EditToggleBar
                    pinNote={pinNote}
                    head={selected.version}
                    onCancel={cancelEdit}
                    onSave={() => void saveInline()}
                    saving={inlineSaving}
                    saveDisabled={!inlineDirty || !current.name.trim() || !current.organization_id}
                  />
                ) : undefined
              }
              attributes={
                tab !== 'compose'
                  ? undefined
                  : [
                      {
                        label: t('protocols.detail.medium'),
                        value: t(`protocols.medium.${selected.medium as ProtocolMedium}`),
                        editor: editing ? (
                          <TextField
                            select
                            fullWidth
                            label={t('protocols.detail.medium')}
                            value={current.medium}
                            onChange={(e) => patchDraft({ medium: e.target.value })}
                          >
                            {PROTOCOL_MEDIA.map((m) => (
                              <MenuItem key={m} value={m}>
                                {t(`protocols.medium.${m}`)}
                              </MenuItem>
                            ))}
                          </TextField>
                        ) : undefined,
                      },
                      {
                        label: t('protocols.detail.contact'),
                        value: t(selected.active_low ? 'protocols.contact.low' : 'protocols.contact.high'),
                        editor: editing ? (
                          <TextField
                            select
                            fullWidth
                            label={t('protocols.detail.contact')}
                            value={current.active_low ? 'low' : 'high'}
                            onChange={(e) => patchDraft({ active_low: e.target.value === 'low' })}
                          >
                            <MenuItem value="high">{t('protocols.contact.high')}</MenuItem>
                            <MenuItem value="low">{t('protocols.contact.low')}</MenuItem>
                          </TextField>
                        ) : undefined,
                      },
                      { label: t('protocols.detail.template'), value: templateLabel(selected.template) },
                      { label: t('protocols.columns.direction'), value: directionLabel(selected.direction) },
                      {
                        label: t('protocols.detail.organization'),
                        value: selected.organization_id ? orgLabel(selected.organization_id) : null,
                        editor: editing ? (
                          <OrganizationSelect
                            organizations={organizations.organizations}
                            value={current.organization_id}
                            onChange={(v) => patchDraft({ organization_id: v ?? '' })}
                            required
                            error={!current.organization_id}
                          />
                        ) : undefined,
                      },
                      {
                        label: t('protocols.detail.references'),
                        value: t('protocols.detail.referencesSplit', {
                          live: selected.referenced_by.live,
                          draft: selected.referenced_by.draft,
                        }),
                      },
                      ...(canWaitForPerson(current.medium, current.body)
                        ? [
                            {
                              label: t('protocols.takenOver.label'),
                              wide: true,
                              value: <span data-taken-over>{t(`protocols.takenOver.${selected.body.taken_over ?? 'error'}.name`)}</span>,
                              editor: editing ? takenOverEditor(current.body) : undefined,
                            },
                          ]
                        : []),
                      ...(movesPayload(current.body)
                        ? [
                            {
                              label: t('protocols.midway.label'),
                              wide: true,
                              value: <span data-finish-midway>{t(`protocols.midway.${selected.body.finish_midway ? 'yes' : 'no'}.name`)}</span>,
                              editor: editing ? midwayEditor(current.body) : undefined,
                            },
                            {
                              label: t('protocols.followOn.label'),
                              wide: true,
                              value: <span data-follow-on>{t(`protocols.followOn.${selected.body.follow_on ? 'yes' : 'no'}.name`)}</span>,
                              editor: editing ? followOnEditor(current.body) : undefined,
                            },
                          ]
                        : []),
                    ]
              }
              // Clone is shown regardless of tab, so switching tabs does not shift the header.
              actions={
                canWrite && !editing ? (
                  <Stack direction="row" spacing={1}>
                    <Button variant="outlined" color="inherit" data-protocol-action="clone" onClick={() => openClone(selected)}>
                      {t('protocols.detail.clone')}
                    </Button>
                  </Stack>
                ) : null
              }
            >
              {tab === 'versions' ? (
                <VersionTab
                  rows={versionRows}
                  error={versions.error}
                  label={t('protocols.versions.title')}
                  canRestore={canAuthor && !editing}
                  restoreOutcome={pinNote ? { bump: true, next: selected.version + 1 } : { bump: false, head: selected.version }}
                  onRestore={restoreVersion}
                />
              ) : tab === 'references' ? (
                // Referencing solutions: live ones show the pinned version, drafts show "planned" (pins the head on promotion). Placement count in the note.
                <Box data-testid="protocol-references">
                  <ReferenceTable
                    rows={
                      references.loading
                        ? null
                        : references.references.map((ref) => ({
                            solutionId: ref.solution_id,
                            solutionName: ref.solution_name,
                            lifecycle: ref.lifecycle,
                            version: ref.version ?? null,
                            note: t('protocols.detail.referencePlacements', { count: ref.placements }),
                          }))
                    }
                    error={references.error}
                    latest={selected.version}
                  />
                </Box>
              ) : (
                <Stack spacing={1.5}>
                  {/* The shared-opening title shows only when there are branches; otherwise the panel header (stage sequence) is the title. */}
                  {current.body.branches?.length ? (
                    <Typography variant="subtitle2">{t('protocols.branch.shared')}</Typography>
                  ) : null}
                  {/* Read-only outside edit mode; the edit button unlocks it and the save bar closes it. */}
                  <ProtocolBodyEditor
                    key={`${selected.id}@${selected.version}`}
                    body={current.body}
                    onChange={editing ? (next) => patchDraft({ body: next }) : undefined}
                    system={selected.is_system}
                  />
                  {/*
 * A bidirectional protocol splits into two or more branches after the shared opening (see
 * ADR-063). Each branch gets the same panels, headed by the signals that select it. Signal
 * definitions exist once per protocol, so editing them in any panel is the same edit.
 */}
                  {current.body.branches?.map((branch, index) => (
                    <Stack key={branch.key} spacing={0.5} sx={{ pt: 1 }}>
                      <Stack direction="row" alignItems="baseline" spacing={1}>
                        <Typography variant="subtitle2">
                          {t('protocols.branch.title', { name: systemStageName(t, branch.name, selected.is_system) })}
                        </Typography>
                        <Typography variant="caption" color="text.secondary">
                          {t('protocols.branch.when', { signals: branch.when.join(' · ') })}
                        </Typography>
                      </Stack>
                      <ProtocolBodyEditor
                        key={`${selected.id}@${selected.version}#${branch.key}`}
                        body={current.body}
                        branch={index}
                        system={selected.is_system}
                        onChange={editing ? (next) => patchDraft({ body: next }) : undefined}
                      />
                    </Stack>
                  ))}
                </Stack>
              )}
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('protocols.form.createTitle')}
        editTitle={t('protocols.form.createTitle')}
        onSubmit={(e) => void onSubmit(e)}
        blockedReason={createBlocked}
        narrow
      >
        <Controller
          name="template_id"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              select
              required
              label={t('protocols.form.template')}
              onChange={(e) => pickTemplate(e.target.value)}
              slotProps={CHOOSE_SELECT_SLOT_PROPS}
            >
              {chooseOption(tc('crud.choose'))}
              <MenuItem value="custom">{t('protocols.template.custom')}</MenuItem>
              {systemTemplates.map((p) => (
                <MenuItem key={p.id} value={p.id}>
                  {systemName(t, p.name, p.is_system)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField {...field} label={t('protocols.form.name')} required error={!!fieldState.error} helperText={fieldState.error?.message} autoFocus />
          )}
        />
        <Controller
          name="organization_id"
          control={form.control}
          render={({ field, fieldState }) => (
            <OrganizationSelect
              organizations={organizations.organizations}
              value={field.value}
              onChange={(v) => field.onChange(v ?? '')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
            />
          )}
        />
        <Controller
          name="medium"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} select label={t('protocols.form.medium')}>
              {PROTOCOL_MEDIA.map((m) => (
                <MenuItem key={m} value={m}>
                  {t(`protocols.medium.${m}`)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        {/* Contact polarity switch on its own row: label left, switch right. */}
        <Controller
          name="active_low"
          control={form.control}
          render={({ field }) => (
            <FormControlLabel
              control={<Switch checked={field.value} onChange={(e) => field.onChange(e.target.checked)} />}
              label={t('protocols.form.activeLow')}
            />
          )}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />

      <Dialog open={cloneOf !== null} onClose={() => (cloning ? undefined : setCloneOf(null))} fullWidth maxWidth="xs">
        <DialogTitle>{t('protocols.clone.title', { name: cloneOf ? systemName(t, cloneOf.name, cloneOf.is_system) : '' })}</DialogTitle>
        <DialogContent>
          <Stack spacing={2} sx={{ pt: 1 }}>
            <TextField
              label={t('protocols.clone.name')}
              value={cloneForm.name}
              autoFocus
              required
              onChange={(e) => setCloneForm((f) => ({ ...f, name: e.target.value }))}
            />
            <OrganizationSelect
              organizations={organizations.organizations}
              value={cloneForm.organization_id}
              onChange={(v) => setCloneForm((f) => ({ ...f, organization_id: v ?? '' }))}
              required
            />
            <TextField
              select
              label={t('protocols.form.medium')}
              value={cloneForm.medium}
              onChange={(e) => setCloneForm((f) => ({ ...f, medium: e.target.value }))}
            >
              {PROTOCOL_MEDIA.map((m) => (
                <MenuItem key={m} value={m}>
                  {t(`protocols.medium.${m}`)}
                </MenuItem>
              ))}
            </TextField>
          </Stack>
        </DialogContent>
        <DialogActions>
          <Button variant="outlined" color="inherit" onClick={() => setCloneOf(null)} disabled={cloning}>
            {t('protocols.clone.cancel')}
          </Button>
          <Button
            variant="contained"
            onClick={() => void submitClone()}
            disabled={cloning || !cloneForm.name.trim() || !cloneForm.organization_id}
          >
            {t('protocols.clone.submit')}
          </Button>
        </DialogActions>
      </Dialog>
    </Box>
  );
}
