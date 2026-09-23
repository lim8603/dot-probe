import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Box, Chip, MenuItem, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import RowIconButton from '../../components/CrudTable/RowIconButton';
import { SwapHoriz } from '../../components/icons';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import BatchCreateDialog from '../../components/master/BatchCreateDialog';
import TypeSwapDialog, { type SwapOption } from '../../components/master/TypeSwapDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { apiClient } from '../../api/client';
import { type Paged, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizationLabel, useOrganizations } from './useOrganizations';
import { useBatchPrefix } from '../settings/useSettings';
import { handlingLabel } from './payloadMeta';
import { formatDate, formatDateTime } from '../../lib/dateFormat';
import { actionColumnWidth, fitColumns, useElementWidth } from './useElementWidth';

type Payload = components['schemas']['Payload'];
type PayloadInstance = components['schemas']['PayloadInstance'];
type UpsertPayloadInstance = components['schemas']['UpsertPayloadInstance'];

/** 등록 시점에 설정 가능한 개체 상태 — 런타임 전이(사용/소진)는 운영이 갱신한다. */
const STATES = ['Active', 'Quarantined', 'Retired'] as const;

/** `max_usage` 는 서버가 int32 — 소수/음수를 허용하는 설비 제원용 규칙과 다르다(058D 리뷰). */
const COUNT_RE = /^\d+$/;
const INT32_MAX = 2_147_483_647;

/** 좁은 카드에서 먼저 빠지는 열 — 상태 · 등록일 · 조직 순(#212 리뷰 R6). */
const NARROW_DROP = ['state', 'created_at', 'organization_id'];

interface InstanceFormValues {
  serial_number: string;
  state: string;
  max_usage: string;
  /** 조직 라벨 — **개체에만** 붙는다(모델은 벤더 카탈로그, ADR-030). */
  organization_id: string;
}

const EMPTY_FORM: InstanceFormValues = {
  serial_number: '',
  state: 'Active',
  max_usage: '',
  organization_id: '',
};

/**
 * 운반물 개체(인스턴스) 하위 목록 — 선택된 타입에 속한 개체만 보인다
 * (`payload_id` 필터). Pattern B 인스턴스 tier.
 *
 * 등록 시점 정보(시리얼·상태·최대 사용횟수)만 편집한다. 사용 이력(usage_count)·
 * 마지막 위치·마지막 로봇·마지막 추적 시각은 런타임 값이라 기준정보에서 복제하지
 * 않고 "운영" 딥링크로만 연결한다(§11.3).
 */
