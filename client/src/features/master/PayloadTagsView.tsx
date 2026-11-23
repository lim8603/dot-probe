import { useMemo, useState } from 'react';
import { Box, Chip, TextField } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import EditToggleBar from '../../components/master/EditToggleBar';
import PageGuide from '../../components/layout/PageGuide';
import { SearchField } from '../../components/master/FilterField';
import { unitAdornment } from '../../components/master/withUnit';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { ApiError, type components } from '../../api/types';
import { AddBandButton, AxisValuesField, BandsField, DriveSection } from './DriveLimitsParts';
import { type DeclaredDraft, type DraftErrors, EMPTY_DECLARED, declaredFromDraft, declaredOf, draftOf } from './driveLimits';

type PayloadTag = components['schemas']['PayloadTag'];
type UpsertPayloadTag = components['schemas']['UpsertPayloadTag'];

interface TagDraft {
  name: string;
  friction: string;
  declared: DeclaredDraft;
}

const FRICTION_RE = /^\d+(\.\d+)?$/;

/**
 * Payload tag master data: site-made names with preset limits, vibration bands and a friction
 * coefficient that payloads carry. The product ships none, so an empty list is the first screen.
 * A tag's presets apply live to every payload carrying it; a tag some payload carries cannot be
 * deleted. See ADR-099.
 *
 * Adding takes a name only and opens the new tag in edit mode, as the presets are what a tag is for.
 */
