import { useCallback, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Chip,
  FormControlLabel,
  MenuItem,
  Stack,
  Switch,
  TextField,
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
import EditToggleBar from '../../components/master/EditToggleBar';
import PayloadInstancePanel from './PayloadInstancePanel';
import SuggestField from '../../components/master/SuggestField';
import { HANDLING_KINDS, LABEL_RULE_KINDS, asHandling, asLabelRule, handlingLabel, labelRuleLabel } from './payloadMeta';
import { SPEC_NUMBER_RE } from '../../components/CrudForm/schemaSpec';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { ApiError, type components } from '../../api/types';

type Payload = components['schemas']['Payload'];
type UpsertPayload = components['schemas']['UpsertPayload'];

interface PayloadFormValues {
  name: string;
  length_mm: string;
  width_mm: string;
  height_mm: string;
  weight_kg: string;
  volume_m3: string;
  material: string;
  handling: string;
  label_rule: string;
  handling_notes: string;
  instance_tracking: boolean;
}

const EMPTY_FORM: PayloadFormValues = {
  name: '',
  length_mm: '',
  width_mm: '',
  height_mm: '',
  weight_kg: '',
  volume_m3: '',
  material: '',
  handling: '',
  label_rule: '',
  handling_notes: '',
  instance_tracking: false,
};

/** 선택 입력 숫자 문자열 → number | null. */
function optionalNumber(raw: string): number | null {
  const s = raw.trim();
  return s ? Number(s) : null;
}

/** 양의 정수(mm)만 — 서버 CHECK 와 같은 규칙. */
const DIM_RE = /^[1-9]\d*$/;
// 치수는 W · D · H 순서로 읽고 적는다(🧭 6차 15) — D(깊이)가 서버의 `length_mm` 이다.
const DIM_KEYS = ['width_mm', 'length_mm', 'height_mm'] as const;

/** 「400 × 300 × 150」(W × D × H) — 단위는 라벨 「치수(mm)」 가 든다(🧭 운반물 원장). 일부만 있으면 있는 것만 잇는다. */
function formatDims(p: Payload): string | null {
  const parts = DIM_KEYS.map((k) => p[k]).filter((v): v is number => v != null);
  return parts.length ? parts.join(' × ') : null;
}


/**
 * 운반물 기준정보 뷰 — Pattern B 레퍼런스+인스턴스 2-tier (ui_spec §3.1.1).
 *
 * 상단 = 타입(규격) 목록. 행 선택 시 하단에 규격 요약 + 개체(인스턴스) 하위
 * 목록이 열린다. 개체 추적은 `instance_tracking = true` 타입에서만 의미가 있어
 * (`payload_instances` 주석), 꺼진 타입은 안내만 표시한다.
 *
 * 사용 이력(usage_count·마지막 위치·마지막 로봇)은 런타임 값이므로 기준정보에
 * 인라인하지 않고 개체의 "운영" 딥링크로만 연결한다(§11.3).
 *
 * **편집은 카드 안**(TASK-180 S9 · 규칙 13): 「편집」이 이름 · 추적 · 치수 · 중량 · 적재 방식 ·
 * 인식 방식 · 재질 · 부피 · 메모를 풀고 저장 막대가 닫는다. 추가 다이얼로그와 같은 `form`
 * 이 초안을 든다 — 다이얼로그를 열면 카드 초안은 버린다.
 */
export default function PayloadsView() {
  const { t, i18n } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Payload, UpsertPayload>('payloads');
  const grid = useCrudGridModels(crud);
  const {
    selected: selectedPayload,
    selectedId,
    toggle: toggleSelected,
  } = useMasterDetailSelection(crud.items);

  const formSchema = useMemo(
    () =>
      z
        .object({
          name: z.string().trim().min(1, t('payloads.validation.required')),
          length_mm: z.string(),
          width_mm: z.string(),
          height_mm: z.string(),
          weight_kg: z.string(),
          volume_m3: z.string(),
          material: z.string(),
          handling: z.string(),
          label_rule: z.string(),
          handling_notes: z.string(),
          instance_tracking: z.boolean(),
        })
        .superRefine((values, ctx) => {
          for (const key of ['weight_kg', 'volume_m3'] as const) {
            const s = values[key].trim();
            if (s && !SPEC_NUMBER_RE.test(s)) {
              ctx.addIssue({ code: 'custom', path: [key], message: t('payloads.validation.number') });
            }
          }
          for (const key of DIM_KEYS) {
            const s = values[key].trim();
            if (s && !DIM_RE.test(s)) {
              ctx.addIssue({ code: 'custom', path: [key], message: t('payloads.validation.dimension') });
            }
          }
        }),
    [t],
  );

  const form = useForm<PayloadFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // 편집 진입 시점의 추적 설정 — 켜져 있던 것을 끄면 기존 개체가 목록에서
  // 사라지므로(삭제는 아님) 경고를 띄우는 기준이 된다(058D 리뷰).
  const [originalTracking, setOriginalTracking] = useState(false);

  const resetForm = useCallback(
    (data: Payload | null) => {
      setOriginalTracking(data?.instance_tracking ?? false);
      form.reset({
        name: data?.name ?? '',
        length_mm: data?.length_mm != null ? String(data.length_mm) : '',
        width_mm: data?.width_mm != null ? String(data.width_mm) : '',
        height_mm: data?.height_mm != null ? String(data.height_mm) : '',
        weight_kg: data?.weight_kg != null ? String(data.weight_kg) : '',
        volume_m3: data?.volume_m3 != null ? String(data.volume_m3) : '',
        material: data?.material ?? '',
        handling: data?.handling ?? '',
        label_rule: data?.label_rule ?? '',
        handling_notes: data?.handling_notes ?? '',
        instance_tracking: data?.instance_tracking ?? false,
      });
    },
    [form],
  );
  // 다이얼로그는 생성 · 삭제 확인만 — 편집은 카드 안이다(S9).
  const edit = useCrudEditDialog<Payload, UpsertPayload>(crud, resetForm);

  // ── 카드 인라인 편집 — 초안은 같은 `form`, 「저장」이 PUT ──
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selectedPayload && editingFor === selectedPayload.id;
  const startEdit = () => {
    if (!selectedPayload || !canWrite) return;
    resetForm(selectedPayload);
    setEditingFor(selectedPayload.id);
  };
  const cancelEdit = () => setEditingFor(null);
  const openCreate = () => {
    setEditingFor(null);
    edit.openCreate();
  };

  const trackingNow = useWatch({ control: form.control, name: 'instance_tracking' });
  const trackingTurnedOff = editing && originalTracking && !trackingNow;

  const bodyOf = (values: PayloadFormValues): UpsertPayload => ({
    name: values.name,
    length_mm: optionalNumber(values.length_mm),
    width_mm: optionalNumber(values.width_mm),
    height_mm: optionalNumber(values.height_mm),
    weight_kg: optionalNumber(values.weight_kg),
    volume_m3: optionalNumber(values.volume_m3),
    material: values.material.trim() || null,
    // 콤보 값은 코드다 — 빈 값은 「없음」. 옛 자유 텍스트가 폼에 들어올 일은 없다(0072 가 정규화했다).
    handling: asHandling(values.handling),
    label_rule: asLabelRule(values.label_rule),
    handling_notes: values.handling_notes.trim() || null,
    instance_tracking: values.instance_tracking,
  });
  const saveInline = form.handleSubmit(async (values) => {
    if (!selectedPayload) return;
    setInlineSaving(true);
    try {
      // 낙관적 잠금: 카드가 보여 준 행과 서버 행이 같을 때만 그 ETag 로 쓴다(규약 카드와 같은 뜻).
      const { data, etag } = await crud.getForEdit(selectedPayload.id);
      if (data.updated_at !== selectedPayload.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      await crud.update(selectedPayload.id, bodyOf(values), etag);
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

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  // 목록은 고르기 위한 정보만(시안 좌측 452 px): 이름 · 치수(mm) · 중량(kg) · 개체 추적.
  // 재질·등록일은 고른 뒤 보는 값이라 상세 속성 격자로 옮겼다.
  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('payloads.columns.name'), flex: 1, minWidth: 140 },
      // 「규격」 한 열 → 「치수(mm)」 · 「중량(kg)」 두 열 — 단위는 열 제목이 들고 값에서 뺀다(🧭 운반물 원장 #204).
      {
        field: '_dims',
        headerName: t('payloads.columns.dimensions'),
        width: 130,
        sortable: false,
        valueGetter: (_v, row) => formatDims(row as Payload),
        renderCell: (params) => (
          <Typography variant="caption" color="text.secondary" noWrap sx={{ fontVariantNumeric: 'tabular-nums' }}>
            {String(params.value ?? '') || '—'}
          </Typography>
        ),
      },
      {
        field: 'weight_kg',
        headerName: t('payloads.columns.weight'),
        width: 90,
        align: 'right',
        headerAlign: 'right',
        renderCell: (params) => (
          <Typography variant="caption" color="text.secondary" sx={{ fontVariantNumeric: 'tabular-nums' }}>
            {params.value != null ? String(params.value) : '—'}
          </Typography>
        ),
      },
      {
        field: 'instance_tracking',
        headerName: t('payloads.columns.tracking'),
        width: 120,
        renderCell: (params) =>
          params.value ? (
            <Chip label={t('payloads.tracking.on')} size="small" color="primary" variant="outlined" />
          ) : (
            <Typography variant="caption" color="text.disabled">
              {t('payloads.tracking.off')}
            </Typography>
          ),
      },
    ],
    [t],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    await edit.submit(bodyOf(values));
  });

  /** 편집 중 속성 칸에 세울 입력 — 라벨 · 자리는 읽기와 같다. */
  const numberEditor = (name: 'weight_kg' | 'volume_m3', label: string, unit: string) => (
    <Controller
      name={name}
      control={form.control}
      render={({ field, fieldState }) => (
        <TextField
          {...field}
          size="small"
          fullWidth
          label={label}
          error={!!fieldState.error}
          helperText={fieldState.error?.message}
          slotProps={{ input: { inputMode: 'decimal', endAdornment: <Typography variant="caption" color="text.disabled">{unit}</Typography> } }}
        />
      )}
    />
  );
  // 적재 방식 · 인식 방식 = 닫힌 어휘(ADR-074) — 콤보만, 「직접 입력…」 없음. 저장값은 코드(`payloadMeta`).
  const kindEditor = (name: 'handling' | 'label_rule', label: string, kinds: readonly string[], render: (code: string) => string | null) => (
    <Controller
      name={name}
      control={form.control}
      render={({ field }) => (
        <TextField
          select
          size="small"
          fullWidth
          label={label}
          value={field.value}
          onChange={(event) => field.onChange(event.target.value)}
          inputProps={{ 'data-testid': `payload-${name === 'handling' ? 'handling' : 'label-rule'}` }}
        >
          <MenuItem value="">
            <em>{tc('pickOrType.none')}</em>
          </MenuItem>
          {kinds.map((code) => (
            <MenuItem key={code} value={code}>
              {render(code)}
            </MenuItem>
          ))}
        </TextField>
      )}
    />
  );
  const handlingEditor = () => kindEditor('handling', t('payloads.form.handling'), HANDLING_KINDS, (code) => handlingLabel(t, code));
  const labelRuleEditor = () => kindEditor('label_rule', t('payloads.form.labelRule'), LABEL_RULE_KINDS, (code) => labelRuleLabel(t, code));
  const suggestEditor = (name: 'material', label: string) => (
    <Controller
      name={name}
      control={form.control}
      render={({ field }) => (
        <SuggestField resource="payloads" field={name} value={field.value} onChange={field.onChange} label={label} />
      )}
    />
  );

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('payloads.detail.placeholderTitle'),
          description: t('payloads.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('payloads.title')}
            titleAdornment={<PageGuide page="payloads" />}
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
              <TextField
                size="small"
                placeholder={t('payloads.filterPlaceholder')}
                onChange={(e) => onNameFilterChange(e.target.value.trim())}
              />
            }
            onAdd={canWrite ? openCreate : undefined}
            // 편집은 카드 안(헤더 「편집」) — 목록 행에는 삭제만.
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
            deleteBlockedReason={(row) =>
              row.is_system
                ? t('common.deleteBlocked.system')
                : row.instance_count > 0
                  ? t('common.deleteBlocked.instances', { count: row.instance_count })
                  : null
            }
          />
        }
        detail={
          selectedPayload ? (
        <MasterDetailShell
          title={selectedPayload.name}
          // 시안 `selTrackLabel` — 추적 여부는 제목 옆 칩 하나(격자에서 걷었다).
          titleAdornment={
            !editing ? (
              <Chip
                size="small"
                color={selectedPayload.instance_tracking ? 'primary' : 'default'}
                variant={selectedPayload.instance_tracking ? 'filled' : 'outlined'}
                label={t(selectedPayload.instance_tracking ? 'payloads.tracking.on' : 'payloads.tracking.off')}
              />
            ) : undefined
          }
          headerEditor={
            editing ? (
              // 이름 + 추적 스위치 — 칩이 서던 자리라 헤더에서 함께 고친다.
              <Stack direction="row" spacing={1.5} alignItems="center">
                <Controller
                  name="name"
                  control={form.control}
                  render={({ field, fieldState }) => (
                    <TextField
                      {...field}
                      size="small"
                      fullWidth
                      required
                      label={t('payloads.form.name')}
                      error={!!fieldState.error}
                      helperText={fieldState.error?.message}
                    />
                  )}
                />
                <Controller
                  name="instance_tracking"
                  control={form.control}
                  render={({ field }) => (
                    <FormControlLabel
                      sx={{ flex: 'none', mr: 0 }}
                      control={<Switch size="small" checked={field.value} onChange={(e) => field.onChange(e.target.checked)} />}
                      label={<Typography variant="body2">{t('payloads.form.instanceTracking')}</Typography>}
                    />
                  )}
                />
              </Stack>
            ) : undefined
          }
          editing={editing}
          onEdit={canWrite ? startEdit : undefined}
          footer={
            editing ? (
              <EditToggleBar onCancel={cancelEdit} onSave={() => void saveInline()} saving={inlineSaving} />
            ) : undefined
          }
          attributes={[
            // 시안 순서 = 치수 · 중량 · 적재 방식 · 인식 방식(B69 이름). 재질·부피·등록일은 뒤에.
            {
              label: t('payloads.detail.dimensions'),
              value: formatDims(selectedPayload),
              editor: editing ? (
                <Stack direction="row" spacing={0.75}>
                  {DIM_KEYS.map((key) => (
                    <Controller
                      key={key}
                      name={key}
                      control={form.control}
                      render={({ field, fieldState }) => (
                        <TextField
                          {...field}
                          size="small"
                          label={t(`payloads.form.${key}`)}
                          error={!!fieldState.error}
                          slotProps={{ input: { inputMode: 'numeric' } }}
                        />
                      )}
                    />
                  ))}
                </Stack>
              ) : undefined,
            },
            {
              label: t('payloads.detail.weight'),
              value: selectedPayload.weight_kg != null ? `${selectedPayload.weight_kg} kg` : null,
              editor: editing ? numberEditor('weight_kg', t('payloads.form.weight'), 'kg') : undefined,
            },
            {
              label: t('payloads.detail.handling'),
              value: handlingLabel(t, selectedPayload.handling),
              editor: editing ? handlingEditor() : undefined,
            },
            {
              label: t('payloads.detail.labelRule'),
              value: labelRuleLabel(t, selectedPayload.label_rule),
              editor: editing ? labelRuleEditor() : undefined,
            },
            {
              label: t('payloads.detail.material'),
              value: selectedPayload.material,
              editor: editing ? suggestEditor('material', t('payloads.form.material')) : undefined,
            },
            {
              label: t('payloads.detail.volume'),
              value: selectedPayload.volume_m3 != null ? `${selectedPayload.volume_m3} m³` : null,
              editor: editing ? numberEditor('volume_m3', t('payloads.form.volume'), 'm³') : undefined,
            },
            {
              label: t('payloads.columns.createdAt'),
              value: new Date(selectedPayload.created_at).toLocaleDateString(i18n.language),
            },
          ]}
          extra={
            editing ? (
              <Stack spacing={1}>
                <Controller
                  name="handling_notes"
                  control={form.control}
                  render={({ field }) => (
                    <TextField {...field} size="small" label={t('payloads.form.handlingNotes')} multiline minRows={2} />
                  )}
                />
                {/* 추적을 끄면 등록된 개체가 화면에서 사라진다(서버에는 남는다) — 저장 전에 알린다(058D). */}
                {trackingTurnedOff && (
                  <Alert severity="warning" icon={false} sx={{ py: 0.5 }}>
                    <Typography variant="caption">{t('payloads.form.trackingOffWarning')}</Typography>
                  </Alert>
                )}
              </Stack>
            ) : selectedPayload.handling_notes ? (
              <Typography variant="body2" color="text.secondary">
                {selectedPayload.handling_notes}
              </Typography>
            ) : null
          }
        >
          {selectedPayload.instance_tracking ? (
            <PayloadInstancePanel
              key={selectedPayload.id}
              payload={selectedPayload}
              canWrite={canWrite}
            />
          ) : (
            <Alert severity="info" icon={false} sx={{ py: 0.5 }}>
              <Typography variant="caption">{t('payloads.instances.notTracked')}</Typography>
            </Alert>
          )}
        </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('payloads.form.createTitle')}
        editTitle={t('payloads.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('payloads.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message}
              autoFocus
            />
          )}
        />
        {/* 치수 W · D · H — 축 태그 셋, 단위는 라벨 「치수(mm)」 하나가 든다(🧭 운반물 원장 #204). */}
        <Typography variant="caption" color="text.secondary" sx={{ mb: -1 }}>
          {t('payloads.detail.dimensions')}
        </Typography>
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          {DIM_KEYS.map((key) => (
            <Controller
              key={key}
              name={key}
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  label={t(`payloads.form.${key}`)}
                  fullWidth
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                  slotProps={{ input: { inputMode: 'numeric' } }}
                />
              )}
            />
          ))}
        </Box>
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="weight_kg"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={t('payloads.form.weight')}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
          <Controller
            name="volume_m3"
            control={form.control}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                label={t('payloads.form.volume')}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
        </Box>
        <Controller
          name="material"
          control={form.control}
          render={({ field }) => (
            <SuggestField
              resource="payloads"
              field="material"
              value={field.value}
              onChange={field.onChange}
              label={t('payloads.form.material')}
            />
          )}
        />
        {handlingEditor()}
        {labelRuleEditor()}
        <Controller
          name="handling_notes"
          control={form.control}
          render={({ field }) => (
            <TextField {...field} label={t('payloads.form.handlingNotes')} multiline minRows={2} />
          )}
        />
        <Controller
          name="instance_tracking"
          control={form.control}
          render={({ field }) => (
            <FormControlLabel
              control={<Switch checked={field.value} onChange={(e) => field.onChange(e.target.checked)} />}
              label={t('payloads.form.instanceTracking')}
            />
          )}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
