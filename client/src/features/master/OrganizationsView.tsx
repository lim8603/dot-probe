import { useCallback, useMemo } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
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
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);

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

  // 좌 452 px — 이름과 코드. 연락처·메모·날짜는 상세로 옮겼다.
  //
  // 시안(`OrgMasterDetail`)의 "데이터셋 수"·"상태" 컬럼은 넣지 않는다: 둘 다
  // 다른 엔티티가 조직을 참조해야 나오는 값인데, #094 Master 결정이 조직을
  // **용도 중립 라벨**로 못 박고 org 참조 스레딩을 도입하지 않기로 했다
  // (ui_spec §3.1.1). 조직 도메인 재정의는 이월 A7 에서 시안과 함께 다룬다.
  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('organizations.columns.name'), flex: 1, minWidth: 200 },
      {
        field: 'code',
        headerName: t('organizations.columns.code'),
        width: 130,
        renderCell: (params) =>
          params.value ? (
            <Typography variant="body2" sx={{ fontFamily: 'monospace' }}>
              {String(params.value)}
            </Typography>
          ) : (
            <Typography variant="caption" color="text.disabled">
              —
            </Typography>
          ),
      },
    ],
    [t],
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
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('organizations.detail.placeholderTitle'),
          description: t('organizations.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('organizations.title')}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items as unknown as Array<Record<string, unknown>>}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={toggle}
            selectedRowId={selectedId}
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
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.name}
              subtitle={selected.code ?? undefined}
              onEdit={canWrite ? () => void edit.openEdit(selected.id) : undefined}
              attributes={[
                { label: t('organizations.columns.code'), value: selected.code },
                { label: t('organizations.columns.contact'), value: selected.contact },
                {
                  label: t('organizations.columns.createdAt'),
                  value: new Date(selected.created_at).toLocaleDateString(i18n.language),
                },
              ]}
            >
              {/* 메모는 문장이라 3열 격자에 넣으면 잘린다 — 본문에 편다. */}
              <Stack spacing={0.75}>
                <Typography variant="subtitle2">{t('organizations.form.notes')}</Typography>
                {selected.notes ? (
                  <Typography variant="body2" sx={{ whiteSpace: 'pre-wrap', lineHeight: 1.7 }}>
                    {selected.notes}
                  </Typography>
                ) : (
                  <Typography variant="body2" color="text.disabled">
                    {t('organizations.detail.noNotes')}
                  </Typography>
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
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
