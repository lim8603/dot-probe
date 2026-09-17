import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Box,
  Chip,
  Divider,
  MenuItem,
  Stack,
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
import SchemaFields from '../../components/CrudForm/SchemaFields';
import EditToggleBar from '../../components/master/EditToggleBar';
import CellArrayField from '../../components/master/CellArrayField';
import {
  type CellArray,
  EMPTY_CELL_ARRAY,
  parseCellArray,
  serializeCellArray,
  summarizeCellArray,
} from '../../components/master/cellArray';
import {
  SPEC_NUMBER_RE,
  seedSpecValues,
  specFieldsOf,
  specsToProperties,
  type SpecFieldDef,
  type SpecValues,
} from '../../components/CrudForm/schemaSpec';
import EquipmentInstancePanel from './EquipmentInstancePanel';
import EquipmentUnitCard from './EquipmentUnitCard';
import { formatPortSummary } from './equipmentPorts';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { apiClient } from '../../api/client';
import { ApiError, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { notificationEnqueued } from '../ui/uiSlice';
import { ManufacturerFilter, ManufacturerSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';

type EquipmentType = components['schemas']['EquipmentType'];
type UpsertEquipmentType = components['schemas']['UpsertEquipmentType'];
type Equipment = components['schemas']['Equipment'];
type EquipmentKindDef = components['schemas']['EquipmentKindDef'];

/**
 * 종류 목록/스키마의 SSOT 는 서버(`GET /equipment-kinds`) — 이 상수는 그
 * 요청이 실패했을 때만 쓰는 폴백이다 (domain_model §3.7 스냅샷).
 */
const FALLBACK_KINDS = [
  'Charger',
  'SwapStation',
  'Shutter',
  'Door',
  'Conveyor',
  'Elevator',
  'Workstation',
];

// 정의는 서버 측 정적 데이터 — 세션당 1회만 가져온다(마운트마다 재요청 방지).
let kindDefsPromise: Promise<EquipmentKindDef[]> | null = null;
function fetchKindDefs(): Promise<EquipmentKindDef[]> {
  kindDefsPromise ??= apiClient.get<EquipmentKindDef[]>('/equipment-kinds').catch((error) => {
    kindDefsPromise = null; // 실패는 캐시하지 않는다 — 다음 마운트에서 재시도.
    throw error;
  });
  return kindDefsPromise;
}

interface FormValues {
  name: string;
  /** 서버 목록 유래 — 목록 밖 저장값도 원문 유지한다(강제 변환 없음). */
  kind: string;
  /** 제조사 = 조직 (ADR-030 Amendment 1). 범용(시스템) 타입은 비어 있고, 벤더 타입은 필수(화면 규칙). */
  manufacturer_id: string;
  /** 치수 W/D/H(mm) — 축마다 한 칸, 문자열로 받아 제출 시 숫자화(단위는 라벨). */
  width_mm: string;
  depth_mm: string;
  height_mm: string;
  /** 포트 배열 — 배치 시 포트가 이 배열대로 생긴다(ADR-066 · 로봇 적재 자리와 같은 조각). */
  ports: CellArray;
  /** 스키마 모드 제원 값 (숫자/enum = 문자열, 스위치 = boolean). */
  specs: SpecValues;
  /** 폴백(no-schema) 모드의 JSON 텍스트. */
  specJson: string;
}

const EMPTY_FORM: FormValues = {
  name: '',
  kind: 'Charger',
  manufacturer_id: '',
  width_mm: '',
  depth_mm: '',
  height_mm: '',
  ports: EMPTY_CELL_ARRAY,
  specs: {},
  specJson: '{}',
};

const DIM_FIELDS = ['width_mm', 'depth_mm', 'height_mm'] as const;
const POSITIVE_INT_RE = /^[1-9]\d*$/;

function optionalInt(raw: string): number | null {
  const s = raw.trim();
  return s ? Number(s) : null;
}

function fmtDim(type: EquipmentType): string | null {
  const dims = [type.width_mm, type.depth_mm, type.height_mm];
  if (dims.every((d) => d == null)) return null;
  return dims.map((d) => (d == null ? '—' : String(d))).join(' × ') + ' mm';
}

function asObject(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object' && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : {};
}

/**
 * 설비 기준정보 뷰 — Pattern B 레퍼런스+인스턴스 2-tier (ADR-062, TASK-173 S1).
 *
 * 좌측 = **타입**(레퍼런스: 종류 · 제조사 · 공유 제원) 목록. 행을 클릭하면
 * 우측에 그 타입의 제원과 **그 타입으로 등록된 개체(설치 유닛) 목록**이 열린다
 * (`EquipmentInstancePanel`, `type_id` 필터). 로봇(`RobotsView`)과 같은 골격이다.
 *
 * 종류(kind)는 서버 카탈로그(`GET /equipment-kinds`)이고 타입 제원 폼은 그
 * 종류의 JSON Schema 로 렌더된다(058C 동적 폼을 그대로 타입 층으로 올렸다).
 * 종류마다 하나씩 시드된 **범용(시스템) 타입**은 제조사가 미정인 현장이 개체를
 * 먼저 등록하는 자리다 — 지울 수 없고 종류를 바꿀 수 없다.
 *
 * 개체의 **배치**(어느 솔루션 도면의 어디에 놓였나)는 여기 없다 — 레이아웃
 * 편집기가 등록된 개체를 골라 놓는다(S2).
 *
 * 디자인 2차 A(#188~#191): 제조사 = 조직 선택(벤더 타입은 필수) · 치수 W/D/H · **「포트 배열」**
 * = 셀 배열 조각(ADR-066 Amendment 1 · 포트는 끄고 안 지움) · 전원 · 인터페이스 칸은 두지
 * 않는다(Master #188 — 전기 사양은 설치 도면, 매체는 규약 · 종류별 사양은 `spec` 그대로).
 *
 * **편집은 카드 안**(TASK-180 S9 · 규칙 13 · 시안 3차 A 5.3): 「편집」이 이름 · 제조사 · 종류 ·
 * 치수 · 제원 · **포트 배열**을 풀고 저장 막대가 닫는다. 포트 수와 셀 구조는 타입에서만 바뀌고
 * 등록된 개체가 따라간다(ADR-066 결정 4). 범용(시스템) 타입은 「편집」이 잠기고 사유가 선다(규칙 18).
 *
 * **세 칸**(Master #201 「설비만 세 칸」 · 7차 Master 스케치): 타입 목록 · 타입 머리 + 개체 목록 ·
 * 고른 개체의 「설비 속성」 카드(`EquipmentUnitCard`, 440 — `MasterDetailLayout.aside`).
 */
export default function EquipmentsView() {
  const { t, i18n } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<EquipmentType, UpsertEquipmentType>('equipment-types');
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);
  // 세 칸의 오른쪽 = 고른 개체(Master #201 「설비만 세 칸」). 다른 타입을 고르면 카드가 서지 않는다.
  const [selectedUnit, setSelectedUnit] = useState<Equipment | null>(null);
  const [unitRefresh, setUnitRefresh] = useState(0);
  const unitForType = selected && selectedUnit?.type_id === selected.id ? selectedUnit : null;

  // null = 로딩 중(추가/편집 게이트) · [] = 로드 실패(폴백 목록 + 전 종류 JSON 모드).
  const [kindDefs, setKindDefs] = useState<EquipmentKindDef[] | null>(null);
  useEffect(() => {
    let cancelled = false;
    fetchKindDefs()
      .then((defs) => {
        if (!cancelled) setKindDefs(defs);
      })
      .catch(() => {
        if (!cancelled) setKindDefs([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  const ready = kindDefs !== null;

  const kindOptions = useMemo(
    () => (kindDefs && kindDefs.length > 0 ? kindDefs.map((d) => d.kind) : FALLBACK_KINDS),
    [kindDefs],
  );
  const kindFields = useMemo(() => {
    const entries = (kindDefs ?? [])
      .filter((d) => d.schema != null)
      .map((d) => [d.kind, specFieldsOf(d.schema)] as const)
      .filter(([, fields]) => fields.length > 0);
    return Object.fromEntries(entries) as Record<string, SpecFieldDef[]>;
  }, [kindDefs]);

  // 편집 진입 시점의 원본 spec/종류 — 스키마 밖 키 보존과 "원래 종류로
  // 되돌아오면 원본 값 복원" 시딩의 기준. 다른 종류로 바꾸면 빈 기반을 쓴다.
  const [original, setOriginal] = useState<{
    kind: string | null;
    spec: Record<string, unknown>;
    isSystem: boolean;
  }>({ kind: null, spec: {}, isSystem: false });

  const formSchema = useMemo(() => {
    const positiveInt = z
      .string()
      .trim()
      .refine((v) => v === '' || POSITIVE_INT_RE.test(v), t('equipments.validation.positive'));
    return z
        .object({
          name: z.string().trim().min(1, t('equipments.validation.nameRequired')),
          kind: z.string().min(1),
          manufacturer_id: z.string(),
          width_mm: positiveInt,
          depth_mm: positiveInt,
          height_mm: positiveInt,
          ports: z.custom<CellArray>(),
          specs: z.record(z.string(), z.union([z.string(), z.boolean()])),
          specJson: z.string(),
        })
        .superRefine((values, ctx) => {
          // 벤더 타입은 제조사가 있어야 한다 — 범용(시스템) 타입만 비어 있다. 화면 규칙이다
          // (서버는 선택 · #190 판정 14 와 같은 축).
          if (!original.isSystem && !values.manufacturer_id) {
            ctx.addIssue({
              code: 'custom',
              path: ['manufacturer_id'],
              message: t('equipments.validation.manufacturerRequired'),
            });
          }
          const fields = kindFields[values.kind];
          if (fields) {
            for (const f of fields) {
              if (f.kind === 'boolean') continue;
              const raw = values.specs[f.key];
              const s = typeof raw === 'string' ? raw.trim() : '';
              if (f.required && !s) {
                ctx.addIssue({
                  code: 'custom',
                  path: ['specs', f.key],
                  message: t('equipments.validation.specRequired'),
                });
              } else if (s && f.kind === 'number' && !SPEC_NUMBER_RE.test(s)) {
                ctx.addIssue({
                  code: 'custom',
                  path: ['specs', f.key],
                  message: t('equipments.validation.specNumber'),
                });
              }
            }
            return;
          }
          const raw = values.specJson;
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
              path: ['specJson'],
              message: t('equipments.validation.propertiesJson'),
            });
          }
        });
  }, [t, kindFields, original.isSystem]);

  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  const baseFor = useCallback(
    (kind: string) => (kind === original.kind ? original.spec : {}),
    [original],
  );

  const resetForm = useCallback(
    (data: EquipmentType | null) => {
      // 서버 저장값을 그대로 쓴다 — 목록 밖 종류를 기본값으로 강제 변환하면
      // 이름만 고친 저장이 종류/제원을 재작성한다(058C 리뷰 반영).
      const kind = data?.kind ?? kindOptions[0];
      const spec = asObject(data?.spec);
      setOriginal({ kind: data ? kind : null, spec, isSystem: data?.is_system ?? false });
      const fields = kindFields[kind];
      const str = (v: number | null | undefined) => (v == null ? '' : String(v));
      form.reset({
        name: data?.name ?? '',
        kind,
        manufacturer_id: data?.manufacturer_id ?? '',
        width_mm: str(data?.width_mm),
        depth_mm: str(data?.depth_mm),
        height_mm: str(data?.height_mm),
        ports: parseCellArray(data?.ports),
        specs: fields ? seedSpecValues(fields, spec) : {},
        specJson: JSON.stringify(spec, null, 2),
      });
    },
    [form, kindFields, kindOptions],
  );
  // 다이얼로그는 생성 · 삭제 확인만 — 편집은 카드 안이다(S9).
  const edit = useCrudEditDialog<EquipmentType, UpsertEquipmentType>(crud, resetForm);
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const grid = useCrudGridModels(crud);

  // ── 카드 인라인 편집 — 초안은 같은 `form`, 「저장」이 PUT ──
  const [editingFor, setEditingFor] = useState<string | null>(null);
  const [inlineSaving, setInlineSaving] = useState(false);
  const editing = !!selected && editingFor === selected.id;
  const canEditSelected = !!selected && canWrite && ready && !selected.is_system;
  const startEdit = () => {
    if (!selected || !canEditSelected) return;
    resetForm(selected);
    setEditingFor(selected.id);
  };
  const cancelEdit = () => setEditingFor(null);
  const openCreate = () => {
    setEditingFor(null);
    edit.openCreate();
  };

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const currentKind = useWatch({ control: form.control, name: 'kind' });
  const activeFields = kindFields[currentKind];
  // 편집 중인 행의 종류가 서버 목록에 없어도(레거시/API 유래) 보이고 유지되게.
  const kindSelectOptions = useMemo(
    () =>
      original.kind && !kindOptions.includes(original.kind)
        ? [...kindOptions, original.kind]
        : kindOptions,
    [kindOptions, original.kind],
  );
  const kindLabel = useCallback(
    (kind: string) => t(`equipments.kinds.${kind}`, { defaultValue: kind }),
    [t],
  );

  // 좌 452 px — 고르기 위한 정보만: 이름 · 종류 · 범용 표식 · 개체 수.
  // 이름 셀은 순수 텍스트로 둔다 — 셀의 접근성 이름이 곧 행 식별자다(e2e `rowByName`).
  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('equipments.columns.name'), flex: 1, minWidth: 150 },
      {
        field: 'kind',
        headerName: t('equipments.columns.kind'),
        width: 120,
        renderCell: (params) => (
          <Chip size="small" variant="outlined" label={kindLabel(String(params.value))} />
        ),
      },
      {
        field: 'is_system',
        headerName: '',
        width: 70,
        sortable: false,
        renderCell: (params) =>
          params.value ? (
            <Chip
              size="small"
              variant="outlined"
              label={t('equipments.system.badge')}
              sx={{ height: 20, fontSize: 11, borderStyle: 'dashed' }}
            />
          ) : null,
      },
      {
        field: 'instance_count',
        headerName: t('equipments.columns.instanceCount'),
        width: 90,
        align: 'right',
        headerAlign: 'right',
      },
    ],
    [t, kindLabel],
  );

  /**
   * 선택 타입의 제원 — 종류 스키마가 라벨과 순서를 정한다. 스키마 없는 종류는
   * 저장된 키를 그대로 보여준다(폼이 JSON 폴백으로 편집하는 값).
   */
  const selectedSpecs = useMemo(() => {
    if (!selected) return [];
    const spec = asObject(selected.spec);
    const fields = kindFields[selected.kind];
    const render = (value: unknown) =>
      typeof value === 'boolean'
        ? t(value ? 'equipments.detail.on' : 'equipments.detail.off')
        : value === null || value === undefined || value === ''
          ? '—'
          : String(value);
    if (fields) {
      return fields.map((f) => ({
        label: t(`equipments.props.${f.key}`, { defaultValue: f.title ?? f.key }),
        value: render(spec[f.key]),
      }));
    }
    return Object.entries(spec).map(([key, value]) => ({ label: key, value: render(value) }));
  }, [selected, kindFields, t]);

  const bodyOf = (values: FormValues): UpsertEquipmentType => {
    const fields = kindFields[values.kind];
    return {
      name: values.name,
      kind: values.kind,
      manufacturer_id: values.manufacturer_id || null,
      width_mm: optionalInt(values.width_mm),
      depth_mm: optionalInt(values.depth_mm),
      height_mm: optionalInt(values.height_mm),
      ports: serializeCellArray(values.ports) as unknown as UpsertEquipmentType['ports'],
      spec: fields
        ? specsToProperties(fields, values.specs, baseFor(values.kind))
        : values.specJson.trim()
          ? (JSON.parse(values.specJson) as Record<string, unknown>)
          : {},
    };
  };
  const onSubmit = form.handleSubmit(async (values) => {
    await edit.submit(bodyOf(values));
  });
  const saveInline = form.handleSubmit(async (values) => {
    if (!selected) return;
    setInlineSaving(true);
    try {
      // 낙관적 잠금: 카드가 보여 준 행과 서버 행이 같을 때만 그 ETag 로 쓴다(규약 카드와 같은 뜻).
      const { data, etag } = await crud.getForEdit(selected.id);
      if (data.updated_at !== selected.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        setEditingFor(null);
        crud.refresh();
        return;
      }
      await crud.update(selected.id, bodyOf(values), etag);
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

  /** 종류 전환 = 두 표현(스키마 필드 · JSON 폴백) 모두 재시드 — 이전 종류의 제원 잔류 차단. */
  const reseedForKind = (kind: string) => {
    const base = baseFor(kind);
    const fields = kindFields[kind];
    form.setValue('specs', fields ? seedSpecValues(fields, base) : {});
    form.setValue('specJson', JSON.stringify(base, null, 2));
  };
  /** 제원 편집 — 스키마 모드 또는 JSON 폴백. 추가 다이얼로그와 카드가 같은 조각을 쓴다. */
  const specEditor = activeFields ? (
    <SchemaFields<FormValues>
      fields={activeFields}
      control={form.control}
      namePrefix="specs"
      getLabel={(f) => t(`equipments.props.${f.key}`, { defaultValue: f.title ?? f.key })}
      getHelp={(f) => t(`equipments.propHelp.${f.key}`, { defaultValue: '' })}
      getOptionLabel={(f, option) => t(`equipments.propOptions.${f.key}.${option}`, { defaultValue: option })}
    />
  ) : (
    <>
      <Alert severity="warning" icon={false} sx={{ py: 0.5 }}>
        <Typography variant="caption">{t('equipments.form.noSchema')}</Typography>
      </Alert>
      <Controller
        name="specJson"
        control={form.control}
        render={({ field, fieldState }) => (
          <TextField
            {...field}
            label={t('equipments.form.specJson')}
            multiline
            minRows={4}
            error={!!fieldState.error}
            helperText={fieldState.error?.message ?? t('equipments.form.specJsonHelp')}
            slotProps={{ input: { sx: { fontFamily: 'monospace', fontSize: 13 } } }}
          />
        )}
      />
    </>
  );

  const selectedPorts = useMemo(
    () => (selected ? parseCellArray(selected.ports) : EMPTY_CELL_ARRAY),
    [selected],
  );

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        aside={
          selected && unitForType ? (
            <EquipmentUnitCard
              key={unitForType.id}
              unit={unitForType}
              type={selected}
              canWrite={canWrite}
              onSaved={(unit) => {
                setSelectedUnit(unit);
                setUnitRefresh((n) => n + 1);
              }}
              onSwapped={() => {
                setSelectedUnit(null);
                setUnitRefresh((n) => n + 1);
              }}
            />
          ) : null
        }
        placeholder={{
          title: t('equipments.detail.placeholderTitle'),
          description: t('equipments.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('equipments.title')}
            titleAdornment={<PageGuide page="equipments" />}
            titleBadge={crud.total}
            fillHeight
            columns={columns}
            rows={crud.items}
            rowCount={crud.total}
            loading={crud.loading}
            {...grid}
            onRowClick={toggle}
            selectedRowId={selectedId}
            toolbarSlot={
              <Stack direction="row" spacing={1}>
                <TextField
                  size="small"
                  placeholder={t('equipments.filterPlaceholder')}
                  onChange={(e) => onNameFilterChange(e.target.value.trim())}
                />
                <ManufacturerFilter
                  organizations={orgs.organizations}
                  value={crud.query.filters.manufacturer_id ?? ''}
                  onChange={(value) => crud.patchFilter('manufacturer_id', value)}
                />
              </Stack>
            }
            onAdd={canWrite && ready ? openCreate : undefined}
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
          selected ? (
            <MasterDetailShell
              title={selected.name}
              headerEditor={
                editing ? (
                  <Controller
                    name="name"
                    control={form.control}
                    render={({ field, fieldState }) => (
                      <TextField
                        {...field}
                        size="small"
                        fullWidth
                        required
                        label={t('equipments.form.name')}
                        error={!!fieldState.error}
                        helperText={fieldState.error?.message}
                      />
                    )}
                  />
                ) : undefined
              }
              editing={editing}
              editLocked={canWrite && selected.is_system ? t('equipments.detail.systemLocked') : undefined}
              footer={
                editing ? (
                  <EditToggleBar
                    onCancel={cancelEdit}
                    onSave={() => void saveInline()}
                    saving={inlineSaving}
                  />
                ) : undefined
              }
              titleAdornment={
                <Stack direction="row" spacing={0.5}>
                  <Chip size="small" variant="outlined" label={kindLabel(selected.kind)} />
                  {selected.is_system && (
                    <Chip
                      size="small"
                      variant="outlined"
                      label={t('equipments.system.badge')}
                      sx={{ borderStyle: 'dashed' }}
                    />
                  )}
                </Stack>
              }
              subtitle={
                // 범용 타입 각주는 페이지 안내로 — 부제는 종류만(제조사가 없다).
                selected.is_system
                  ? kindLabel(selected.kind)
                  : `${orgLabel(selected.manufacturer_id)} · ${kindLabel(selected.kind)}`
              }
              onEdit={canEditSelected ? startEdit : undefined}
              attributeMinWidth={150}
              attributes={[
                {
                  label: t('organizations.field.manufacturerLabel'),
                  value: orgLabel(selected.manufacturer_id),
                  editor: editing ? (
                    <Controller
                      name="manufacturer_id"
                      control={form.control}
                      render={({ field, fieldState }) => (
                        <ManufacturerSelect
                          organizations={orgs.organizations}
                          value={field.value}
                          onChange={(value) => field.onChange(value ?? '')}
                          required
                          error={!!fieldState.error}
                          helperText={fieldState.error?.message}
                        />
                      )}
                    />
                  ) : undefined,
                },
                {
                  label: t('equipments.columns.kind'),
                  value: kindLabel(selected.kind),
                  editor: editing ? (
                    <Controller
                      name="kind"
                      control={form.control}
                      render={({ field }) => (
                        <TextField
                          {...field}
                          select
                          size="small"
                          fullWidth
                          label={t('equipments.form.kind')}
                          onChange={(e) => {
                            field.onChange(e);
                            reseedForKind(e.target.value);
                          }}
                        >
                          {kindSelectOptions.map((kind) => (
                            <MenuItem key={kind} value={kind}>
                              {kindLabel(kind)}
                            </MenuItem>
                          ))}
                        </TextField>
                      )}
                    />
                  ) : undefined,
                },
                { label: t('equipments.detail.ports'), value: formatPortSummary(selected.ports, t) },
                {
                  label: t('equipments.detail.dims'),
                  value: fmtDim(selected),
                  editor: editing ? (
                    // 좁은 칸이라 축 글자 하나 + 단위(운반물 L · W · H 와 같은 꼴). 격자 라벨이 「치수 W × D × H」를 든다.
                    <Stack direction="row" spacing={0.75}>
                      {DIM_FIELDS.map((name, i) => (
                        <Controller
                          key={name}
                          name={name}
                          control={form.control}
                          render={({ field, fieldState }) => (
                            <TextField
                              {...field}
                              size="small"
                              label={['W', 'D', 'H'][i]}
                              error={!!fieldState.error}
                              slotProps={{
                                input: { inputMode: 'numeric', endAdornment: <Typography variant="caption" color="text.disabled">mm</Typography> },
                              }}
                            />
                          )}
                        />
                      ))}
                    </Stack>
                  ) : undefined,
                },
                {
                  label: t('equipments.columns.instanceCount'),
                  value: String(selected.instance_count),
                },
                {
                  label: t('equipments.columns.createdAt'),
                  value: new Date(selected.created_at).toLocaleDateString(i18n.language),
                },
                {
                  label: t('equipments.detail.updatedAt'),
                  value: new Date(selected.updated_at).toLocaleDateString(i18n.language),
                },
              ]}
              extra={
                <Stack spacing={1.5}>
                  <Box>
                    <Typography variant="subtitle2" sx={{ fontWeight: 600, mb: 0.5 }}>
                      {t('equipments.detail.ports')}
                    </Typography>
                    {editing ? (
                      // 포트 수와 셀 구조는 **타입에서만** 바뀐다 — 기존 개체가 따라간다(ADR-066 결정 4).
                      // 편집은 타입 추가와 같은 조각이다(디자인 🧭 2026-09-15 · 4차 M6).
                      <Controller
                        name="ports"
                        control={form.control}
                        render={({ field }) => (
                          <CellArrayField value={field.value} onChange={field.onChange} cellKind="port" />
                        )}
                      />
                    ) : summarizeCellArray(selectedPorts).count > 0 ? (
                      <CellArrayField key={selected.id} value={selectedPorts} readOnly cellKind="port" />
                    ) : (
                      <Typography variant="caption" color="text.disabled">
                        {t('equipments.detail.noPorts')}
                      </Typography>
                    )}
                  </Box>
                {editing ? (
                  <Stack spacing={1.5} data-testid="type-spec-editor">
                    <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
                      {t('equipments.form.specSection')}
                    </Typography>
                    {specEditor}
                  </Stack>
                ) : selectedSpecs.length > 0 ? (
                  <Box
                    sx={{
                      display: 'grid',
                      gridTemplateColumns: { xs: '1fr', sm: 'repeat(2, 1fr)' },
                      gap: 1.25,
                    }}
                  >
                    {selectedSpecs.map((spec) => (
                      <Stack
                        key={spec.label}
                        direction="row"
                        alignItems="center"
                        justifyContent="space-between"
                        spacing={1}
                        sx={{
                          px: 1.75,
                          py: 1.25,
                          border: '1px solid',
                          borderColor: 'divider',
                          borderRadius: 1,
                        }}
                      >
                        <Typography sx={{ fontSize: 13, color: 'text.secondary' }}>
                          {spec.label}
                        </Typography>
                        <Typography sx={{ fontSize: 13, fontWeight: 600 }}>{spec.value}</Typography>
                      </Stack>
                    ))}
                  </Box>
                ) : (
                  <Typography variant="body2" color="text.disabled">
                    {t('equipments.detail.noSpecs')}
                  </Typography>
                )}
                </Stack>
              }
            >
              <EquipmentInstancePanel
                key={selected.id}
                type={selected}
                canWrite={canWrite}
                selectedUnitId={unitForType?.id ?? null}
                onSelectUnit={setSelectedUnit}
                refreshToken={unitRefresh}
              />
            </MasterDetailShell>
          ) : null
        }
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('equipments.form.createTitle')}
        editTitle={t('equipments.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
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
        <Box sx={{ display: 'flex', gap: 1.5 }}>
          <Controller
            name="kind"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                select
                fullWidth
                label={t('equipments.form.kind')}
                required
                helperText={t('equipments.form.kindHelp')}
                onChange={(e) => {
                  field.onChange(e);
                  reseedForKind(e.target.value);
                }}
              >
                {kindSelectOptions.map((kind) => (
                  <MenuItem key={kind} value={kind}>
                    {kindLabel(kind)}
                  </MenuItem>
                ))}
              </TextField>
            )}
          />
          <Controller
            name="manufacturer_id"
            control={form.control}
            render={({ field, fieldState }) => (
              <ManufacturerSelect
                organizations={orgs.organizations}
                value={field.value}
                onChange={(value) => field.onChange(value ?? '')}
                required={!original.isSystem}
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
              />
            )}
          />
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
                  label={t(`equipments.form.${name}`)}
                  size="small"
                  fullWidth
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message}
                  slotProps={{ input: { inputMode: 'numeric' } }}
                />
              )}
            />
          ))}
        </Box>
        <Box>
          {/* 포트 배열의 규칙(가감은 행 · 열 · 단 · 고장은 끈다)은 「?」 드로어 절이 말한다(#195 5.5). */}
          <Typography variant="subtitle2" sx={{ fontWeight: 600, mb: 0.5 }}>
            {t('equipments.form.ports')}
          </Typography>
          <Controller
            name="ports"
            control={form.control}
            render={({ field }) => (
              <CellArrayField value={field.value} onChange={field.onChange} cellKind="port" />
            )}
          />
        </Box>

        {/* 타입 제원 섹션 — 스키마 모드 또는 JSON 폴백. */}
        <Divider sx={{ mt: 0.5 }} />
        <Box sx={{ display: 'flex', alignItems: 'baseline', gap: 1 }}>
          <Typography
            variant="overline"
            sx={{ fontWeight: 700, letterSpacing: '.06em', color: 'text.disabled', lineHeight: 1.6 }}
          >
            {t('equipments.form.specSection')}
          </Typography>
          <Typography variant="caption" color="text.disabled">
            {t('equipments.form.specSectionCaption')}
          </Typography>
        </Box>

        {specEditor}
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
