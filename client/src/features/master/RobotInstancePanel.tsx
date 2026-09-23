import { useCallback, useMemo, useState } from 'react';
import { type Control, Controller, useForm, useFormState, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Autocomplete, Box, Chip, FormHelperText, MenuItem, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import { Link as RouterLink } from 'react-router-dom';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import BatchCreateDialog from '../../components/master/BatchCreateDialog';
import InstanceRuntimeLink from '../../components/master/InstanceRuntimeLink';
import TypeSwapDialog, { type SwapOption } from '../../components/master/TypeSwapDialog';
import { parseCellArray, summarizeCellArray } from '../../components/master/cellArray';
import { Dns, SwapHoriz } from '../../components/icons';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { asStringArray, mergeCapabilities } from './capabilityList';
import { normalizeChips } from '../../components/chips';
import { apiClient } from '../../api/client';
import { type Paged, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizationLabel, useOrganizations } from './useOrganizations';
import { useBatchPrefix } from '../settings/useSettings';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import { isFixedKind, robotKindOf } from './robotKind';
import { withUnit } from '../../components/master/withUnit';
import { fs } from '../../theme/tokens';
import { actionColumnWidth, fitColumns, useElementWidth } from './useElementWidth';

type RobotModel = components['schemas']['RobotModel'];
type RobotInstance = components['schemas']['RobotInstance'];
type UpsertRobotInstance = components['schemas']['UpsertRobotInstance'];

interface InstanceFormValues {
  serial_number: string;
  /** 능력 오버라이드 — 비우면 모델 능력을 상속(서버에 null 저장). */
  capabilities_override: string[];
  /** 초기(이동) 또는 설치(고정) 위치 — 셋 다 비우면 미지정(null). 문자열로 받아 제출 시 숫자화. */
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

/** 모델 접두어가 있으면 그것, 없으면 전역 설정값(아직 안 왔으면 undefined). */
function selectedPrefix(modelPrefix: string | null | undefined, globalPrefix: string | undefined): string | undefined {
  const own = modelPrefix?.trim();
  return own ? own : globalPrefix;
}

/** 위치 필드 3종 — 이동 · 고정 계열이 같은 칸이다(절 제목이 「초기 위치」 · 「설치 위치」를 가른다). */
const POSE_FIELDS = [
  { name: 'seed_x', label: 'robots.instances.form.seedX' },
  { name: 'seed_y', label: 'robots.instances.form.seedY' },
  { name: 'seed_theta', label: 'robots.instances.form.seedTheta' },
] as const;

/** 좁은 카드에서 먼저 빠지는 열 — 능력 · 초기 위치 · 조직 순(#212 리뷰 R6). */
const NARROW_DROP = ['capabilities_override', 'seed_pose', 'organization_id'];

interface Placement {
  solution_id: string;
  solution_name: string;
  lifecycle: string;
}
interface InstalledSoftware {
  package_name: string;
  version: string;
  state: string;
}

/**
 * 편집 다이얼로그의 노드 콤보(🧭 6차 4 · 5) — 개체가 놓인 솔루션(`placements`)의 오버레이 노드를
 * 「번호 · 이름 (x, y)」로 보이고, 고르면 x · y 칸을 그 값으로 채운다. θ 는 손 값 그대로다.
 * 여럿에 놓였으면 솔루션부터 고르고, x · y 를 손으로 고치면 「직접 입력」으로 돌아간다.
 * 추가 다이얼로그에는 서지 않는다 — 새 개체는 아직 어느 솔루션에도 없어 목록의 원천이 없다.
 */
function SeedNodePicker({
  placements,
  control,
  onPick,
}: {
  placements: Placement[];
  control: Control<InstanceFormValues>;
  onPick: (x: number, y: number) => void;
}) {
  const { t } = useTranslation('solution');
  const [solutionId, setSolutionId] = useState(placements[0]?.solution_id);
  const { doc } = useOverlayDocument(solutionId);
  const [x, y] = useWatch({ control, name: ['seed_x', 'seed_y'] });
  const current = doc.nodes.find((n) => String(n.position.x) === x && String(n.position.y) === y)?.id ?? '';
  return (
    <Box sx={{ display: 'flex', gap: 1, mb: 1 }}>
      {placements.length > 1 && (
        <TextField
          select
          label={t('robots.instances.form.nodeSolution')}
          value={solutionId ?? ''}
          onChange={(e) => setSolutionId(e.target.value)}
          sx={{ minWidth: 160 }}
        >
          {placements.map((p) => (
            <MenuItem key={p.solution_id} value={p.solution_id}>
              {p.solution_name}
            </MenuItem>
          ))}
        </TextField>
      )}
      <TextField
        select
        label={t('robots.instances.form.node')}
        value={current}
        onChange={(e) => {
          const node = doc.nodes.find((n) => n.id === e.target.value);
          if (node) onPick(node.position.x, node.position.y);
        }}
        sx={{ minWidth: 240 }}
      >
        <MenuItem value="">{t('robots.instances.form.nodeManual')}</MenuItem>
        {doc.nodes.map((n) => (
          <MenuItem key={n.id} value={n.id}>
            {n.label ? `${n.id} · ${n.label}` : n.id} ({n.position.x}, {n.position.y})
          </MenuItem>
        ))}
      </TextField>
    </Box>
  );
}

/** 위치 세 칸 아래 한 줄 — 오류가 있으면 첫 오류, 없으면 「비워 두면 미지정」. */
function PoseHelpLine({ control }: { control: Control<InstanceFormValues> }) {
  const { t } = useTranslation('solution');
  const { errors } = useFormState({ control, name: ['seed_x', 'seed_y', 'seed_theta'] });
  const message = errors.seed_x?.message ?? errors.seed_y?.message ?? errors.seed_theta?.message;
  return (
    <FormHelperText error={!!message} sx={{ mx: 0 }}>
      {message ?? t('robots.instances.form.seedHelp')}
    </FormHelperText>
  );
}

function placementsOf(row: RobotInstance): Placement[] {
  return Array.isArray(row.placements)
    ? (row.placements as unknown[]).filter(
        (p): p is Placement => typeof p === 'object' && p !== null && typeof (p as Placement).solution_id === 'string',
      )
    : [];
}
function softwareOf(row: RobotInstance): InstalledSoftware[] {
  return Array.isArray(row.software)
    ? (row.software as unknown[]).filter(
        (s): s is InstalledSoftware =>
          typeof s === 'object' && s !== null && typeof (s as InstalledSoftware).package_name === 'string',
      )
    : [];
}

/**
 * 로봇 인스턴스(실물 유닛) 하위 목록 — 선택된 모델에 속한 인스턴스만 보인다
 * (`model_id` 필터). Pattern B 의 인스턴스 tier (design_decisions §10.2/§10.5).
 *
 * 부모(RobotsView)가 `key={model.id}` 로 렌더하므로 모델을 바꾸면 이 패널이
 * 재마운트되고 `useCrudResource` 의 초기 필터가 새 model_id 로 고정된다.
 *
 * 디자인 A(#188~#189): 개체 추가 = **일괄 다이얼로그**(접두어 기본값은 전역 설정) ·
 * 시리얼 칸 아래 줄 = 설치된 소프트웨어 버전(읽기 전용) · 「배치 솔루션」 = 배정된
 * 솔루션 링크 · 「소프트웨어에서 관리」 = 아이콘 버튼. 실측·측위 상태는 여전히
 * 운영(관제) 소관(§11.3 — 런타임 값 복제 금지).
 */
export default function RobotInstancePanel({
  model,
  canWrite,
}: {
  model: RobotModel;
  canWrite: boolean;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const crud = useCrudResource<RobotInstance, UpsertRobotInstance>('robot-instances', {
    filters: { model_id: model.id },
  });
  const grid = useCrudGridModels(crud);
  const [boxRef, boxWidth] = useElementWidth();
  const fixed = isFixedKind(robotKindOf(model.robot_kind));
  const [batchOpen, setBatchOpen] = useState(false);
  // 접두어 프리필 순서 = 모델 > 전역 설정(D6 · TASK-180 S10).
  const globalPrefix = useBatchPrefix('robot');
  const defaultPrefix = selectedPrefix(model.serial_prefix, globalPrefix);

  // 「모델 교체」(ADR-069 · TASK-180 S8) — 후보 = 같은 종류의 다른 모델. 범용은 이 개체가
  // 아직 범용 위에 있을 때만 후보다(실물 → 범용은 서버도 409). 열 때 한 번 읽는다.
  const [swapFor, setSwapFor] = useState<RobotInstance | null>(null);
  const [swapOptions, setSwapOptions] = useState<SwapOption[]>([]);
  const [swapBusy, setSwapBusy] = useState(false);
  const openSwap = useCallback(
    async (row: RobotInstance) => {
      setSwapFor(row);
      setSwapOptions([]);
      try {
        const page = await apiClient.get<Paged<RobotModel>>(
          `/robot-models?filter[robot_kind]=${encodeURIComponent(model.robot_kind)}&page_size=100&sort=name:asc`,
        );
        setSwapOptions(
          page.items
            .filter((m) => m.id !== model.id && (!m.is_system || model.is_system))
            .map((m) => {
              const slots = summarizeCellArray(parseCellArray(m.payload_slots));
              return {
                id: m.id,
                name: m.name,
                generic: m.is_system,
                meta: [
                  m.drive ? t(`robots.drive.${m.drive}`, { defaultValue: m.drive }) : null,
                  slots.count > 0 ? t('robots.instances.swap.slots', { count: slots.count }) : null,
                  m.max_payload_kg != null ? `${m.max_payload_kg} kg` : null,
                ]
                  .filter(Boolean)
                  .join(' · '),
              };
            }),
        );
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      }
    },
    [model, t, tc, dispatch],
  );
  const applySwap = useCallback(
    async (modelId: string) => {
      if (!swapFor) return;
      setSwapBusy(true);
      try {
        await apiClient.put<RobotInstance>(`/robot-instances/${swapFor.id}/model`, { model_id: modelId });
        const target = swapOptions.find((o) => o.id === modelId)?.name ?? modelId;
        dispatch(
          notificationEnqueued(t('robots.instances.swap.done', { serial: swapFor.serial_number, model: target }), 'success'),
        );
        setSwapFor(null);
        // 이 패널은 현재 모델의 개체만 보인다 — 교체된 개체는 새 모델의 목록으로 옮겨 간다.
        crud.refresh();
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      } finally {
        setSwapBusy(false);
      }
    },
    [swapFor, swapOptions, crud, dispatch, t, tc],
  );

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
  const orgLabel = useOrganizationLabel(orgs.byId);
  // 편집 중인 개체가 놓인 솔루션들 — 노드 콤보의 원천(추가 중이면 빈 배열).
  const editingRow = edit.editing ? crud.items.find((r) => r.id === edit.editing?.id) : undefined;
  const editingPlacements = editingRow ? placementsOf(editingRow) : [];

  const columns: GridColDef[] = useMemo(
    () => [
      {
        field: 'serial_number',
        headerName: t('robots.instances.columns.serial'),
        flex: 1,
        minWidth: 140,
        renderCell: (params) => {
          const software = softwareOf(params.row as RobotInstance);
          return (
            <Stack sx={{ minWidth: 0, justifyContent: 'center', height: '100%' }}>
              <Typography variant="body2" noWrap>
                {String(params.value)}
              </Typography>
              {/* 보조 줄은 셀의 접근명에서 뺀다 — 행을 시리얼로 찾는 코드(e2e `rowByName`)와
                  낭독기가 「시리얼」 하나로 셀을 부르게. 뜻은 아래 글자가 그대로 진다. */}
              <Typography
                variant="caption"
                color={software.length ? 'text.secondary' : 'probe.textFaint'}
                noWrap
                aria-hidden
              >
                {software.length
                  ? software.map((s) => `${s.package_name} ${s.version}`).join(' · ')
                  : t('robots.instances.noSoftware')}
              </Typography>
            </Stack>
          );
        },
      },
      {
        field: 'capabilities_override',
        headerName: t('robots.instances.columns.override'),
        width: 96,
        sortable: false,
        renderCell: (params) => {
          const overrides = asStringArray(params.value);
          return overrides.length > 0 ? (
            <Chip label={t('robots.instances.overridden', { count: overrides.length })} color="warning" variant="outlined" />
          ) : (
            <Typography variant="caption" color="probe.textFaint">
              {t('robots.instances.inherited')}
            </Typography>
          );
        },
      },
      {
        // 영속 시드 pose(§11.3) — 등록 정보이지 런타임 위치가 아니다. 고정 계열은
        // 같은 값이 「설치 위치」다.
        field: 'seed_pose',
        headerName: fixed ? t('robots.instances.columns.installPose') : t('robots.instances.columns.seedPose'),
        width: 112,
        sortable: false,
        renderCell: (params) => {
          const pose = asSeedPose(params.value);
          return pose ? (
            <Chip
              label={`(${pose.x.toFixed(1)}, ${pose.y.toFixed(1)})`}
              sx={{ height: 22, fontSize: fs.tag }}
            />
          ) : (
            <Chip
              variant="outlined"
              label={t('robots.instances.seedUnset')}
              sx={{ height: 22, fontSize: fs.tag, color: 'probe.textFaint', borderStyle: 'dashed' }}
            />
          );
        },
      },
      {
        field: 'organization_id',
        headerName: t('robots.instances.columns.organization'),
        flex: 1,
        minWidth: 100,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
      {
        // 「배치 솔루션」(디자인 A) — 배정 행이 이 개체를 지목한 솔루션(뷰 0050).
        field: 'placements',
        headerName: t('robots.instances.columns.placement'),
        flex: 1,
        minWidth: 100,
        sortable: false,
        renderCell: (params) => {
          const placements = placementsOf(params.row as RobotInstance);
          if (placements.length === 0) {
            return (
              <Typography variant="caption" color="probe.textFaint">
                {t('robots.instances.unplaced')}
              </Typography>
            );
          }
          const first = placements[0];
          return (
            <Stack sx={{ minWidth: 0, justifyContent: 'center', height: '100%' }}>
              <Typography
                variant="body2"
                noWrap
                component={RouterLink}
                to={`/solutions/${first.solution_id}`}
                sx={{ color: 'primary.main', textDecoration: 'none' }}
              >
                {first.solution_name}
              </Typography>
              <Typography variant="caption" color="text.secondary" noWrap>
                {t(`solutions.lifecycle.${first.lifecycle}`, first.lifecycle)}
                {placements.length > 1
                  ? ` · ${t('robots.instances.morePlacements', { count: placements.length - 1 })}`
                  : ''}
              </Typography>
            </Stack>
          );
        },
      },
      {
        // §11.2: 헤더 = "운영"(≠"상태"). 실시간 상태는 복제하지 않고 링크만.
        field: '_runtime',
        headerName: t('robots.instances.columns.runtime'),
        width: 72,
        sortable: false,
        filterable: false,
        renderCell: (params) => (
          <InstanceRuntimeLink to={`/fleet?robot=${encodeURIComponent(String(params.row.serial_number))}`} />
        ),
      },
    ],
    [t, fixed, orgLabel],
  );
  // 행 액션 = 교체 · 소프트웨어 · 편집 · 삭제(쓰기 권한) 또는 소프트웨어 하나.
  const visibleColumns = useMemo(
    () => fitColumns(columns, boxWidth - 2, NARROW_DROP, actionColumnWidth(canWrite ? 4 : 1)),
    [columns, boxWidth, canWrite],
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
    <Box ref={boxRef}>
      <CrudTable
        header={
          <Stack direction="row" alignItems="center" spacing={1}>
            <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
              {t('robots.instances.title')}
            </Typography>
            <Chip label={crud.total} color="primary" variant="outlined" />
          </Stack>
        }
        columns={visibleColumns}
        rows={crud.items}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onAdd={canWrite ? () => setBatchOpen(true) : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
        // 행 액션 = 교체 · 소프트웨어 · 편집 · 삭제(시안 순서). 교체는 보조 액션이라 회색이다(규칙 39).
        rowActionCount={canWrite ? 2 : 1}
        rowActions={(row) => (
          <>
            {canWrite && (
              // 「모델 교체」 = `swap`(icon-map §15) — 뜻은 툴팁 글자가 든다.
              <RowIconButton
                title={t('robots.instances.swap.action')}
                tooltip={`${t('robots.instances.swap.action')} — ${t('robots.instances.swap.tip')}`}
                onClick={(e) => {
                  e.stopPropagation();
                  void openSwap(row);
                }}
              >
                <SwapHoriz />
              </RowIconButton>
            )}
            {/* 「소프트웨어에서 관리」(icon-map §10 `server`). 소프트웨어 화면은 탭 · 좁힘을 URL 에 두지 않아
                화면 진입까지만 잇는다 — 인스턴스 탭 딥링크는 그 결정을 바꿀 때 함께. */}
            <RowIconButton component={RouterLink} to="/master/sw-packages" title={t('robots.instances.softwareLink')}>
              <Dns />
            </RowIconButton>
          </>
        )}
      />

      <BatchCreateDialog
        // 설정이 늦게 오면 접두어 기본값이 첫 렌더에 없다 — 값이 바뀌면 다시 세운다.
        key={defaultPrefix ?? ''}
        open={batchOpen}
        onClose={() => setBatchOpen(false)}
        onCreated={() => crud.refresh()}
        resource="robot-instances"
        ownerKey="model_id"
        ownerId={model.id}
        ownerName={model.name}
        defaultPrefix={defaultPrefix}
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
              helperText={fieldState.error?.message}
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
                  <Chip label={option} {...getTagProps({ index })} key={option} />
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
        <Box>
          <Typography variant="caption" color="text.secondary" sx={{ display: 'block', mb: 0.5 }}>
            {fixed ? t('robots.instances.form.installPoseTitle') : t('robots.instances.form.seedPoseTitle')}
            {fixed && model.reach_mm != null ? ` · ${t('robots.instances.form.reachNote', { reach: model.reach_mm })}` : ''}
          </Typography>
          {editingPlacements.length > 0 && (
            <SeedNodePicker
              key={editingRow?.id}
              placements={editingPlacements}
              control={form.control}
              onPick={(x, y) => {
                form.setValue('seed_x', String(x), { shouldDirty: true, shouldValidate: true });
                form.setValue('seed_y', String(y), { shouldDirty: true, shouldValidate: true });
              }}
            />
          )}
          <Box sx={{ display: 'flex', gap: 1 }}>
            {POSE_FIELDS.map(({ name, label }) => (
              <Controller
                key={name}
                name={name}
                control={form.control}
                render={({ field, fieldState }) => (
                  <TextField
                    {...field}
                    {...withUnit(t(label), { input: { inputMode: 'decimal' } })}
                    fullWidth
                    error={!!fieldState.error}
                  />
                )}
              />
            ))}
          </Box>
          {/* 세 칸의 도움말 · 오류는 칸 아래 한 줄 — 좁은 칸 안에서 꺾이지 않게(F19). */}
          <PoseHelpLine control={form.control} />
        </Box>
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} targetName={(row) => row.serial_number} />

      <TypeSwapDialog
        open={swapFor !== null}
        title={t('robots.instances.swap.title')}
        subtitle={t('robots.instances.swap.subtitle', { serial: swapFor?.serial_number ?? '' })}
        note={t('robots.instances.swap.note')}
        emptyText={t('robots.instances.swap.empty')}
        pickLabel={t('robots.instances.swap.pick')}
        applyLabel={t('robots.instances.swap.apply')}
        options={swapOptions}
        busy={swapBusy}
        onClose={() => setSwapFor(null)}
        onApply={(id) => void applySwap(id)}
      />
    </Box>
  );
}
