import { useEffect, useMemo, useRef, useState } from 'react';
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
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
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
 * 편집/삭제 모두 단건 조회로 얻은 ETag 를 If-Match 로 보내고, 412 는 폼에서는
 * conflict 배너, 삭제에서는 경고 토스트 + 목록 새로고침으로 처리한다.
 * `properties` JSON 동적 폼은 TASK-058C 에서 다듬는다 — 여기서는 JSON 텍스트 입력.
 */
export default function EquipmentsView() {
  const { t, i18n } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const canWrite = usePermission('solution:write');
  const dispatch = useAppDispatch();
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

  // 다이얼로그/낙관 잠금 상태 — 편집 대상 id 와 그 시점의 ETag·수정 시각을 보관.
  const [dialog, setDialog] = useState<'closed' | 'create' | 'edit'>('closed');
  const [editing, setEditing] = useState<{
    id: string;
    etag: string | null;
    updatedAt: string;
  } | null>(null);
  const [conflict, setConflict] = useState(false);
  const [saving, setSaving] = useState(false);
  const [deleting, setDeleting] = useState<{ row: Equipment; etag: string | null } | null>(null);
  const [removing, setRemoving] = useState(false);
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

  const toastError = (error: unknown) => {
    const detail = error instanceof Error ? error.message : String(error);
    dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
  };

  const resetTo = (values: FormValues) => {
    form.reset(values);
    setConflict(false);
  };

  const openCreate = () => {
    resetTo(emptyForm);
    setEditing(null);
    setDialog('create');
  };

  const loadForEdit = async (id: string) => {
    const { data, etag } = await crud.getForEdit(id);
    setEditing({ id, etag, updatedAt: data.updated_at });
    resetTo({
      name: data.name,
      equipment_type: data.equipment_type as FormValues['equipment_type'],
      properties: JSON.stringify(data.properties ?? {}, null, 2),
    });
  };

  const openEdit = async (id: string | number) => {
    try {
      await loadForEdit(String(id));
      setDialog('edit');
    } catch (error) {
      // 예: 다른 사용자가 방금 삭제한 행 — 무피드백 클릭이 되지 않도록 토스트.
      toastError(error);
      crud.refresh();
    }
  };

  const reloadConflicted = async () => {
    if (!editing) return;
    try {
      await loadForEdit(editing.id);
    } catch (error) {
      toastError(error);
      setDialog('closed');
      crud.refresh();
    }
  };

  const openDelete = async (id: string | number) => {
    try {
      const { data, etag } = await crud.getForEdit(String(id));
      setDeleting({ row: data, etag });
    } catch (error) {
      toastError(error);
      crud.refresh();
    }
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
      await crud.remove(deleting.row.id, deleting.etag);
      setDeleting(null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        // 삭제 충돌: 대상이 그 사이 수정됨 — 닫고 새로고침해 최신 상태를 보인다.
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setDeleting(null);
        crud.refresh();
      }
      // 그 외 실패 토스트는 훅이 처리 — 다이얼로그는 유지.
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
        onAdd={canWrite ? openCreate : undefined}
        onEdit={canWrite ? (id) => void openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void openDelete(id) : undefined}
      />

      <CrudFormDialog
        open={dialog !== 'closed'}
        title={dialog === 'edit' ? t('equipments.form.editTitle') : t('equipments.form.createTitle')}
        onSubmit={(e) => void onSubmit(e)}
        onClose={() => setDialog('closed')}
        saving={saving}
        conflict={conflict}
        onReload={() => void reloadConflicted()}
        footerCaption={
          dialog === 'edit' && editing
            ? t('equipments.form.lastEdited', {
                when: new Date(editing.updatedAt).toLocaleString(i18n.language),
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
        open={deleting !== null}
        targetName={deleting?.row.name ?? ''}
        onConfirm={() => void onDeleteConfirm()}
        onClose={() => setDeleting(null)}
        deleting={removing}
      />
    </Box>
  );
}
