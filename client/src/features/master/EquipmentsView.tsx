import { useMemo, useRef, useState } from 'react';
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
import { usePermission } from '../auth/usePermission';
import { ApiError, type components } from '../../api/types';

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
 * `useCrudResource`(서버 페이징·정렬·필터 + 낙관적 잠금) + `CrudTable` +
 * `CrudFormDialog`(rhf+zod) + `ConfirmDeleteDialog` 를 전부 관통한다.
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

  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: { name: '', equipment_type: 'Charger', properties: '{}' },
  });

  // 다이얼로그/낙관 잠금 상태 — 편집 대상 id 와 그 시점의 ETag 를 함께 보관한다.
  const [dialog, setDialog] = useState<'closed' | 'create' | 'edit'>('closed');
  const [editing, setEditing] = useState<{ id: string; etag: string | null } | null>(null);
  const [conflict, setConflict] = useState(false);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState<Equipment | null>(null);
  const [removing, setRemoving] = useState(false);
  const filterDebounce = useRef<ReturnType<typeof setTimeout>>(undefined);

  const columns: GridColDef[] = [
    { field: 'name', headerName: t('equipments.columns.name'), flex: 1, minWidth: 160 },
    {
      field: 'equipment_type',
      headerName: t('equipments.columns.type'),
      width: 160,
      valueFormatter: (value: string) =>
        t(`equipments.types.${value}`, { defaultValue: value }),
    },
    {
      field: 'created_at',
      headerName: t('equipments.columns.createdAt'),
      width: 180,
      valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
    },
  ];

  const sortModel: GridSortModel = crud.query.sort
    ? [
        {
          field: crud.query.sort.split(':')[0],
          sort: crud.query.sort.endsWith(':desc') ? 'desc' : 'asc',
        },
      ]
    : [];

  const resetTo = (values: FormValues) => {
    form.reset(values);
    setConflict(false);
  };

  const openCreate = () => {
    resetTo({ name: '', equipment_type: 'Charger', properties: '{}' });
    setEditing(null);
    setDialog('create');
  };

  const loadForEdit = async (id: string) => {
    const { data, etag } = await crud.getForEdit(id);
    setEditing({ id, etag });
    resetTo({
      name: data.name,
      equipment_type: data.equipment_type as FormValues['equipment_type'],
      properties: JSON.stringify(data.properties ?? {}, null, 2),
    });
  };

  const openEdit = async (id: string | number) => {
    await loadForEdit(String(id));
    setDialog('edit');
  };

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertEquipment = {
      name: values.name,
      equipment_type: values.equipment_type,
      properties: values.properties.trim()
        ? (JSON.parse(values.properties) as Record<string, unknown>)
        : {},
    };
    setSaving(true);
    try {
      if (dialog === 'edit' && editing) {
        await crud.update(editing.id, body, editing.etag);
      } else {
        await crud.create(body);
      }
      setDialog('closed');
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) setConflict(true);
      // 그 외 에러 토스트는 useCrudResource 가 처리 — 다이얼로그는 유지한다.
    } finally {
      setSaving(false);
    }
  });

  const onDeleteConfirm = async () => {
    if (!deleting) return;
    setRemoving(true);
    try {
      await crud.remove(deleting.id);
      setDeleting(null);
    } catch {
      // 실패 토스트는 훅이 처리 — 다이얼로그는 유지.
    } finally {
      setRemoving(false);
    }
  };

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('equipments.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        paginationModel={{ page: crud.query.page, pageSize: crud.query.pageSize }}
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
        onAdd={canWrite ? openCreate : undefined}
        onEdit={canWrite ? (id) => void openEdit(id) : undefined}
        onDelete={
          canWrite
            ? (id) => setDeleting(crud.items.find((item) => item.id === id) ?? null)
            : undefined
        }
      />

      <CrudFormDialog
        open={dialog !== 'closed'}
        title={dialog === 'edit' ? t('equipments.form.editTitle') : t('equipments.form.createTitle')}
        onSubmit={(e) => void onSubmit(e)}
        onClose={() => setDialog('closed')}
        saving={saving}
        conflict={conflict}
        onReload={() => editing && void loadForEdit(editing.id)}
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
        open={deleting !== null}
        targetName={deleting?.name ?? ''}
        onConfirm={() => void onDeleteConfirm()}
        onClose={() => setDeleting(null)}
        deleting={removing}
      />
    </Box>
  );
}
