import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Autocomplete,
  Box,
  Chip,
  Divider,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudFormDialog from '../../components/CrudForm/CrudFormDialog';
import ConfirmDeleteDialog from '../../components/CrudForm/ConfirmDeleteDialog';
import RobotInstancePanel from './RobotInstancePanel';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { asStringArray, mergeCapabilities, normalizeChips } from './capabilityList';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';

type RobotModel = components['schemas']['RobotModel'];
type UpsertRobotModel = components['schemas']['UpsertRobotModel'];

interface ModelFormValues {
  name: string;
  manufacturer: string;
  robot_type: string;
  /** 능력 목록 — Chip + freeSolo Autocomplete (ui_spec §3.1.1: 능력 Chip). */
  capabilities: string[];
  kinematics_model: string;
  localization_strategy: string;
  /** 능력별 파라미터 (JSON) — 고급, 스키마 이전까지 원시 편집. */
  capabilityParamsJson: string;
}

const EMPTY_FORM: ModelFormValues = {
  name: '',
  manufacturer: '',
  robot_type: '',
  capabilities: [],
  kinematics_model: '',
  localization_strategy: '',
  capabilityParamsJson: '{}',
};

/**
 * 로봇 기준정보 뷰 — Pattern B 레퍼런스+인스턴스 2-tier (ui_spec §3.1.1, design_decisions §10).
 *
 * 상단 = 모델(레퍼런스) 목록. 행을 클릭하면 하단에 그 모델의 factsheet(능력
 * Chip·기구학)와 **그 모델에 속한 인스턴스(실물 유닛) 하위 목록**이 열린다
 * (`RobotInstancePanel`, model_id 필터). Pattern A(EquipmentsView)의 공통 CRUD
 * 프레임을 그대로 두 계층에 재사용한다.
 *
 * 실시간 값(측위 상태·배터리·실제 위치)은 여기 인라인하지 않고 인스턴스의
 * "운영" 딥링크로만 연결한다(§11.2/§11.3).
 */