export default function PayloadTagsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<PayloadTag, UpsertPayloadTag>('payload-tags');
  const grid = useCrudGridModels(crud);
  const { selected, selectedId, toggle, select } = useMasterDetailSelection(crud.items);

  const [newName, setNewName] = useState('');
  const [newNameTaken, setNewNameTaken] = useState(false);
  const edit = useCrudEditDialog<PayloadTag, UpsertPayloadTag>(crud, () => {
    setNewName('');
    setNewNameTaken(false);
  });

  const [draft, setDraft] = useState<TagDraft | null>(null);
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [errors, setErrors] = useState<{ declared: DraftErrors | null; friction: boolean; name: 'required' | 'taken' | null }>({
    declared: null,
    friction: false,
    name: null,
  });
  const [saving, setSaving] = useState(false);
  const editing = !!selected && editingFor === selected.id && draft !== null;

  const beginEdit = (tag: PayloadTag) => {
    setDraft({
      name: tag.name,
      friction: tag.friction != null ? String(tag.friction) : '',
      declared: draftOf(declaredOf(tag.drive_limits)),
    });
    setErrors({ declared: null, friction: false, name: null });
    setEditingFor(tag.id);
  };
  const cancelEdit = () => {
    setEditingFor(null);
    setDraft(null);
  };

  const openCreate = () => {
    cancelEdit();
    edit.openCreate();
  };
  const submitCreate = async () => {
    const name = newName.trim();
    if (!name) return;
    try {
      const row = await crud.create({ name });
      edit.closeDialog();
      select(row.id);
      beginEdit(row);
    } catch (error) {
      if (error instanceof ApiError && error.status === 409) setNewNameTaken(true);
    }
  };

  const save = async () => {
    if (!selected || !draft) return;
    const { declared, errors: declaredErrors } = declaredFromDraft(draft.declared);
    const friction = draft.friction.trim();
    const frictionBad = !!friction && (!FRICTION_RE.test(friction) || Number(friction) <= 0);
    const name = draft.name.trim();
    if (declaredErrors || frictionBad || !name) {
      setErrors({ declared: declaredErrors, friction: frictionBad, name: name ? null : 'required' });
      return;
    }
    setSaving(true);
    try {
      // Optimistic locking: write with the ETag only when the server row still matches the card.
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        cancelEdit();
        crud.refresh();
        return;
      }
      await crud.update(
        selected.id,
        { name, friction: friction ? Number(friction) : null, drive_limits: declared as unknown as UpsertPayloadTag['drive_limits'] },
        etag,
      );
      cancelEdit();
    } catch (error) {
      if (error instanceof ApiError && error.status === 409) {
        setErrors((prev) => ({ ...prev, name: 'taken' }));
      } else if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        cancelEdit();
        crud.refresh();
      }
    } finally {
      setSaving(false);
    }
  };

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => patchFilter('name', value));

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('payloadTags.columns.name'), flex: 1, minWidth: 160 },
      {
        field: 'payload_count',
        headerName: t('payloadTags.columns.payloads'),
        width: 90,
        align: 'right',
        headerAlign: 'right',
      },
    ],
    [t],
  );

  const shown = selected ? declaredOf(selected.drive_limits) : EMPTY_DECLARED;
  const patchDeclared = (patch: Partial<DeclaredDraft>) =>
    setDraft((prev) => (prev ? { ...prev, declared: { ...prev.declared, ...patch } } : prev));

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{ title: t('payloadTags.detail.placeholderTitle'), description: t('payloadTags.detail.placeholderDescription') }}
        list={
          <CrudTable
            title={t('payloadTags.title')}
            titleAdornment={<PageGuide page="payloadTags" />}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={toggle}
            selectedRowId={selectedId}
            emptyTitle={t('payloadTags.empty')}
            toolbarSlot={<SearchField placeholder={t('payloadTags.filterPlaceholder')} onChange={onNameFilterChange} />}
            onAdd={canWrite ? openCreate : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            deleteBlockedReason={(row) =>
              row.payload_count > 0 ? t('payloadTags.deleteBlocked', { count: row.payload_count }) : null
            }
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.name}
              titleAdornment={<Chip variant="outlined" label={t('payloadTags.detail.payloadCount', { count: selected.payload_count })} />}
              headerEditor={
                editing ? (
                  <TextField
                    fullWidth
                    required
                    label={t('payloadTags.form.name')}
                    value={draft.name}
                    error={!!errors.name}
                    helperText={errors.name ? t(`payloadTags.validation.${errors.name}`) : undefined}
                    onChange={(e) => setDraft({ ...draft, name: e.target.value })}
                  />
                ) : undefined
              }
              editing={editing}
              onEdit={canWrite ? () => beginEdit(selected) : undefined}
              footer={editing ? <EditToggleBar onCancel={cancelEdit} onSave={() => void save()} saving={saving} /> : undefined}
            >
              <DriveSection title={t('payloadTags.detail.presets')}>
                <AxisValuesField
                  testId="tag-presets"
                  values={shown.limits}
                  draft={editing ? draft.declared.limits : undefined}
                  errors={errors.declared?.limits}
                  onChange={(key, value) => editing && patchDeclared({ limits: { ...draft.declared.limits, [key]: value } })}
                />
              </DriveSection>
              <DriveSection title={t('payloadTags.detail.friction')}>
                {editing ? (
                  <TextField
                    label={t('payloadTags.detail.friction')}
                    value={draft.friction}
                    onChange={(e) => setDraft({ ...draft, friction: e.target.value })}
                    error={errors.friction}
                    helperText={errors.friction ? t('driveLimits.validation.limit') : undefined}
                    sx={{ width: 180 }}
                    slotProps={{ htmlInput: { inputMode: 'decimal' }, input: { endAdornment: unitAdornment('μ') } }}
                  />
                ) : (
                  <Box sx={{ color: selected.friction != null ? 'text.primary' : 'probe.textFaint' }}>
                    {selected.friction != null ? `${selected.friction} μ` : t('driveLimits.none')}
                  </Box>
                )}
              </DriveSection>
              <DriveSection
                title={t('driveLimits.bands.title')}
                action={
                  editing ? (
                    <AddBandButton onClick={() => patchDeclared({ bands: [...draft.declared.bands, { low: '', high: '', accel: '' }] })} />
                  ) : undefined
                }
              >
                <BandsField
                  bands={shown.bands}
                  draft={editing ? draft.declared.bands : undefined}
                  errors={errors.declared?.bands}
                  onChange={(bands) => patchDeclared({ bands })}
                />
              </DriveSection>
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('payloadTags.form.createTitle')}
        editTitle={t('payloadTags.form.createTitle')}
        onSubmit={(e) => {
          e.preventDefault();
          void submitCreate();
        }}
      >
        <TextField
          label={t('payloadTags.form.name')}
          required
          autoFocus
          value={newName}
          error={newNameTaken}
          helperText={newNameTaken ? t('payloadTags.validation.taken') : undefined}
          onChange={(e) => {
            setNewName(e.target.value);
            setNewNameTaken(false);
          }}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
