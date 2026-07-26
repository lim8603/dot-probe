import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Autocomplete, Box, Chip, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import InstanceRuntimeLink from '../../components/master/InstanceRuntimeLink';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { asStringArray, mergeCapabilities, normalizeChips } from './capabilityList';
import { type components } from '../../api/types';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations } from './useOrganizations';

type RobotModel = components['schemas']['RobotModel'];
type RobotInstance = components['schemas']['RobotInstance'];
type UpsertRobotInstance = components['schemas']['UpsertRobotInstance'];

interface InstanceFormValues {
  serial_number: string;
  /** 능력 오버라이드 — 비우면 모델 능력을 상속(서버에 null 저장). */
  capabilities_override: string[];
  /** 초기 위치(시드) — 셋 다 비우면 미지정(null). 문자열로 받아 제출 시 숫자화. */
  seed_x: string;
  seed_y: string;
  seed_theta: string;
  /** 조직 라벨 — **개체에만** 붙는다(모델은 벤더 카탈로그, ADR-030). */
  organization_id: string;
}

const EMPTY_FORM: InstanceFormValues = {
  serial_number: '',
  capabilities_override: [],
  seed_x: '',
  seed_y: '',
  seed_theta: '',
  organization_id: '',
};

/** 서버 `seed_pose` JSON 이 `{x,y,theta}` 숫자 형태면 그 값, 아니면 null(미지정). */
function asSeedPose(pose: unknown): { x: number; y: number; theta: number } | null {
  if (typeof pose === 'object' && pose !== null) {
    const p = pose as Record<string, unknown>;
    if (typeof p.x === 'number' && typeof p.y === 'number' && typeof p.theta === 'number') {
      return { x: p.x, y: p.y, theta: p.theta };
    }
  }
  return null;
}

/** 폼 리셋용 문자열 3종 — 미지정이면 전부 빈 문자열. */
function seedPoseToForm(pose: unknown): Pick<InstanceFormValues, 'seed_x' | 'seed_y' | 'seed_theta'> {
  const parsed = asSeedPose(pose);
  return parsed
    ? { seed_x: String(parsed.x), seed_y: String(parsed.y), seed_theta: String(parsed.theta) }
    : { seed_x: '', seed_y: '', seed_theta: '' };
}

/** 시드 pose 필드 3종 — 라벨 키만 다른 동형 필드라 선언으로 묶는다(드리프트 방지). */
const SEED_FIELDS = [
  { name: 'seed_x', labelKey: 'robots.instances.form.seedX' },
  { name: 'seed_y', labelKey: 'robots.instances.form.seedY' },
  { name: 'seed_theta', labelKey: 'robots.instances.form.seedTheta' },
] as const;

/**
 * 로봇 인스턴스(실물 유닛) 하위 목록 — 선택된 모델에 속한 인스턴스만 보인다
 * (`model_id` 필터). Pattern B 의 인스턴스 tier (design_decisions §10.2/§10.5).
 *
 * 부모(RobotsView)가 `key={model.id}` 로 렌더하므로 모델을 바꾸면 이 패널이
 * 재마운트되고 `useCrudResource` 의 초기 필터가 새 model_id 로 고정된다.
 *
 * 초기 위치(시드 pose)의 **영속 등록**은 여기(기준정보)서 한다 — #101 부터
 * 서버 `robot_instances.seed_pose` 로 저장(#090 이월 해소). **실측·측위 상태는
 * 여전히 운영(관제) 소관**(§11.3 — 런타임 값 복제 금지), 각 행의 "운영" 링크가
 * 그리로 연결된다.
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

  const formSchema = useMemo(() => {
    const seedField = z
      .string()
      .trim()
      .refine((v) => v === '' || Number.isFinite(Number(v)), t('robots.instances.validation.seedNumber'));
    return z
      .object({
        serial_number: z.string().trim().min(1, t('robots.instances.validation.serialRequired')),
        capabilities_override: z.array(z.string()),
        seed_x: seedField,
        seed_y: seedField,
        seed_theta: seedField,
        organization_id: z.string(),
      })
      .refine(
        (v) => {
          const filled = [v.seed_x, v.seed_y, v.seed_theta].filter((s) => s.trim() !== '').length;
          return filled === 0 || filled === 3;
        },
        { message: t('robots.instances.validation.seedAllOrNone'), path: ['seed_theta'] },
      );
  }, [t]);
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
        ...seedPoseToForm(data?.seed_pose),
        organization_id: data?.organization_id ?? '',
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<RobotInstance, UpsertRobotInstance>(crud, resetForm);
  const orgs = useOrganizations();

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
        // 영속 시드 pose(§11.3) — 등록 정보이지 런타임 위치가 아니다.
        field: 'seed_pose',
        headerName: t('robots.instances.columns.seedPose'),
        width: 150,
        sortable: false,
        renderCell: (params) => {
          // 지정/미지정을 칩으로 가른다(시안) — 회색 글자로 두면 값이 있는 행과
          // 없는 행이 목록을 훑을 때 구분되지 않는다.
          const pose = asSeedPose(params.value);
          return pose ? (
            <Chip
              size="small"
              label={`(${pose.x.toFixed(1)}, ${pose.y.toFixed(1)})`}
              sx={{ height: 22, fontSize: 11.5 }}
            />
          ) : (
            <Chip
              size="small"
              variant="outlined"
              label={t('robots.instances.seedUnset')}
              sx={{ height: 22, fontSize: 11.5, color: 'text.disabled', borderStyle: 'dashed' }}
            />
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
    const seedFilled = values.seed_x.trim() !== '';
    const body: UpsertRobotInstance = {
      model_id: model.id,
      serial_number: values.serial_number,
      capabilities_override: merged.length > 0 ? merged : null,
      capability_params_override: originalParamsOverride,
      seed_pose: seedFilled
        ? { x: Number(values.seed_x), y: Number(values.seed_y), theta: Number(values.seed_theta) }
        : null,
      organization_id: values.organization_id || null,
    };
    await edit.submit(body);
  });

  return (
    <Box>
      <Stack direction="row" alignItems="center" spacing={1}>
        <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
          {t('robots.instances.title')}
        </Typography>
        <Chip
          size="small"
          label={crud.total}
          color="primary"
          variant="outlined"
          sx={{ height: 20, fontSize: 11.5, fontWeight: 700 }}
        />
      </Stack>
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

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('robots.instances.form.createTitle', { model: model.name })}
        editTitle={t('robots.instances.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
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
          name="organization_id"
          control={form.control}
          render={({ field }) => (
            <OrganizationSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(value) => field.onChange(value ?? '')}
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
        <Box sx={{ display: 'flex', gap: 1 }}>
          {SEED_FIELDS.map(({ name, labelKey }) => (
            <Controller
              key={name}
              name={name}
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  label={t(labelKey)}
                  error={!!fieldState.error}
                  helperText={
                    fieldState.error?.message ??
                    (name === 'seed_theta' ? t('robots.instances.form.seedHelp') : undefined)
                  }
                  size="small"
                />
              )}
            />
          ))}
        </Box>
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} targetName={(row) => row.serial_number} />
    </Box>
  );
}
