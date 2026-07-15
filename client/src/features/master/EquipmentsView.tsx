import { useCallback, useEffect, useMemo, useRef } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, MenuItem, TextField } from '@mui/material';
import type { GridColDef, GridSortModel } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';

type Equipment = components['schemas']['Equipment'];
type UpsertEquipment = components['schemas']['UpsertEquipment'];

/** 장비 타입 목록 (domain_model §3.7 EquipmentType). */
const EQUIPMENT_TYPES = [
  'Charger',
  'SwapStation',
  'Shutter',
  'Door',
  'Conveyor',
  'Elevator',
  'Workstation',
] as const;

/**
 * 장비 기준정보 뷰 — 공통 CRUD 프레임의 레퍼런스 구현 (TASK-058A tracer bullet).
 *
 * `useCrudResource`(서버 페이징·정렬·필터 + 낙관적 잠금) + `useCrudEditDialog`
 * (편집/삭제/412 안무) + `CrudTable` + `CrudFormDialog`(rhf+zod) +
 * `ConfirmDeleteDialog` 를 전부 관통한다.
 * `properties` JSON 동적 폼은 TASK-058C 에서 다듬는다 — 여기서는 JSON 텍스트 입력.
 */
export default function EquipmentsView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Equipment, UpsertEquipment>('equipments');

  const formSchema = useMemo(
    () =>
      z.object({
        name: z.string().trim().min(1, t('equipments.validation.nameRequired')),
        equipment_type: z.enum(EQUIPMENT_TYPES),
        properties: z.string().refine((raw) => {
          if (!raw.trim()) return true;
          try {
            const parsed: unknown = JSON.parse(raw);
            return typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed);
          } catch {
            return false;
          }
        }, t('equipments.validation.propertiesJson')),
      }),
    [t],
  );
  type FormValues = z.infer<typeof formSchema>;
  const emptyForm = useMemo<FormValues>(
    () => ({ name: '', equipment_type: 'Charger', properties: '{}' }),
    [],
  );

  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: emptyForm,
  });

  const resetForm = useCallback(
    (data: Equipment | null) => {
      form.reset(
        data
          ? {
              name: data.name,
              equipment_type: data.equipment_type as FormValues['equipment_type'],
              properties: JSON.stringify(data.properties ?? {}, null, 2),
            }
          : emptyForm,
      );
    },
    [form, emptyForm],
  );
  const edit = useCrudEditDialog<Equipment, UpsertEquipment>(crud, resetForm);

  const filterDebounce = useRef<ReturnType<typeof setTimeout>>(undefined);
  // 언마운트 시 대기 중인 디바운스 타이머 정리.
  useEffect(() => () => clearTimeout(filterDebounce.current), []);

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('equipments.columns.name'), flex: 1, minWidth: 160 },
      {
        field: 'equipment_type',
        headerName: t('equipments.columns.type'),
        width: 160,
        valueFormatter: (value: string) => t(`equipments.types.${value}`, { defaultValue: value }),
      },
      {
        field: 'created_at',
        headerName: t('equipments.columns.createdAt'),
        width: 180,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  const sortModel: GridSortModel = useMemo(
    () =>
      crud.query.sort
        ? [
            {
              field: crud.query.sort.split(':')[0],
              sort: crud.query.sort.endsWith(':desc') ? 'desc' : 'asc',
            },
          ]
        : [],
    [crud.query.sort],
  );
  const paginationModel = useMemo(
    () => ({ page: crud.query.page, pageSize: crud.query.pageSize }),
    [crud.query.page, crud.query.pageSize],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertEquipment = {
      name: values.name,
      equipment_type: values.equipment_type,
      properties: values.properties.trim()
        ? (JSON.parse(values.properties) as Record<string, unknown>)
        : {},
    };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('equipments.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        paginationModel={paginationModel}
        onPaginationModelChange={(model) => {
          if (model.pageSize !== crud.query.pageSize) crud.setPageSize(model.pageSize);
          else crud.setPage(model.page);
        }}
        sortModel={sortModel}
        onSortModelChange={(model) =>
          crud.setSort(model[0] ? `${model[0].field}:${model[0].sort ?? 'asc'}` : undefined)
        }
        toolbarSlot={
          <TextField
            size="small"
            placeholder={t('equipments.filterPlaceholder')}
            onChange={(e) => {
              clearTimeout(filterDebounce.current);
              const value = e.target.value.trim();
              filterDebounce.current = setTimeout(() => {
                crud.setFilters(value ? { name: value } : {});
              }, 300);
            }}
          />
        }
        onAdd={canWrite ? edit.openCreate : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
      />

      <CrudFormDialog
        open={edit.dialog !== 'closed'}
        title={
          edit.dialog === 'edit' ? t('equipments.form.editTitle') : t('equipments.form.createTitle')
        }
        onSubmit={(e) => void onSubmit(e)}
        onClose={edit.closeDialog}
        saving={edit.saving}
        conflict={edit.conflict}
        onReload={() => void edit.reloadConflicted()}
        footerCaption={
          edit.dialog === 'edit' && edit.editing
            ? t('equipments.form.lastEdited', {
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
              label={t('equipments.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('equipments.form.nameHelp')}
              autoFocus
            />
          )}
        />
        <Controller
          name="equipment_type"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} select label={t('equipments.form.type')} required>
              {EQUIPMENT_TYPES.map((type) => (
                <MenuItem key={type} value={type}>
                  {t(`equipments.types.${type}`)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="properties"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('equipments.form.properties')}
              multiline
              minRows={3}
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('equipments.form.propertiesHelp')}
              slotProps={{ input: { sx: { fontFamily: 'monospace', fontSize: 13 } } }}
            />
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
