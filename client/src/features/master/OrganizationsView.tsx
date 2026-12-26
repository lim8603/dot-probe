import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Chip,
  MenuItem,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { alpha } from '@mui/material/styles';
import { ChevronRight, ErrorOutline } from '../../components/icons';
import type { GridColDef } from '@mui/x-data-grid';
import { useNavigate } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import { booleanStateChip } from '../../components/chips';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { ApiError, type components } from '../../api/types';
import type { EveryField } from '../../api/everyField';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import EditToggleBar from '../../components/master/EditToggleBar';
import { formatDate } from '../../lib/dateFormat';
import OrganizationDeleteBlockedDialog from './OrganizationDeleteBlockedDialog';
import {
  ORGANIZATION_ENTITIES,
  ORGANIZATION_ENTITY_ROUTE,
  fetchOrganizationReferences,
  useOrganizationReferences,
  type OrganizationReferences,
} from './useOrganizationReferences';
import { SearchField } from '../../components/master/FilterField';
import HintLabel from '../../components/master/HintLabel';

type Organization = components['schemas']['Organization'];
type UpsertOrganization = components['schemas']['UpsertOrganization'];

interface OrgFormValues {
  name: string;
  code: string;
  location: string;
  description: string;
  state: string;
}

/** State wording maps only the contract's two values; an unknown value never invents a key. */
function stateKey(state: string): 'Active' | 'Inactive' {
  return state === 'Inactive' ? 'Inactive' : 'Active';
}

const EMPTY_FORM: OrgFormValues = {
  name: '',
  code: '',
  location: '',
  description: '',
  state: 'Active',
};

/**
 * Organization master data view: master list plus detail.
 *
 * An organization is a purpose-neutral grouping and identification label, not an isolation,
 * permission or billing boundary. Other entities reference it for filtering convenience only;
 * access control is entirely up to user roles.
 *
 * The detail body shows reference statistics where other views show instances: organizations have
 * no instance tier, and "what carries this label" is the one substantive question to ask of one.
 */