export default function RobotsView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<RobotModel, UpsertRobotModel>('robot-models');
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedModel,
    selectedId,
    toggle: toggleSelected,
  } = useMasterDetailSelection(crud.items);

  const formSchema = useMemo(
    () =>
      z
        .object({
          name: z.string().trim().min(1, t('robots.validation.required')),
          manufacturer: z.string().trim().min(1, t('robots.validation.required')),
          robot_type: z.string().trim().min(1, t('robots.validation.required')),
          capabilities: z.array(z.string()),
          kinematics_model: z.string(),
          localization_strategy: z.string(),
          capabilityParamsJson: z.string(),
        })
        .superRefine((values, ctx) => {
          const raw = values.capabilityParamsJson;
          if (!raw.trim()) return;
          let ok = false;
          try {
            const parsed: unknown = JSON.parse(raw);
            ok = typeof parsed === 'object' && parsed !== null && !Array.isArray(parsed);
          } catch {
            ok = false;
          }
          if (!ok) {
            ctx.addIssue({
              code: 'custom',
              path: ['capabilityParamsJson'],
              message: t('robots.validation.json'),
            });
          }
        }),
    [t],
  );

  const form = useForm<ModelFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // 폼이 편집하지 못하는 비문자열 능력 항목은 저장 시 원본을 보존한다(058D 리뷰).
  const [originalCapabilities, setOriginalCapabilities] = useState<unknown>(null);

  const resetForm = useCallback(
    (data: RobotModel | null) => {
      const params =
        data?.capability_params &&
        typeof data.capability_params === 'object' &&
        !Array.isArray(data.capability_params)
          ? data.capability_params
          : {};
      setOriginalCapabilities(data?.capabilities ?? null);
      form.reset({
        name: data?.name ?? '',
        manufacturer: data?.manufacturer ?? '',
        robot_type: data?.robot_type ?? '',
        capabilities: asStringArray(data?.capabilities),
        kinematics_model: data?.kinematics_model ?? '',
        localization_strategy: data?.localization_strategy ?? '',
        capabilityParamsJson: JSON.stringify(params, null, 2),
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<RobotModel, UpsertRobotModel>(crud, resetForm);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('robots.columns.name'), flex: 1, minWidth: 150 },
      { field: 'manufacturer', headerName: t('robots.columns.manufacturer'), width: 150 },
      { field: 'robot_type', headerName: t('robots.columns.type'), width: 130 },
      {
        field: 'capabilities',
        headerName: t('robots.columns.capabilities'),
        flex: 1,
        minWidth: 160,
        sortable: false,
        renderCell: (params) => {
          const caps = asStringArray(params.value);
          if (caps.length === 0) return <Typography variant="caption" color="text.disabled">—</Typography>;
          return (
            <Stack direction="row" spacing={0.5} sx={{ flexWrap: 'nowrap', overflow: 'hidden' }}>
              {caps.slice(0, 3).map((c) => (
                <Chip key={c} label={c} size="small" />
              ))}
              {caps.length > 3 && (
                <Chip label={`+${caps.length - 3}`} size="small" variant="outlined" />
              )}
            </Stack>
          );
        },
      },
      {
        field: 'created_at',
        headerName: t('robots.columns.createdAt'),
        width: 170,
        valueFormatter: (value: string) => new Date(value).toLocaleString(i18n.language),
      },
    ],
    [t, i18n.language],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertRobotModel = {
      name: values.name,
      manufacturer: values.manufacturer,
      robot_type: values.robot_type,
      capabilities: mergeCapabilities(originalCapabilities, values.capabilities),
      capability_params: values.capabilityParamsJson.trim()
        ? (JSON.parse(values.capabilityParamsJson) as Record<string, unknown>)
        : {},
      kinematics_model: values.kinematics_model.trim() || null,
      localization_strategy: values.localization_strategy.trim() || null,
    };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2 }}>
      <CrudTable
        title={t('robots.title')}
        columns={columns}
        rows={crud.items as unknown as Array<Record<string, unknown>>}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onRowClick={toggleSelected}
        selectedRowId={selectedId}
        toolbarSlot={
          <TextField
            size="small"
            placeholder={t('robots.filterPlaceholder')}
            onChange={(e) => onNameFilterChange(e.target.value.trim())}
          />
        }
        onAdd={canWrite ? edit.openCreate : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
      />

      {selectedModel && (
        <Paper variant="outlined" sx={{ mt: 2, p: 2 }}>
          <Typography variant="subtitle1" sx={{ fontWeight: 600 }}>
            {selectedModel.name}
          </Typography>
          <Stack direction="row" spacing={3} sx={{ mt: 0.5, color: 'text.secondary' }}>
            <Typography variant="body2">
              {t('robots.detail.manufacturer')}: {selectedModel.manufacturer}
            </Typography>
            <Typography variant="body2">
              {t('robots.detail.type')}: {selectedModel.robot_type}
            </Typography>
            {selectedModel.kinematics_model && (
              <Typography variant="body2">
                {t('robots.detail.kinematics')}: {selectedModel.kinematics_model}
              </Typography>
            )}
            {selectedModel.localization_strategy && (
              <Typography variant="body2">
                {t('robots.detail.localization')}: {selectedModel.localization_strategy}
              </Typography>
            )}
          </Stack>
          <Stack direction="row" spacing={0.5} sx={{ mt: 1.5, flexWrap: 'wrap', gap: 0.5 }}>
            {asStringArray(selectedModel.capabilities).map((c) => (
              <Chip key={c} label={c} size="small" color="primary" variant="outlined" />
            ))}
            {asStringArray(selectedModel.capabilities).length === 0 && (
              <Typography variant="caption" color="text.disabled">
                {t('robots.detail.noCapabilities')}
              </Typography>
            )}
          </Stack>

          <Divider sx={{ my: 2 }} />
          <RobotInstancePanel key={selectedModel.id} model={selectedModel} canWrite={canWrite} />
        </Paper>
      )}

      <CrudFormDialog
        open={edit.dialog !== 'closed'}
        title={edit.dialog === 'edit' ? t('robots.form.editTitle') : t('robots.form.createTitle')}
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
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('robots.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="manufacturer"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={t('robots.form.manufacturer')}
                required
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          <Controller
            name="robot_type"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={t('robots.form.type')}
                required
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
        </Box>
        <Controller
          name="capabilities"
          control={form.control}
          render={({ field }) => (
            <Autocomplete
              multiple
              freeSolo
              options={[]}
              value={field.value}
              // freeSolo 는 중복/공백을 걸러주지 않는다 — 정규화해서 중복 Chip
              // (키 충돌)과 중복 저장을 막는다(058D 리뷰).
              onChange={(_, value) => field.onChange(normalizeChips(value))}
              renderTags={(value, getTagProps) =>
                value.map((option, index) => (
                  <Chip label={option} size="small" {...getTagProps({ index })} key={option} />
                ))
              }
              renderInput={(params) => (
                <TextField
                  {...params}
                  label={t('robots.form.capabilities')}
                  helperText={t('robots.form.capabilitiesHelp')}
                />
              )}
            />
          )}
        />
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="kinematics_model"
            control={form.control}
            render={({ field }) => (
              <TextField {...field} label={t('robots.form.kinematics')} fullWidth />
            )}
          />
          <Controller
            name="localization_strategy"
            control={form.control}
            render={({ field }) => (
              <TextField {...field} label={t('robots.form.localization')} fullWidth />
            )}
          />
        </Box>
        <Controller
          name="capabilityParamsJson"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('robots.form.capabilityParams')}
              multiline
              minRows={3}
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('robots.form.capabilityParamsHelp')}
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