export default function PayloadInstancePanel({
  payload,
  canWrite,
}: {
  payload: Payload;
  canWrite: boolean;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const crud = useCrudResource<PayloadInstance, UpsertPayloadInstance>('payload-instances', {
    filters: { payload_id: payload.id },
  });
  const grid = useCrudGridModels(crud);
  const [boxRef, boxWidth] = useElementWidth();

  // 「타입 교체」(ADR-069 · TASK-180 S8) — 후보 = 개체를 추적하는 다른 타입. 범용은 이 개체가
  // 아직 범용 위에 있을 때만 후보다(실물 → 범용은 서버도 409). 열 때 한 번 읽는다.
  const [swapFor, setSwapFor] = useState<PayloadInstance | null>(null);
  const [swapOptions, setSwapOptions] = useState<SwapOption[]>([]);
  const [swapBusy, setSwapBusy] = useState(false);
  const openSwap = useCallback(
    async (row: PayloadInstance) => {
      setSwapFor(row);
      setSwapOptions([]);
      try {
        const page = await apiClient.get<Paged<Payload>>(
          '/payloads?filter[instance_tracking]=true&page_size=100&sort=name:asc',
        );
        setSwapOptions(
          page.items
            .filter((p) => p.id !== payload.id && (!p.is_system || payload.is_system))
            .map((p) => ({
              id: p.id,
              name: p.name,
              generic: p.is_system,
              meta: [
                p.length_mm != null && p.width_mm != null && p.height_mm != null
                  ? `${p.width_mm} × ${p.length_mm} × ${p.height_mm} mm`
                  : null,
                p.weight_kg != null ? `${p.weight_kg} kg` : null,
                handlingLabel(t, p.handling),
              ]
                .filter(Boolean)
                .join(' · '),
            })),
        );
      } catch (error) {
        const detail = error instanceof Error ? error.message : String(error);
        dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
      }
    },
    [payload, dispatch, tc, t],
  );
  const applySwap = useCallback(
    async (payloadId: string) => {
      if (!swapFor) return;
      setSwapBusy(true);
      try {
        await apiClient.put<PayloadInstance>(`/payload-instances/${swapFor.id}/type`, { payload_id: payloadId });
        const target = swapOptions.find((o) => o.id === payloadId)?.name ?? payloadId;
        dispatch(
          notificationEnqueued(t('payloads.instances.swap.done', { serial: swapFor.serial_number, type: target }), 'success'),
        );
        setSwapFor(null);
        // 이 패널은 현재 타입의 개체만 보인다 — 교체된 개체는 새 타입의 목록으로 옮겨 간다.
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

  // 폼이 편집하지 않는 런타임 필드는 저장 시 원본을 보존한다.
  const [originalRuntime, setOriginalRuntime] = useState<Pick<
    PayloadInstance,
    'usage_count' | 'last_known_zone_id' | 'last_robot_id' | 'last_tracked_at'
  > | null>(null);

  const formSchema = useMemo(
    () =>
      z
        .object({
          serial_number: z.string().trim().min(1, t('payloads.instances.validation.serialRequired')),
          state: z.string(),
          max_usage: z.string(),
          organization_id: z.string(),
        })
        .superRefine((values, ctx) => {
          const s = values.max_usage.trim();
          if (!s) return;
          if (!COUNT_RE.test(s)) {
            ctx.addIssue({
              code: 'custom',
              path: ['max_usage'],
              message: t('payloads.instances.validation.integer'),
            });
          } else if (Number(s) > INT32_MAX) {
            ctx.addIssue({
              code: 'custom',
              path: ['max_usage'],
              message: t('payloads.instances.validation.tooLarge', { max: INT32_MAX }),
            });
          }
        }),
    [t],
  );
  const form = useForm<InstanceFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const resetForm = useCallback(
    (data: PayloadInstance | null) => {
      setOriginalRuntime(data
        ? {
            usage_count: data.usage_count,
            last_known_zone_id: data.last_known_zone_id,
            last_robot_id: data.last_robot_id,
            last_tracked_at: data.last_tracked_at,
          }
        : null);
      form.reset({
        serial_number: data?.serial_number ?? '',
        state: data?.state ?? 'Active',
        max_usage: data?.max_usage != null ? String(data.max_usage) : '',
        organization_id: data?.organization_id ?? '',
      });
    },
    [form],
  );
  const edit = useCrudEditDialog<PayloadInstance, UpsertPayloadInstance>(crud, resetForm);
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  // 개체 추가 = 일괄 다이얼로그(접두어 · 시작 번호 · 수량 · 조직 — 시안 「인스턴스
  // 추가」). 한 개도 수량 1 로 만든다. 상태 · 최대 사용횟수는 만든 뒤 편집에서.
  const [batchOpen, setBatchOpen] = useState(false);
  const defaultPrefix = useBatchPrefix('payload');

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'serial_number', headerName: t('payloads.instances.columns.serial'), flex: 1, minWidth: 110 },
      {
        field: 'organization_id',
        headerName: t('payloads.instances.columns.organization'),
        flex: 1,
        minWidth: 90,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
      {
        field: 'state',
        headerName: t('payloads.instances.columns.state'),
        width: 96,
        renderCell: (params) => (
          <Chip
            label={t(`payloads.instances.states.${String(params.value)}`, {
              defaultValue: String(params.value),
            })}
            variant="outlined"
          />
        ),
      },
      {
        field: 'created_at',
        headerName: t('payloads.instances.columns.registeredAt'),
        width: 110,
        valueFormatter: (value: string) => formatDate(value),
      },
      {
        // 「위치」 = 값(🧭 5차) — 마지막으로 본 영역 · 본 시각. 든 로봇 · 적재 자리 · 라이브 점은 운반물
        // 보유 계약(TASK-169) 뒤에 잇는다. 「실시간 위치」 링크는 걷었다(icon-map §18 · 아이콘 없음).
        field: '_location',
        headerName: t('payloads.instances.columns.location'),
        flex: 1,
        minWidth: 150,
        sortable: false,
        filterable: false,
        renderCell: (params) => {
          const row = params.row as PayloadInstance;
          const zone = row.last_known_zone_id;
          const at = row.last_tracked_at;
          return (
            <Box sx={{ lineHeight: 1.25, py: 0.5 }}>
              <Typography variant="body2" noWrap color={zone ? 'text.primary' : 'probe.textFaint'}>
                {zone ?? t('payloads.instances.columns.locationUnknown')}
              </Typography>
              {at && (
                <Typography variant="caption" color="text.secondary" noWrap display="block">
                  {t('payloads.instances.columns.locationSeenAt', { time: formatDateTime(at) })}
                </Typography>
              )}
            </Box>
          );
        },
      },
    ],
    [t, orgLabel],
  );
  // 행 액션 = 교체 · 편집 · 삭제(쓰기 권한).
  const visibleColumns = useMemo(
    () => fitColumns(columns, boxWidth - 2, NARROW_DROP, actionColumnWidth(canWrite ? 3 : 0)),
    [columns, boxWidth, canWrite],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const runtime = originalRuntime;
    const body: UpsertPayloadInstance = {
      payload_id: payload.id,
      serial_number: values.serial_number,
      state: values.state,
      max_usage: values.max_usage.trim() ? Number(values.max_usage) : null,
      usage_count: runtime?.usage_count ?? 0,
      last_known_zone_id: runtime?.last_known_zone_id ?? null,
      last_robot_id: runtime?.last_robot_id ?? null,
      last_tracked_at: runtime?.last_tracked_at ?? null,
      organization_id: values.organization_id || null,
    };
    await edit.submit(body);
  });

  return (
    <Box ref={boxRef}>
      <CrudTable
        header={
          // 머리 = 제목 + 건수 한 줄(A2) — 운영이 갱신하는 값의 설명은 「?」 안내(s1)로 옮겼다(규칙 3).
          <Stack direction="row" alignItems="center" spacing={1}>
            <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
              {t('payloads.instances.title')}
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
        rowActions={
          canWrite
            ? (row) => (
                // 「타입 교체」 = 행 액션 아이콘 `swap`(icon-map §15) — 보조 액션이라 회색(규칙 39 · 로봇 「모델 교체」와 같다).
                <RowIconButton
                  title={t('payloads.instances.swap.action')}
                  tooltip={`${t('payloads.instances.swap.action')} — ${t('payloads.instances.swap.tip')}`}
                  onClick={(e) => {
                    e.stopPropagation();
                    void openSwap(row);
                  }}
                >
                  <SwapHoriz />
                </RowIconButton>
              )
            : undefined
        }
      />

      <BatchCreateDialog
        // 설정이 늦게 오면 접두어 기본값이 첫 렌더에 없다 — 값이 바뀌면 다시 세운다.
        key={defaultPrefix ?? ''}
        open={batchOpen}
        onClose={() => setBatchOpen(false)}
        onCreated={() => crud.refresh()}
        resource="payload-instances"
        ownerKey="payload_id"
        ownerId={payload.id}
        ownerName={payload.name}
        defaultPrefix={defaultPrefix}
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('payloads.instances.form.createTitle', { type: payload.name })}
        editTitle={t('payloads.instances.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="serial_number"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('payloads.instances.form.serial')}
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
          name="state"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} select label={t('payloads.instances.form.state')}>
              {STATES.map((s) => (
                <MenuItem key={s} value={s}>
                  {t(`payloads.instances.states.${s}`, { defaultValue: s })}
                </MenuItem>
              ))}
            </TextField>
          )}
        />
        <Controller
          name="max_usage"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('payloads.instances.form.maxUsage')}
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('payloads.instances.form.maxUsageHelp')}
            />
          )}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} targetName={(row) => row.serial_number} />

      <TypeSwapDialog
        open={swapFor !== null}
        title={t('payloads.instances.swap.title')}
        subtitle={t('payloads.instances.swap.subtitle', { serial: swapFor?.serial_number ?? '' })}
        note={t('payloads.instances.swap.note')}
        emptyText={t('payloads.instances.swap.empty')}
        pickLabel={t('payloads.instances.swap.pick')}
        applyLabel={t('payloads.instances.swap.apply')}
        options={swapOptions}
        busy={swapBusy}
        onClose={() => setSwapFor(null)}
        onApply={(id) => void applySwap(id)}
      />
    </Box>
  );
}
