import { useCallback, useMemo } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';

type Organization = components['schemas']['Organization'];
type UpsertOrganization = components['schemas']['UpsertOrganization'];

interface OrgFormValues {
  name: string;
  code: string;
  contact: string;
  notes: string;
}

const EMPTY_FORM: OrgFormValues = { name: '', code: '', contact: '', notes: '' };

/**
 * 조직 기준정보 뷰 — Pattern A 단일 마스터 (ui_spec §3.1.1, TASK-155).
 *
 * 조직은 용도 중립 그룹/식별 라벨(domain_model §Organization)로, 격리·권한·과금
 * 경계가 아니다. 다른 엔티티의 org 참조 스레딩은 도입하지 않는다 — 순수 라벨
 * CRUD(#094 Master 결정). 인스턴스 tier·런타임 값이 없어 Payload/Robot 의
 * 마스터-디테일보다 단순하다.
 */
export default function OrganizationsView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Organization, UpsertOrganization>('organizations');
  const grid = useCrudGridModels(crud);

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('organizations.validation.required')),
        code: z.string(),
        contact: z.string(),
        notes: z.string(),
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
        contact: data?.contact ?? '',
        notes: data?.notes ?? '',
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<Organization, UpsertOrganization>(crud, resetForm);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('organizations.columns.name'), flex: 1, minWidth: 180 },
      {
        field: 'code',
        headerName: t('organizations.columns.code'),
        width: 150,
        renderCell: (params) =>
          params.value ? (
            <Typography variant="body2" sx={{ fontFamily: 'monospace' }}>
              {params.value}
            </Typography>
          ) : (
            <Typography variant="caption" color="text.disabled">
              —
            </Typography>
          ),
      },
      { field: 'contact', headerName: t('organizations.columns.contact'), flex: 1, minWidth: 160 },
      {
        field: 'created_at',
        headerName: t('organizations.columns.createdAt'),
        width: 170,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertOrganization = {
      name: values.name,
      code: values.code.trim() || null,
      contact: values.contact.trim() || null,
      notes: values.notes.trim() || null,
    };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('organizations.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        toolbarSlot={
          <TextField
            size="small"
            placeholder={t('organizations.filterPlaceholder')}
            onChange={(e) => onNameFilterChange(e.target.value.trim())}
          />
        }
        onAdd={canWrite ? edit.openCreate : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
      />

      <CrudFormDialog
        open={edit.dialog !== 'closed'}
        title={
          edit.dialog === 'edit'
            ? t('organizations.form.editTitle')
            : t('organizations.form.createTitle')
        }
        onSubmit={(e) => void onSubmit(e)}
        onClose={edit.closeDialog}
        saving={edit.saving}
        conflict={edit.conflict}
        onReload={() => void edit.reloadConflicted()}
        footerCaption={
          edit.dialog === 'edit' && edit.editing
            ? t('organizations.form.lastEdited', {
                when: new Date(edit.editing.updatedAt).toLocaleString(i18n.language),
              })
            : undefined
        }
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
          render={({ field }) => (
            <TextField
              {...field}
              label={t('organizations.form.code')}
              helperText={t('organizations.form.codeHelper')}
              slotProps={{ input: { sx: { fontFamily: 'monospace' } } }}
            />
          )}
        />
        <Controller
          name="contact"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} label={t('organizations.form.contact')} />
          )}
        />
        <Controller
          name="notes"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} label={t('organizations.form.notes')} multiline minRows={2} />
          )}
        />
      </CrudFormDialog>

      <ConfirmDeleteDialog
        open={edit.deleting !== null}
        targetName={edit.deleting?.row.name ?? ''}
        onConfirm={() => void edit.confirmDelete()}
        onClose={edit.closeDelete}
        deleting={edit.removing}
      />
    </Box>
  );
}
