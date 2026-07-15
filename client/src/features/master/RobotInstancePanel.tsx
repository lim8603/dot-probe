import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Autocomplete, Box, Chip, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import InstanceRuntimeLink from '../../components/master/InstanceRuntimeLink';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { asStringArray, mergeCapabilities, normalizeChips } from './capabilityList';
import { type components } from '../../api/types';

type RobotModel = components['schemas']['RobotModel'];
type RobotInstance = components['schemas']['RobotInstance'];
type UpsertRobotInstance = components['schemas']['UpsertRobotInstance'];

interface InstanceFormValues {
  serial_number: string;
  /** 능력 오버라이드 — 비우면 모델 능력을 상속(서버에 null 저장). */
  capabilities_override: string[];
}

const EMPTY_FORM: InstanceFormValues = { serial_number: '', capabilities_override: [] };

/**
 * 로봇 인스턴스(실물 유닛) 하위 목록 — 선택된 모델에 속한 인스턴스만 보인다
 * (`model_id` 필터). Pattern B 의 인스턴스 tier (design_decisions §10.2/§10.5).
 *
 * 부모(RobotsView)가 `key={model.id}` 로 렌더하므로 모델을 바꾸면 이 패널이
 * 재마운트되고 `useCrudResource` 의 초기 필터가 새 model_id 로 고정된다.
 *
 * **초기 위치(시드 pose)·측위 상태는 이 화면이 아니라 운영(관제)에서** 다룬다
 * (§11.3 — 실측/실제 위치는 런타임 값). 각 행의 "운영" 링크가 그리로 연결된다.
 */
export default function RobotInstancePanel({
  model,
  canWrite,
}: {
  model: RobotModel;
  canWrite: boolean;
}) {
  const { t, i18n } = useTranslation('solution');
  const crud = useCrudResource<RobotInstance, UpsertRobotInstance>('robot-instances', {
    filters: { model_id: model.id },
  });
  const grid = useCrudGridModels(crud);

  // 폼이 편집하지 않는 capability_params_override, 그리고 능력 오버라이드의
  // 비문자열 항목은 저장 시 원본을 보존한다(058D 리뷰).
  const [originalParamsOverride, setOriginalParamsOverride] = useState<unknown>(null);
  const [originalOverride, setOriginalOverride] = useState<unknown>(null);

  const formSchema = useMemo(
    () =>
      z.object({
        serial_number: z.string().trim().min(1, t('robots.instances.validation.serialRequired')),
        capabilities_override: z.array(z.string()),
      }),
    [t],
  );
  const form = useForm<InstanceFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const resetForm = useCallback(
    (data: RobotInstance | null) => {
      setOriginalParamsOverride(data?.capability_params_override ?? null);
      setOriginalOverride(data?.capabilities_override ?? null);
      form.reset({
        serial_number: data?.serial_number ?? '',
        capabilities_override: asStringArray(data?.capabilities_override),
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<RobotInstance, UpsertRobotInstance>(crud, resetForm);

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'serial_number', headerName: t('robots.instances.columns.serial'), flex: 1, minWidth: 160 },
      {
        field: 'capabilities_override',
        headerName: t('robots.instances.columns.override'),
        width: 130,
        sortable: false,
        renderCell: (params) => {
          const overrides = asStringArray(params.value);
          return overrides.length > 0 ? (
            <Chip label={t('robots.instances.overridden', { count: overrides.length })} size="small" color="warning" variant="outlined" />
          ) : (
            <Typography variant="caption" color="text.disabled">
              {t('robots.instances.inherited')}
            </Typography>
          );
        },
      },
      {
        field: 'created_at',
        headerName: t('robots.instances.columns.registeredAt'),
        width: 170,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
      {
        // §11.2: 헤더 = "운영"(≠"상태"). 실시간 상태는 복제하지 않고 링크만.
        field: '_runtime',
        headerName: t('robots.instances.columns.runtime'),
        width: 110,
        sortable: false,
        filterable: false,
        renderCell: (params) => (
          <InstanceRuntimeLink
            to={`/fleet?robot=${encodeURIComponent(String(params.row.serial_number))}`}
          />
        ),
      },
    ],
    [t, i18n.language],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    // 비문자열 항목까지 합친 결과가 비어 있을 때만 "모델 상속"(null)으로 저장한다.
    const merged = mergeCapabilities(originalOverride, values.capabilities_override);
    const body: UpsertRobotInstance = {
      model_id: model.id,
      serial_number: values.serial_number,
      capabilities_override: merged.length > 0 ? merged : null,
      capability_params_override: originalParamsOverride,
    };
    await edit.submit(body);
  });

  return (
    <Box>
      <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
        {t('robots.instances.title')}
      </Typography>
      <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: 0.5 }}>
        {t('robots.instances.caption')}
      </Typography>
      <CrudTable
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onAdd={canWrite ? edit.openCreate : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
      />

      <CrudFormDialog
        open={edit.dialog !== 'closed'}
        title={
          edit.dialog === 'edit'
            ? t('robots.instances.form.editTitle')
            : t('robots.instances.form.createTitle', { model: model.name })
        }
        onSubmit={(e) => void onSubmit(e)}
        onClose={edit.closeDialog}
        saving={edit.saving}
        conflict={edit.conflict}
        onReload={() => void edit.reloadConflicted()}
        footerCaption={
          edit.dialog === 'edit' && edit.editing
            ? t('robots.form.lastEdited', {
                when: new Date(edit.editing.updatedAt).toLocaleString(i18n.language),
              })
            : undefined
        }
      >
        <Controller
          name="serial_number"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('robots.instances.form.serial')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('robots.instances.form.serialHelp')}
              autoFocus
            />
          )}
        />
        <Controller
          name="capabilities_override"
          control={form.control}
          render={({ field }) => (
            <Autocomplete
              multiple
              freeSolo
              options={asStringArray(model.capabilities)}
              value={field.value}
              onChange={(_, value) => field.onChange(normalizeChips(value))}
              renderTags={(value, getTagProps) =>
                value.map((option, index) => (
                  <Chip label={option} size="small" {...getTagProps({ index })} key={option} />
                ))
              }
              renderInput={(params) => (
                <TextField
                  {...params}
                  label={t('robots.instances.form.override')}
                  helperText={t('robots.instances.form.overrideHelp')}
                />
              )}
            />
          )}
        />
      </CrudFormDialog>

      <ConfirmDeleteDialog
        open={edit.deleting !== null}
        targetName={edit.deleting?.row.serial_number ?? ''}
        onConfirm={() => void edit.confirmDelete()}
        onClose={edit.closeDelete}
        deleting={edit.removing}
      />
    </Box>
  );
}
