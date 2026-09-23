import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Autocomplete,
  Box,
  Chip,
  FormControlLabel,
  MenuItem,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import PageGuide from '../../components/layout/PageGuide';
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import CellArrayField from '../../components/master/CellArrayField';
import PickOrTypeField from '../../components/master/PickOrTypeField';
import {
  type CellArray,
  EMPTY_CELL_ARRAY,
  fromDims,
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
import { ApiError, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import EditToggleBar from '../../components/master/EditToggleBar';
import { ManufacturerFilter, ManufacturerSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { ROBOT_KINDS, type RobotKind, drivesFor, isFixedKind, robotKindOf, useRobotCatalog } from './robotKind';
import { useBatchPrefix } from '../settings/useSettings';
import { FilterSelect, SearchField } from '../../components/master/FilterField';
import { MONO_FONT } from '../../theme/theme';
import { withUnit } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import { formatDate } from '../../lib/dateFormat';

type RobotModel = components['schemas']['RobotModel'];
type UpsertRobotModel = components['schemas']['UpsertRobotModel'];

interface ModelFormValues {
  name: string;
  /** 제조사 = 조직 (ADR-030 Amendment 1) — 자유 문자열이 아니라 명부 참조다. */
  manufacturer_id: string;
  /** 종류 일곱 — 계열이 인스턴스 칸과 구동방식 목록을 정한다(3차 A 4.2 · D2). */
  robot_kind: RobotKind;
  /** 구동방식 — 종류 계열의 허용 집합에서. 고정 계열은 칸이 잠기고 비어 있다. */
  drive: string;
  /** 다중 적재 — 꺼지면 적재 자리는 1(셀 배열 없음 · 3차 A 4.1). */
  multi_load: boolean;
  /** 능력 목록 — Chip + freeSolo Autocomplete (ui_spec §3.1.1: 능력 Chip). */
  capabilities: string[];
  /** 치수 · 적재 · 반경 — 문자열로 받아 제출 시 숫자화(축마다 한 칸 · 단위는 라벨). */
  width_mm: string;
  depth_mm: string;
  height_mm: string;
  max_payload_kg: string;
  reach_mm: string;
  /** 회전 반경 (mm) — 조향식 구동일 때만 서는 칸 (TASK-165 S2 · 게이트 `turning_radius_fits`). */
  turning_radius_mm: string;
  battery: string;
  /** 만충 가동 시간 · 충전 시간 (분) — 게이트 `battery_swap_enough` 의 재료 (TASK-165 S4). */
  runtime_min: string;
  charge_time_min: string;
  comm: string;
  /** 모델별 시리얼 접두어(D6) — 비우면 전역 설정값. */
  serial_prefix: string;
  payload_slots: CellArray;
  /** 능력 세부값 (JSON) — 고급, 스키마 이전까지 원시 편집. 편집 폼 맨 끝 칸(규칙 28). */
  capabilityParamsJson: string;
}

const EMPTY_FORM: ModelFormValues = {
  name: '',
  manufacturer_id: '',
  robot_kind: 'amr',
  drive: '',
  multi_load: false,
  capabilities: [],
  width_mm: '',
  depth_mm: '',
  height_mm: '',
  max_payload_kg: '',
  reach_mm: '',
  turning_radius_mm: '',
  battery: '',
  runtime_min: '',
  charge_time_min: '',
  comm: '',
  serial_prefix: '',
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
 * 디자인 3차 A(#195 · S7): 종류 = 콤보 하나에 일곱(계열 칩 + 세부 2단 폐지) · 「다중 적재」
 * 스위치가 켜질 때만 셀 배열(ADR-066 Amendment 1) · 구동방식 = 종류별 허용 집합(고정은 잠김) ·
 * 배터리 · 통신 = 카탈로그 콤보 + 「직접 입력…」 · 기능 칩은 폼 마지막. 목록 셋은 `/robot-catalog`.
 * 치수 W/D/H · 최대 적재 · 작업 반경(고정 계열만). 실시간 값은 여기 인라인하지 않는다(§11.2/§11.3).
 *
 * 「+ 추가」는 필수 셋(모델명 · 제조사 · 종류)만 받는 440 폼이다(#212 리뷰 R10) — 만들면 카드가 편집으로
 * 열리고 나머지 칸을 거기서 채운다.
 */
export default function RobotsView() {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<RobotModel, UpsertRobotModel>('robot-models');
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedModel,
    selectedId,
    toggle: toggleSelected,
    select: selectModel,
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
        drive: z.string(),
        multi_load: z.boolean(),
        capabilities: z.array(z.string()),
        width_mm: positiveInt,
        depth_mm: positiveInt,
        height_mm: positiveInt,
        reach_mm: positiveInt,
        turning_radius_mm: positiveInt,
        runtime_min: positiveInt,
        charge_time_min: positiveInt,
        max_payload_kg: z
          .string()
          .trim()
          .refine((v) => v === '' || NON_NEGATIVE_RE.test(v), t('robots.validation.nonNegative')),
        battery: z.string(),
        comm: z.string(),
        serial_prefix: z.string(),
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
  const multiLoadInForm = useWatch({ control: form.control, name: 'multi_load' });
  // 목록 셋(종류 · 구동방식 · 배터리 · 통신)은 서버 카탈로그가 든다 — 클라에 사본을 두지 않는다.
  const catalog = useRobotCatalog();
  const globalPrefix = useBatchPrefix('robot');
  const driveOptions = drivesFor(catalog, kindInForm);
  const driveInForm = useWatch({ control: form.control, name: 'drive' });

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
        drive: data?.drive ?? '',
        multi_load: data?.multi_load ?? false,
        capabilities: asStringArray(data?.capabilities),
        width_mm: str(data?.width_mm),
        depth_mm: str(data?.depth_mm),
        height_mm: str(data?.height_mm),
        max_payload_kg: str(data?.max_payload_kg),
        reach_mm: str(data?.reach_mm),
        turning_radius_mm: str(data?.turning_radius_mm),
        battery: data?.battery ?? '',
        runtime_min: str(data?.runtime_min),
        charge_time_min: str(data?.charge_time_min),
        comm: data?.comm ?? '',
        serial_prefix: data?.serial_prefix ?? '',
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

  // 목록은 **고르기 위한 정보**만 싣는다(시안 좌측 452 px): 이름(+ 종류 보조 줄) · 능력 · 인스턴스 수.
  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'name',
        headerName: t('robots.columns.name'),
        flex: 1,
        minWidth: 130,
        // 종류 줄은 보조 표시다 — 셀의 접근 이름은 이름 그대로(행 식별자 · e2e `rowByName`), 종류는 상세 머리가 읽는다.
        renderCell: (params) => (
          <Stack sx={{ minWidth: 0 }}>
            <Typography variant="body2" noWrap>
              {params.value}
            </Typography>
            <Typography variant="caption" color="text.secondary" noWrap aria-hidden>
              {t(`robots.kind.${robotKindOf(params.row.robot_kind)}`)}
            </Typography>
          </Stack>
        ),
      },
      {
        field: 'capabilities',
        headerName: t('robots.columns.capabilities'),
        flex: 1,
        minWidth: 120,
        sortable: false,
        renderCell: (params) => {
          const caps = asStringArray(params.value);
          if (caps.length === 0) return <Typography variant="caption" color="probe.textFaint">—</Typography>;
          return (
            <Stack direction="row" spacing={0.5} sx={{ flexWrap: 'nowrap', overflow: 'hidden' }}>
              {caps.slice(0, 2).map((c) => (
                <Chip key={c} label={c} />
              ))}
              {caps.length > 2 && (
                <Chip label={`+${caps.length - 2}`} variant="outlined" />
              )}
            </Stack>
          );
        },
      },
      {
        field: 'instance_count',
        headerName: t('robots.columns.instanceCount'),
        width: 76,
        align: 'right',
        headerAlign: 'right',
      },
    ],
    [t],
  );

  const bodyOf = (values: ModelFormValues): UpsertRobotModel => {
    const fixed = isFixedKind(values.robot_kind);
    return {
      name: values.name,
      manufacturer_id: values.manufacturer_id,
      robot_kind: values.robot_kind,
      // 구동방식은 종류의 허용 집합 안에서만 — 종류를 바꿔 목록 밖이 되면 버린다(고정 = 없음).
      drive: drivesFor(catalog, values.robot_kind).includes(values.drive) ? values.drive : null,
      multi_load: values.multi_load,
      capabilities: mergeCapabilities(originalCapabilities, values.capabilities),
      capability_params: values.capabilityParamsJson.trim()
        ? (JSON.parse(values.capabilityParamsJson) as Record<string, unknown>)
        : {},
      width_mm: optionalInt(values.width_mm),
      depth_mm: optionalInt(values.depth_mm),
      height_mm: optionalInt(values.height_mm),
      max_payload_kg: values.max_payload_kg.trim() ? Number(values.max_payload_kg) : null,
      // 반경은 고정 계열의 모델 속성이다 — 이동 계열로 바꾸면 값도 함께 버린다.
      reach_mm: fixed ? optionalInt(values.reach_mm) : null,
      // 회전 반경은 조향식만의 속성이다 — 제자리 회전 구동으로 바꾸면 값도 버린다.
      turning_radius_mm: values.drive === 'steering' ? optionalInt(values.turning_radius_mm) : null,
      battery: values.battery.trim() || null,
      runtime_min: optionalInt(values.runtime_min),
      charge_time_min: optionalInt(values.charge_time_min),
      comm: values.comm.trim() || null,
      serial_prefix: values.serial_prefix.trim() || null,
      // 다중 적재가 꺼지면 자리는 1 — 셀 배열은 1×1×1 로 보낸다(3차 A 4.1).
      payload_slots: serializeCellArray(
        values.multi_load ? values.payload_slots : fromDims(1, 1, 1),
      ) as unknown as UpsertRobotModel['payload_slots'],
    };
  };
  // ── 카드 안 편집 — 초안은 같은 `form`, 「저장」이 PUT(운반물 카드와 같은 낙관적 잠금) ──
  const [editingFor, setEditingFor] = useState<string | null>(null);
  // 추가 = 필수 셋만(R10) — 만든 행을 골라 카드를 편집으로 연다. 실패 토스트는 useCrudResource 몫.
  const onSubmit = form.handleSubmit(async (values) => {
    try {
      const row = await crud.create(bodyOf(values));
      edit.closeDialog();
      selectModel(row.id);
      resetForm(row);
      setEditingFor(row.id);
    } catch {
      // 다이얼로그는 유지한다.
    }
  });
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selectedModel && editingFor === selectedModel.id;
  const startEdit = () => {
    if (!selectedModel || !canWrite) return;
    resetForm(selectedModel);
    setEditingFor(selectedModel.id);
  };
  const saveInline = form.handleSubmit(async (values) => {
    if (!selectedModel) return;
    setInlineSaving(true);
    try {
      const { data, etag } = await crud.getForEdit(selectedModel.id);
      if (data.updated_at !== selectedModel.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      await crud.update(selectedModel.id, bodyOf(values), etag);
      setEditingFor(null);
    } catch (error) {
      if (error instanceof ApiError && error.status === 412) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
      }
    } finally {
      setInlineSaving(false);
    }
  });

  // 추가 다이얼로그 = 필수 셋(R10) · 카드 안 편집 = 전부(규칙 13 · TASK-189 A7) — 모델은 칸이 많고
  // 셀 배열 · JSON · 능력 칩처럼 격자 칸에 맞지 않는 입력이라, 편집 중에는 카드 본문이 이 폼이 된다.
  const requiredFields = (
    <>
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
            >
              {ROBOT_KINDS.map((kind) => (
                <MenuItem key={kind} value={kind}>
                  {t(`robots.kind.${kind}`)}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
    </>
  );
  const detailFields = (
    <>
        <Box>
          <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
            {t('robots.form.slots')}
          </Typography>
          {/* 다중 적재 = 자기 줄(라벨 왼쪽 · 스위치 오른쪽) — 켜질 때만 셀 배열이 선다(3차 A 4.1). */}
          <Controller
              name="multi_load"
              control={form.control}
              render={({ field }) => (
                <FormControlLabel
                  control={
                    <Switch
                      checked={field.value}
                      onChange={(e) => {
                        field.onChange(e.target.checked);
                        // 켜는 순간 자리가 둘 미만(빈 배열 · 단일 적재의 1×1)이면 1×2 로 시작한다 — 「다중」의 최소 꼴.
                        if (e.target.checked && summarizeCellArray(form.getValues('payload_slots')).count < 2) {
                          form.setValue('payload_slots', fromDims(1, 2, 1));
                        }
                      }}
                    />
                  }
                  label={t('robots.form.multiLoad')}
                />
              )}
            />
          {multiLoadInForm ? (
            <Controller
              name="payload_slots"
              control={form.control}
              render={({ field }) => <CellArrayField value={field.value} onChange={field.onChange} />}
            />
          ) : (
            <Typography variant="caption" color="text.secondary">
              {t('robots.form.singleLoad')}
            </Typography>
          )}
        </Box>
        {/* 구동방식 = 종류별 허용 집합(D2) — 고정 계열은 잠기고 사유는 툴팁(규칙 18). */}
        <Controller
          name="drive"
          control={form.control}
          render={({ field }) => (
            <Tooltip title={driveOptions.length === 0 ? t('robots.form.driveLocked') : ''} describeChild>
              <Box component="span" sx={{ display: 'block' }}>
                <TextField
                  {...field}
                  select
                  fullWidth
                  label={t('robots.form.drive')}
                  value={driveOptions.includes(field.value) ? field.value : ''}
                  disabled={driveOptions.length === 0}
                  inputProps={{ 'data-testid': 'robot-drive' }}
                >
                  <MenuItem value="">
                    <em>{t('robots.form.driveNone')}</em>
                  </MenuItem>
                  {driveOptions.map((drive) => (
                    <MenuItem key={drive} value={drive}>
                      {t(`robots.drive.${drive}`, drive)}
                    </MenuItem>
                  ))}
                </TextField>
              </Box>
            </Tooltip>
          )}
        />
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="max_payload_kg"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.maxPayloadKg'), { input: { inputMode: 'decimal' } })}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          {driveInForm === 'steering' && (
          <Controller
            name="turning_radius_mm"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.turningRadiusMm'), { input: { inputMode: 'numeric' } })}
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          )}
          {isFixedKind(kindInForm) && (
          <Controller
            name="reach_mm"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.reachMm'), { input: { inputMode: 'numeric' } })}
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          )}
        </Box>
        <Box sx={{ display: 'flex', gap: 1 }}>
          {DIM_FIELDS.map((name) => (
            <Controller
              key={name}
              name={name}
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  {...withUnit(t(`robots.form.${name}`), { input: { inputMode: 'numeric' } })}
                  fullWidth
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                />
              )}
            />
          ))}
        </Box>
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="battery"
            control={form.control}
            render={({ field }) => (
              <PickOrTypeField
                label={t('robots.form.battery')}
                value={field.value}
                onChange={field.onChange}
                options={catalog.batteries}
                placeholder={t('robots.form.batteryPlaceholder')}
                testId="robot-battery"
              />
            )}
          />
          <Controller
            name="comm"
            control={form.control}
            render={({ field }) => (
              <PickOrTypeField
                label={t('robots.form.comm')}
                value={field.value}
                onChange={field.onChange}
                options={catalog.comms}
                placeholder={t('robots.form.commPlaceholder')}
                testId="robot-comm"
              />
            )}
          />
        </Box>
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="runtime_min"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.runtimeMin'), { input: { inputMode: 'numeric' } })}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          <Controller
            name="charge_time_min"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                {...withUnit(t('robots.form.chargeTimeMin'), { input: { inputMode: 'numeric' } })}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
        </Box>
        <Controller
          name="serial_prefix"
          control={form.control}
          render={({ field }) => (
            // 접두어 = 모델 > 전역 설정(D6 · 규칙 27) — 비우면 설정값이 일괄 추가를 채운다.
            <TextField
              {...field}
              label={t('robots.form.serialPrefix')}
              placeholder={globalPrefix ?? ''}
              helperText={t('robots.form.serialPrefixHelp', { prefix: globalPrefix ?? '' })}
              slotProps={{ input: { autoComplete: 'off' } }}
            />
          )}
        />
        {/* 능력 칩 · 능력 세부값은 가장 늘어날 항목 — 폼 마지막에 넓게(3차 A 4.3 · 규칙 28). */}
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
                  <Chip label={option} {...getTagProps({ index })} key={option} />
                ))
              }
              renderInput={(params) => (
                <TextField {...params} label={t('robots.form.capabilities')} />
              )}
            />
          )}
        />
        <Controller
          name="capabilityParamsJson"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('robots.form.capabilityParams')}
              multiline
              minRows={2}
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              slotProps={{ input: { sx: { fontFamily: MONO_FONT, fontSize: fs.body } } }}
            />
          )}
        />
    </>
  );

  const selectedSlots = useMemo(
    () => (selectedModel ? parseCellArray(selectedModel.payload_slots) : EMPTY_CELL_ARRAY),
    [selectedModel],
  );

  return (
    <Box sx={{ px: 3.5, py: 2, height: '100%', boxSizing: 'border-box' }}>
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
              <>
                <SearchField placeholder={t('robots.filterPlaceholder')} onChange={onNameFilterChange} />
                <ManufacturerFilter
                  organizations={orgs.organizations}
                  value={crud.query.filters.manufacturer_id ?? ''}
                  onChange={(value) => crud.patchFilter('manufacturer_id', value)}
                />
                <FilterSelect
                  label={t('robots.columns.kind')}
                  value={crud.query.filters.robot_kind ?? ''}
                  onChange={(value) => crud.patchFilter('robot_kind', value)}
                >
                  <MenuItem value="">{t('robots.kind.all')}</MenuItem>
                  {ROBOT_KINDS.map((kind) => (
                    <MenuItem key={kind} value={kind}>
                      {t(`robots.kind.${kind}`)}
                    </MenuItem>
                  ))}
                </FilterSelect>
              </>
            }
            onAdd={canWrite ? edit.openCreate : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            deleteBlockedReason={(row) =>
              row.is_system
                ? t('common.deleteBlocked.system')
                : row.instance_count > 0
                  ? t('common.deleteBlocked.instances', { count: row.instance_count })
                  : row.solution_count > 0
                    ? t('common.deleteBlocked.solutions', { count: row.solution_count })
                    : null
            }
          />
        }
        detail={
          selectedModel ? (
            <MasterDetailShell
              title={selectedModel.name}
              titleAdornment={
                <Chip variant="outlined" label={t(`robots.kind.${robotKindOf(selectedModel.robot_kind)}`)} />
              }
              onEdit={canWrite ? startEdit : undefined}
              editing={editing}
              footer={
                editing ? (
                  <EditToggleBar
                    onCancel={() => setEditingFor(null)}
                    onSave={() => void saveInline()}
                    saving={inlineSaving}
                  />
                ) : undefined
              }
              // 편집 중에는 아래 폼이 같은 값을 든다 — 읽기 격자를 두 번 보이지 않는다.
              attributes={editing ? undefined : [
                {
                  label: t('organizations.field.manufacturerLabel'),
                  value: orgLabel(selectedModel.manufacturer_id),
                },
                {
                  label: t('robots.detail.drive'),
                  value: selectedModel.drive ? t(`robots.drive.${selectedModel.drive}`, selectedModel.drive) : null,
                },
                { label: t('robots.detail.dims'), value: fmtDim(selectedModel) },
                {
                  label: t('robots.detail.maxPayload'),
                  value: selectedModel.max_payload_kg == null ? null : `${selectedModel.max_payload_kg} kg`,
                },
                { label: t('robots.detail.battery'), value: selectedModel.battery },
                {
                  label: t('robots.detail.batteryCycle'),
                  value:
                    selectedModel.runtime_min == null && selectedModel.charge_time_min == null
                      ? null
                      : t('robots.detail.batteryCycleValue', {
                          runtime: selectedModel.runtime_min ?? '–',
                          charge: selectedModel.charge_time_min ?? '–',
                        }),
                },
                { label: t('robots.detail.comm'), value: selectedModel.comm },
                {
                  // 접두어 = 모델 > 전역 설정(D6). 비었으면 전역값을 그렇게 말한다.
                  label: t('robots.detail.serialPrefix'),
                  value: selectedModel.serial_prefix ?? t('robots.detail.prefixGlobal', { prefix: globalPrefix ?? '' }),
                },
                ...(isFixedKind(robotKindOf(selectedModel.robot_kind))
                  ? [
                      {
                        label: t('robots.detail.reach'),
                        value: selectedModel.reach_mm == null ? null : `${selectedModel.reach_mm} mm`,
                      },
                    ]
                  : []),
                ...(selectedModel.drive === 'steering'
                  ? [
                      {
                        label: t('robots.detail.turningRadius'),
                        value:
                          selectedModel.turning_radius_mm == null ? null : `${selectedModel.turning_radius_mm} mm`,
                      },
                    ]
                  : []),
                {
                  // 능력은 데이터라 회색 칩이다(primary = 주 액션 · 고른 것 — 규칙 39). 없으면 격자의 「—」.
                  label: t('robots.columns.capabilities'),
                  value:
                    asStringArray(selectedModel.capabilities).length > 0 ? (
                      <Stack direction="row" sx={{ flexWrap: 'wrap', gap: 0.5 }}>
                        {asStringArray(selectedModel.capabilities).map((c) => (
                          <Chip key={c} label={c} />
                        ))}
                      </Stack>
                    ) : null,
                },
                {
                  label: t('robots.columns.createdAt'),
                  value: formatDate(selectedModel.created_at),
                },
                {
                  label: t('robots.detail.updatedAt'),
                  value: formatDate(selectedModel.updated_at),
                },
              ]}
              extra={
                editing ? undefined : (
                  <Box>
                    <Typography variant="subtitle2" sx={{ mb: 0.5 }}>
                      {t('robots.detail.slots')}
                    </Typography>
                    {summarizeCellArray(selectedSlots).count > 0 ? (
                      <CellArrayField key={selectedModel.id} value={selectedSlots} readOnly />
                    ) : (
                      <Typography variant="caption" color="probe.textFaint">
                        {t('robots.detail.noSlots')}
                      </Typography>
                    )}
                  </Box>
                )
              }
            >
              {editing ? (
                // 편집 폼은 읽기 격자와 같은 왼쪽 선에서 최대 560 — 카드 전폭 1열은 칸이 너무 길다(D7).
                <Stack spacing={2} sx={{ maxWidth: 560 }}>
                  {requiredFields}
                  {detailFields}
                </Stack>
              ) : (
                <RobotInstancePanel key={selectedModel.id} model={selectedModel} canWrite={canWrite} />
              )}
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('robots.form.createTitle')}
        editTitle={t('robots.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
        narrow
      >
        {requiredFields}
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
