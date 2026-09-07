import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Autocomplete, Box, Chip, MenuItem, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import CellArrayField from '../../components/master/CellArrayField';
import SuggestField from '../../components/master/SuggestField';
import {
  type CellArray,
  EMPTY_CELL_ARRAY,
  parseCellArray,
  serializeCellArray,
  summarizeCellArray,
} from '../../components/master/cellArray';
import RobotInstancePanel from './RobotInstancePanel';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { asStringArray, mergeCapabilities, useCapabilityOptions } from './capabilityList';
import { normalizeChips } from '../../components/chips';
import { usePermission } from '../auth/usePermission';
import { type components } from '../../api/types';
import { ManufacturerFilter, ManufacturerSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { ROBOT_KINDS, type RobotKind, isFixedKind, robotKindOf } from './robotKind';

type RobotModel = components['schemas']['RobotModel'];
type UpsertRobotModel = components['schemas']['UpsertRobotModel'];

interface ModelFormValues {
  name: string;
  /** 제조사 = 조직 (ADR-030 Amendment 1) — 자유 문자열이 아니라 명부 참조다. */
  manufacturer_id: string;
  /** 계열 4종 — 인스턴스 칸을 정한다(디자인 A 판단 B). */
  robot_kind: RobotKind;
  /** 세부 종류(AMR · AGV · 지게차형 …) — 제안 + 새 값. */
  robot_type: string;
  /** 능력 목록 — Chip + freeSolo Autocomplete (ui_spec §3.1.1: 능력 Chip). */
  capabilities: string[];
  kinematics_model: string;
  localization_strategy: string;
  /** 치수 · 적재 · 반경 — 문자열로 받아 제출 시 숫자화(축마다 한 칸 · 단위는 라벨). */
  width_mm: string;
  depth_mm: string;
  height_mm: string;
  max_payload_kg: string;
  reach_mm: string;
  battery: string;
  comm: string;
  payload_slots: CellArray;
  /** 능력별 파라미터 (JSON) — 고급, 스키마 이전까지 원시 편집. */
  capabilityParamsJson: string;
}

const EMPTY_FORM: ModelFormValues = {
  name: '',
  manufacturer_id: '',
  robot_kind: 'mobile',
  robot_type: '',
  capabilities: [],
  kinematics_model: '',
  localization_strategy: '',
  width_mm: '',
  depth_mm: '',
  height_mm: '',
  max_payload_kg: '',
  reach_mm: '',
  battery: '',
  comm: '',
  payload_slots: EMPTY_CELL_ARRAY,
  capabilityParamsJson: '{}',
};

const DIM_FIELDS = ['width_mm', 'depth_mm', 'height_mm'] as const;
const POSITIVE_INT_RE = /^[1-9]\d*$/;
const NON_NEGATIVE_RE = /^\d+(\.\d+)?$/;

function optionalInt(raw: string): number | null {
  const s = raw.trim();
  return s ? Number(s) : null;
}

function fmtDim(model: RobotModel): string | null {
  const dims = [model.width_mm, model.depth_mm, model.height_mm];
  if (dims.every((d) => d == null)) return null;
  return dims.map((d) => (d == null ? '—' : String(d))).join(' × ') + ' mm';
}

/**
 * 로봇 기준정보 뷰 — Pattern B 레퍼런스+인스턴스 2-tier (ui_spec §3.1.1, design_decisions §10).
 *
 * 상단 = 모델(레퍼런스) 목록. 행을 클릭하면 하단에 그 모델의 factsheet(능력
 * Chip·기구학)와 **그 모델에 속한 인스턴스(실물 유닛) 하위 목록**이 열린다
 * (`RobotInstancePanel`, model_id 필터). Pattern A(EquipmentsView)의 공통 CRUD
 * 프레임을 그대로 두 계층에 재사용한다.
 *
 * 디자인 2차 A(#188~#189): 종류 = 계열 칩 + 세부 제안 입력 · 치수 W/D/H · 최대 적재 ·
 * 배터리 · 통신 = 제안 입력 · 「적재 자리」 = 셀 배열 조각(ADR-066 Amendment 1) ·
 * 작업 반경은 고정 계열에서만(모델 속성). 실시간 값은 여기 인라인하지 않는다(§11.2/§11.3).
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

  const formSchema = useMemo(() => {
    const positiveInt = z
      .string()
      .trim()
      .refine((v) => v === '' || POSITIVE_INT_RE.test(v), t('robots.validation.positive'));
    return z
      .object({
        name: z.string().trim().min(1, t('robots.validation.required')),
        manufacturer_id: z.string().trim().min(1, t('robots.validation.required')),
        robot_kind: z.enum(ROBOT_KINDS),
        robot_type: z.string().trim().min(1, t('robots.validation.required')),
        capabilities: z.array(z.string()),
        kinematics_model: z.string(),
        localization_strategy: z.string(),
        width_mm: positiveInt,
        depth_mm: positiveInt,
        height_mm: positiveInt,
        reach_mm: positiveInt,
        max_payload_kg: z
          .string()
          .trim()
          .refine((v) => v === '' || NON_NEGATIVE_RE.test(v), t('robots.validation.nonNegative')),
        battery: z.string(),
        comm: z.string(),
        payload_slots: z.custom<CellArray>(),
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
      });
  }, [t]);

  const form = useForm<ModelFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });
  const kindInForm = useWatch({ control: form.control, name: 'robot_kind' });

  // 제조사는 같은 명부의 두 번째 역할이다 (ADR-030 Amendment 1) — 조직 조회를
  // 그대로 쓴다. 자유 문자열이던 시절의 텍스트 검색은 콤보 필터가 대신한다.
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);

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
      const str = (v: number | null | undefined) => (v == null ? '' : String(v));
      form.reset({
        name: data?.name ?? '',
        manufacturer_id: data?.manufacturer_id ?? '',
        robot_kind: robotKindOf(data?.robot_kind),
        robot_type: data?.robot_type ?? '',
        capabilities: asStringArray(data?.capabilities),
        kinematics_model: data?.kinematics_model ?? '',
        localization_strategy: data?.localization_strategy ?? '',
        width_mm: str(data?.width_mm),
        depth_mm: str(data?.depth_mm),
        height_mm: str(data?.height_mm),
        max_payload_kg: str(data?.max_payload_kg),
        reach_mm: str(data?.reach_mm),
        battery: data?.battery ?? '',
        comm: data?.comm ?? '',
        payload_slots: parseCellArray(data?.payload_slots),
        capabilityParamsJson: JSON.stringify(params, null, 2),
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<RobotModel, UpsertRobotModel>(crud, resetForm);

  const capabilityOptions = useCapabilityOptions('robot');
  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // 목록은 **고르기 위한 정보**만 싣는다(시안 좌측 452 px): 이름 + 종류 + 능력.
  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('robots.columns.name'), flex: 1, minWidth: 130 },
      {
        field: 'robot_kind',
        headerName: t('robots.columns.kind'),
        width: 96,
        sortable: false,
        renderCell: (params) => (
          <Chip size="small" variant="outlined" label={t(`robots.kind.${robotKindOf(params.value)}`)} />
        ),
      },
      {
        field: 'capabilities',
        headerName: t('robots.columns.capabilities'),
        flex: 1,
        minWidth: 140,
        sortable: false,
        renderCell: (params) => {
          const caps = asStringArray(params.value);
          if (caps.length === 0) return <Typography variant="caption" color="text.disabled">—</Typography>;
          return (
            <Stack direction="row" spacing={0.5} sx={{ flexWrap: 'nowrap', overflow: 'hidden' }}>
              {caps.slice(0, 2).map((c) => (
                <Chip key={c} label={c} size="small" />
              ))}
              {caps.length > 2 && (
                <Chip label={`+${caps.length - 2}`} size="small" variant="outlined" />
              )}
            </Stack>
          );
        },
      },
    ],
    [t],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const fixed = isFixedKind(values.robot_kind);
    const body: UpsertRobotModel = {
      name: values.name,
      manufacturer_id: values.manufacturer_id,
      robot_kind: values.robot_kind,
      robot_type: values.robot_type.trim(),
      capabilities: mergeCapabilities(originalCapabilities, values.capabilities),
      capability_params: values.capabilityParamsJson.trim()
        ? (JSON.parse(values.capabilityParamsJson) as Record<string, unknown>)
        : {},
      kinematics_model: values.kinematics_model.trim() || null,
      localization_strategy: values.localization_strategy.trim() || null,
      width_mm: optionalInt(values.width_mm),
      depth_mm: optionalInt(values.depth_mm),
      height_mm: optionalInt(values.height_mm),
      max_payload_kg: values.max_payload_kg.trim() ? Number(values.max_payload_kg) : null,
      // 반경은 고정 계열의 모델 속성이다 — 이동 계열로 바꾸면 값도 함께 버린다.
      reach_mm: fixed ? optionalInt(values.reach_mm) : null,
      battery: values.battery.trim() || null,
      comm: values.comm.trim() || null,
      payload_slots: serializeCellArray(values.payload_slots) as unknown as UpsertRobotModel['payload_slots'],
    };
    await edit.submit(body);
  });

  const selectedSlots = useMemo(
    () => (selectedModel ? parseCellArray(selectedModel.payload_slots) : EMPTY_CELL_ARRAY),
    [selectedModel],
  );

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('robots.detail.placeholderTitle'),
          description: t('robots.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('robots.title')}
            titleAdornment={<PageGuide page="robots" />}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={toggleSelected}
            selectedRowId={selectedId}
            toolbarSlot={
              <Stack direction="row" spacing={1}>
                <TextField
                  size="small"
                  placeholder={t('robots.filterPlaceholder')}
                  onChange={(e) => onNameFilterChange(e.target.value.trim())}
                />
                <TextField
                  select
                  size="small"
                  value={crud.query.filters.robot_kind ?? ''}
                  onChange={(e) => crud.patchFilter('robot_kind', e.target.value)}
                  slotProps={{ select: { displayEmpty: true } }}
                  sx={{ minWidth: 120 }}
                  inputProps={{ 'aria-label': t('robots.columns.kind') }}
                >
                  <MenuItem value="">{t('robots.kind.all')}</MenuItem>
                  {ROBOT_KINDS.map((kind) => (
                    <MenuItem key={kind} value={kind}>
                      {t(`robots.kind.${kind}`)}
                    </MenuItem>
                  ))}
                </TextField>
                <ManufacturerFilter
                  organizations={orgs.organizations}
                  value={crud.query.filters.manufacturer_id ?? ''}
                  onChange={(value) => crud.patchFilter('manufacturer_id', value)}
                />
              </Stack>
            }
            onAdd={canWrite ? edit.openCreate : undefined}
            onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
          />
        }
        detail={
          selectedModel ? (
            <MasterDetailShell
              title={selectedModel.name}
              titleAdornment={
                <Chip size="small" variant="outlined" label={t(`robots.kind.${robotKindOf(selectedModel.robot_kind)}`)} />
              }
              subtitle={`${orgLabel(selectedModel.manufacturer_id)} · ${selectedModel.robot_type}`}
              onEdit={canWrite ? () => void edit.openEdit(selectedModel.id) : undefined}
              attributes={[
                {
                  label: t('organizations.field.manufacturerLabel'),
                  value: orgLabel(selectedModel.manufacturer_id),
                },
                { label: t('robots.detail.type'), value: selectedModel.robot_type },
                { label: t('robots.detail.dims'), value: fmtDim(selectedModel) },
                {
                  label: t('robots.detail.maxPayload'),
                  value: selectedModel.max_payload_kg == null ? null : `${selectedModel.max_payload_kg} kg`,
                },
                { label: t('robots.detail.battery'), value: selectedModel.battery },
                { label: t('robots.detail.comm'), value: selectedModel.comm },
                ...(isFixedKind(robotKindOf(selectedModel.robot_kind))
                  ? [
                      {
                        label: t('robots.detail.reach'),
                        value: selectedModel.reach_mm == null ? null : `${selectedModel.reach_mm} mm`,
                      },
                    ]
                  : []),
                { label: t('robots.detail.kinematics'), value: selectedModel.kinematics_model },
                {
                  label: t('robots.detail.localization'),
                  value: selectedModel.localization_strategy,
                },
                {
                  label: t('robots.columns.createdAt'),
                  value: new Date(selectedModel.created_at).toLocaleDateString(i18n.language),
                },
              ]}
              extra={
                <Stack spacing={1.5}>
                  <Stack direction="row" spacing={0.5} sx={{ flexWrap: 'wrap', gap: 0.5 }}>
                    {asStringArray(selectedModel.capabilities).map((c) => (
                      <Chip key={c} label={c} size="small" color="primary" variant="outlined" />
                    ))}
                    {asStringArray(selectedModel.capabilities).length === 0 && (
                      <Typography variant="caption" color="text.disabled">
                        {t('robots.detail.noCapabilities')}
                      </Typography>
                    )}
                  </Stack>
                  <Box>
                    <Typography variant="subtitle2" sx={{ fontWeight: 600, mb: 0.5 }}>
                      {t('robots.detail.slots')}
                    </Typography>
                    {summarizeCellArray(selectedSlots).count > 0 ? (
                      <CellArrayField key={selectedModel.id} value={selectedSlots} readOnly />
                    ) : (
                      <Typography variant="caption" color="text.disabled">
                        {t('robots.detail.noSlots')}
                      </Typography>
                    )}
                  </Box>
                </Stack>
              }
            >
              <RobotInstancePanel key={selectedModel.id} model={selectedModel} canWrite={canWrite} />
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('robots.form.createTitle')}
        editTitle={t('robots.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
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
            name="robot_kind"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                select
                label={t('robots.form.kind')}
                required
                fullWidth
                helperText={t('robots.form.kindHelp')}
              >
                {ROBOT_KINDS.map((kind) => (
                  <MenuItem key={kind} value={kind}>
                    {t(`robots.kind.${kind}`)}
                  </MenuItem>
                ))}
              </TextField>
            )}
          />
          <Controller
            name="robot_type"
            control={form.control}
            render={({ field, fieldState }) => (
              <Box sx={{ width: '100%' }}>
                <SuggestField
                  resource="robot-models"
                  field="robot_type"
                  value={field.value}
                  onChange={field.onChange}
                  label={`${t('robots.form.type')} *`}
                  helperText={fieldState.error?.message ?? t('robots.form.typeHelp')}
                />
              </Box>
            )}
          />
        </Box>
        <Controller
          name="manufacturer_id"
          control={form.control}
          render={({ field, fieldState }) => (
            <ManufacturerSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(next) => field.onChange(next ?? '')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
            />
          )}
        />
        <Box sx={{ display: 'flex', gap: 1 }}>
          {DIM_FIELDS.map((name) => (
            <Controller
              key={name}
              name={name}
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  label={t(`robots.form.${name}`)}
                  size="small"
                  fullWidth
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                  slotProps={{ input: { inputMode: 'numeric' } }}
                />
              )}
            />
          ))}
          <Controller
            name="max_payload_kg"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={t('robots.form.maxPayloadKg')}
                size="small"
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
                slotProps={{ input: { inputMode: 'decimal' } }}
              />
            )}
          />
        </Box>
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="battery"
            control={form.control}
            render={({ field }) => (
              <Box sx={{ width: '100%' }}>
                <SuggestField resource="robot-models" field="battery" value={field.value} onChange={field.onChange} label={t('robots.form.battery')} />
              </Box>
            )}
          />
          <Controller
            name="comm"
            control={form.control}
            render={({ field }) => (
              <Box sx={{ width: '100%' }}>
                <SuggestField resource="robot-models" field="comm" value={field.value} onChange={field.onChange} label={t('robots.form.comm')} />
              </Box>
            )}
          />
        </Box>
        {isFixedKind(kindInForm) && (
          <Controller
            name="reach_mm"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={t('robots.form.reachMm')}
                size="small"
                error={!!fieldState.error}
                helperText={fieldState.error?.message ?? t('robots.form.reachHelp')}
                slotProps={{ input: { inputMode: 'numeric' } }}
              />
            )}
          />
        )}
        <Box>
          <Typography variant="subtitle2" sx={{ fontWeight: 600, mb: 0.5 }}>
            {t('robots.form.slots')}
          </Typography>
          <Controller
            name="payload_slots"
            control={form.control}
            render={({ field }) => <CellArrayField value={field.value} onChange={field.onChange} />}
          />
        </Box>
        <Controller
          name="capabilities"
          control={form.control}
          render={({ field }) => (
            <Autocomplete
              multiple
              // freeSolo 는 유지 — 카탈로그 밖 벤더 능력(`x-`)을 막지 않는다.
              freeSolo
              options={capabilityOptions}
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
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