export default function OrganizationsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const navigate = useNavigate();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Organization, UpsertOrganization>('organizations');
  const grid = useCrudGridModels(crud);
  const { selected: listSelected, selectedId, toggle, select } = useMasterDetailSelection(crud.items);
  // A freshly added organization opens its card even when it is outside the current filter or page.
  // Once it shows up in the list, the list row (newer) wins.
  const [created, setCreated] = useState<Organization | null>(null);
  const selected = listSelected ?? (created && selectedId === created.id ? created : null);

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('organizations.validation.required')),
        code: z.string(),
        location: z.string(),
        description: z.string(),
        state: z.string(),
      }),
    [t],
  );

  const form = useForm<OrgFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const resetForm = useCallback(
    (data: Organization | null) => {
      form.reset({
        name: data?.name ?? '',
        code: data?.code ?? '',
        location: data?.location ?? '',
        description: data?.description ?? '',
        state: data?.state ?? 'Active',
      });
    },
    [form],
  );
  // The dialog handles only create and delete confirmation; editing happens in the card.
  const edit = useCrudEditDialog<Organization, UpsertOrganization>(crud, resetForm);

  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selected && editingFor === selected.id;
  const startEdit = () => {
    if (!selected || !canWrite) return;
    resetForm(selected);
    setEditingFor(selected.id);
  };
  const cancelEdit = () => setEditingFor(null);
  const openCreate = () => {
    setEditingFor(null);
    edit.openCreate();
  };

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const references = useOrganizationReferences(selected?.id);

  // A blocked delete is decided before the attempt, not reported after it. The server also rejects
  // it with 409, but what references the organization is known beforehand, so the reason and the
  // alternative replace the confirmation dialog.
  const [blocked, setBlocked] = useState<{
    row: Organization;
    references: OrganizationReferences | null;
  } | null>(null);
  const [deactivating, setDeactivating] = useState(false);

  const onDeleteRequested = useCallback(
    async (id: string) => {
      const row = crud.items.find((o) => o.id === id);
      if (!row) return;
      try {
        const refs = await fetchOrganizationReferences(id);
        if (refs.total > 0) {
          setBlocked({ row, references: refs });
          return;
        }
      } catch {
        // When references cannot be counted, do not invent a verdict: fall back to the normal confirmation,
        // and the server's 409 blocks it if references do exist.
      }
      await edit.openDelete(id);
    },
    [crud.items, edit],
  );

  const onDeactivate = useCallback(async () => {
    if (!blocked) return;
    setDeactivating(true);
    try {
      // Write from the value just read, not the list row: the list may be stale, and optimistic locking
      // needs that read's ETag.
      const { data, etag } = await crud.getForEdit(blocked.row.id);
      await crud.update(
        blocked.row.id,
        {
          name: data.name,
          code: data.code,
          location: data.location,
          description: data.description,
          state: 'Inactive',
        },
        etag,
      );
      setBlocked(null);
    } finally {
      setDeactivating(false);
    }
  }, [blocked, crud]);

  // Left 452 px: name, code, state. Location, description and dates live in the detail.
  //
  // There is no per-row dataset count column: it would need one aggregate per referencing entity
  // for every row, turning one page into dozens of queries. The detail's statistics count it for
  // one organization only (ADR-030).
  const columns: GridColDef[] = useMemo(
    () => [
      // Name, code, state and the row actions must fit in 452 px; the first two columns are narrowed so
      // the actions are not pushed out of the panel.
      { field: 'name', headerName: t('organizations.columns.name'), flex: 1, minWidth: 150 },
      {
        field: 'code',
        headerName: t('organizations.columns.code'),
        width: 100,
        renderCell: (params) =>
          params.value ? (
            <Typography variant="body2">
              {String(params.value)}
            </Typography>
          ) : (
            <Typography variant="caption" color="probe.textFaint">
              —
            </Typography>
          ),
      },
      {
        field: 'state',
        headerName: t('organizations.columns.state'),
        width: 76,
        sortable: true,
        renderCell: (params) => (
          <Chip
            label={t(`organizations.states.${stateKey(String(params.value))}`)}
            {...booleanStateChip(params.value === 'Active')}
          />
        ),
      },
    ],
    [t],
  );

  const bodyOf = (values: OrgFormValues): EveryField<UpsertOrganization> => ({
    name: values.name,
    code: values.code.trim() || null,
    location: values.location.trim() || null,
    description: values.description.trim() || null,
    state: values.state,
  });
  // Add asks for a code as well as a name, so a new organization is told apart from its first day;
  // the card keeps an older organization without one editable. The added organization is selected.
  const onSubmit = form.handleSubmit(async (values) => {
    if (!values.code.trim()) {
      form.setError('code', { message: t('organizations.validation.required') });
      return;
    }
    try {
      const row = await crud.create(bodyOf(values));
      edit.closeDialog();
      setCreated(row);
      select(row.id);
    } catch {
      // `useCrudResource` shows the failure; the dialog stays open.
    }
  });
  const saveInline = form.handleSubmit(async (values) => {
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
      await crud.update(selected.id, bodyOf(values), etag);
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

  /** Input for a grid cell while editing; the cell carries the label (the shell hides the input's label). */
  const textEditor = (name: 'code' | 'location' | 'description', label: string) => (
    <Controller
      name={name}
      control={form.control}
      render={({ field }) => <TextField {...field} fullWidth label={label} />}
    />
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('organizations.detail.placeholderTitle'),
        }}
        list={
          <CrudTable
            title={t('organizations.title')}
            titleAdornment={<PageGuide page="organizations" />}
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
              <SearchField placeholder={t('organizations.filterPlaceholder')} onChange={onNameFilterChange} />
            }
            onAdd={canWrite ? openCreate : undefined}
            onDelete={canWrite ? (id) => void onDeleteRequested(String(id)) : undefined}
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.name}
              titleAdornment={
                !editing ? (
                  <Chip
                    label={t(`organizations.states.${stateKey(selected.state)}`)}
                    color={selected.state === 'Active' ? 'success' : 'default'}
                    variant={selected.state === 'Active' ? 'filled' : 'outlined'}
                  />
                ) : undefined
              }
              notice={
                // Inactive: the current reason it cannot be assigned to new data.
                selected.state === 'Inactive' && !editing ? (
                  <Stack
                    direction="row"
                    spacing={1}
                    data-testid="organization-inactive-notice"
                    sx={{
                      alignItems: 'flex-start',
                      px: 2.5,
                      py: 1.25,
                      bgcolor: (theme) => alpha(theme.palette.warning.main, 0.12),
                      borderBottom: 1,
                      borderColor: (theme) => alpha(theme.palette.warning.main, 0.35),
                      color: 'probe.warningText',
                    }}
                  >
                    <ErrorOutline sx={{ fontSize: 16, mt: 0.25, flex: 'none' }} />
                    <Typography variant="body2">{t('organizations.inactiveNotice')}</Typography>
                  </Stack>
                ) : undefined
              }
              headerEditor={
                editing ? (
                  <Controller
                    name="name"
                    control={form.control}
                    render={({ field, fieldState }) => (
                      <TextField
                        {...field}
                        fullWidth
                        label={t('organizations.form.name')}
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
              onEdit={canWrite ? startEdit : undefined}
              attributes={[
                {
                  label: t('organizations.columns.code'),
                  value: selected.code,
                  editor: editing ? textEditor('code', t('organizations.form.code')) : undefined,
                },
                {
                  label: t('organizations.columns.location'),
                  value: selected.location,
                  editor: editing ? textEditor('location', t('organizations.form.location')) : undefined,
                },
                // State is a field only while editing (read mode shows the chip by the title); this is where an inactive organization is revived.
                editing
                  ? {
                      label: t('organizations.form.state'),
                      value: '',
                      editor: (
                        <Controller
                          name="state"
                          control={form.control}
                          render={({ field }) => (
                            <TextField {...field} select fullWidth label={t('organizations.form.state')}>
                              <MenuItem value="Active">{t('organizations.states.Active')}</MenuItem>
                              <MenuItem value="Inactive">{t('organizations.states.Inactive')}</MenuItem>
                            </TextField>
                          )}
                        />
                      ),
                    }
                  : {
                      label: t('organizations.columns.createdAt'),
                      value: formatDate(selected.created_at),
                    },
                // The description is a single line, the grid's fourth cell rather than a body section.
                {
                  label: t('organizations.form.description'),
                  value: selected.description,
                  editor: editing ? textEditor('description', t('organizations.form.description')) : undefined,
                },
              ]}
            >

              {/*
               * Without an instance tier, "what carries this label" takes the detail body's place. Zero is shown
               * as is: hiding it would make "none yet" and "could not count" look the same.
               */}
              <Stack spacing={1}>
                <Stack direction="row" justifyContent="space-between" alignItems="baseline">
                  <Typography variant="subtitle2">
                    {t('organizations.detail.dataTitle')}
                  </Typography>
                </Stack>
                {references.error ? (
                  <Alert severity="error" variant="outlined">
                    {t('organizations.detail.dataError', { detail: references.error })}
                  </Alert>
                ) : (
                  <Box
                    sx={{
                      display: 'grid',
                      gridTemplateColumns: 'repeat(auto-fit, minmax(150px, 1fr))',
                      gap: 1.5,
                    }}
                  >
                    {ORGANIZATION_ENTITIES.map((entity) => (
                      <Paper
                        key={entity}
                        variant="outlined"
                        component="button"
                        type="button"
                        // Selected by entity key, not text: labels change with the language and overlap with the side nav.
                        data-org-stat={entity}
                        onClick={() =>
                          navigate(
                            `${ORGANIZATION_ENTITY_ROUTE[entity]}?organization=${selected.id}`,
                          )
                        }
                        sx={{
                          p: 1.5,
                          textAlign: 'left',
                          cursor: 'pointer',
                          font: 'inherit',
                          color: 'inherit',
                          bgcolor: 'probe.bgSubtle',
                          '&:hover': { borderColor: 'primary.main' },
                        }}
                      >
                        <Typography variant="h5" color="primary" fontWeight={700}>
                          {references.loading ? '—' : (references.counts.get(entity) ?? 0)}
                        </Typography>
                        <Stack direction="row" justifyContent="space-between" alignItems="center">
                          <Typography variant="caption" color="text.secondary">
                            {t(`organizations.entities.${entity}`)}
                          </Typography>
                          <ChevronRight fontSize="small" sx={{ color: 'probe.textFaint' }} />
                        </Stack>
                      </Paper>
                    ))}
                  </Box>
                )}
              </Stack>
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('organizations.form.createTitle')}
        editTitle={t('organizations.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('organizations.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        <Controller
          name="code"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={<HintLabel label={t('organizations.form.code')} hint={t('organizations.form.codeHelper')} />}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
            />
          )}
        />
        <Controller
          name="location"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              label={<HintLabel label={t('organizations.form.location')} hint={t('organizations.form.locationHelper')} />}
            />
          )}
        />
        <Controller
          name="description"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              label={t('organizations.form.description')}
            />
          )}
        />
        {/* A new organization starts active; its state is changed on the card. */}
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />

      <OrganizationDeleteBlockedDialog
        organization={blocked?.row ?? null}
        references={blocked?.references ?? null}
        onClose={() => setBlocked(null)}
        onDeactivate={canWrite ? () => void onDeactivate() : undefined}
        deactivating={deactivating}
      />
    </Box>
  );
}
