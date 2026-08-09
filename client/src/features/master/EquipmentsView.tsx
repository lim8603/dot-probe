import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import {
  Alert,
  Autocomplete,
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
import MasterDetailLayout from '../../components/CrudTable/MasterDetailLayout';
import MasterDetailShell from '../../components/CrudTable/MasterDetailShell';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import SchemaFields from '../../components/CrudForm/SchemaFields';
import {
  SPEC_NUMBER_RE,
  seedSpecValues,
  specFieldsOf,
  specsToProperties,
  type SpecFieldDef,
  type SpecValues,
} from '../../components/CrudForm/schemaSpec';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { useDebouncedCallback } from '../../hooks/useDebouncedCallback';
import { useMasterDetailSelection } from '../../hooks/useMasterDetailSelection';
import { usePermission } from '../auth/usePermission';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import {
  ManufacturerSelect,
  OrganizationFilter,
  OrganizationSelect,
} from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useOrganizationFilter } from './useOrganizationFilter';
import { asStringArray, mergeCapabilities, useCapabilityOptions } from './capabilityList';
import { normalizeChips } from '../../components/chips';

type Equipment = components['schemas']['Equipment'];
type UpsertEquipment = components['schemas']['UpsertEquipment'];
type EquipmentTypeDef = components['schemas']['EquipmentTypeDef'];

/**
 * 타입 목록/스키마의 SSOT 는 서버(`GET /equipment-types`) — 이 상수는 그
 * 요청이 실패했을 때만 쓰는 폴백이다 (domain_model §3.7 스냅샷, 058C 리뷰 반영).
 */
const FALLBACK_EQUIPMENT_TYPES = [
  'Charger',
  'SwapStation',
  'Shutter',
  'Door',
  'Conveyor',
  'Elevator',
  'Workstation',
];

// 정의는 서버 측 정적 데이터 — 세션당 1회만 가져온다(마운트마다 재요청 방지).
let typeDefsPromise: Promise<EquipmentTypeDef[]> | null = null;
function fetchTypeDefs(): Promise<EquipmentTypeDef[]> {
  typeDefsPromise ??= apiClient.get<EquipmentTypeDef[]>('/equipment-types').catch((error) => {
    typeDefsPromise = null; // 실패는 캐시하지 않는다 — 다음 마운트에서 재시도.
    throw error;
  });
  return typeDefsPromise;
}

interface FormValues {
  name: string;
  /** 서버 목록 유래 — 목록 밖 저장값도 원문 유지한다(강제 변환 없음). */
  equipment_type: string;
  /** 스키마 모드 제원 값 (숫자/enum = 문자열, 스위치 = boolean). */
  specs: SpecValues;
  /** 폴백(no-schema) 모드의 JSON 텍스트. */
  propertiesJson: string;
  /** 선언 능력 — 카탈로그 제안 + `x-` 벤더 확장 (ADR-038). */
  capabilities: string[];
  organization_id: string;
  /** 제조사 = 같은 명부의 다른 역할 (ADR-030 Amendment 1). 설비는 모델 층이 없다. */
  manufacturer_id: string;
}

const EMPTY_FORM: FormValues = {
  name: '',
  equipment_type: 'Charger',
  specs: {},
  propertiesJson: '{}',
  capabilities: [],
  organization_id: '',
  manufacturer_id: '',
};

/**
 * 설비 기준정보 뷰 — 공통 CRUD 프레임의 레퍼런스 구현 (TASK-058A tracer bullet).
 *
 * `useCrudResource`(서버 페이징·정렬·필터 + 낙관적 잠금) + `useCrudEditDialog`
 * (편집/삭제/412 안무) + `CrudTable` + `CrudFormDialog`(rhf+zod) +
 * `ConfirmDeleteDialog` 를 전부 관통한다.
 *
 * `properties` 는 서버 제공 타입별 JSON Schema(`GET /equipment-types`)로
 * 렌더되는 **동적 폼**(TASK-058C, 시안 J3 `DynamicPropertiesForm`)이다.
 * 스키마 없는 타입은 원시 JSON 에디터로 폴백한다. 추가/편집은 타입 정의
 * 로드가 끝난 뒤에만 열린다 — 로드 중 열린 폼이 스키마 도착과 어긋나
 * 값을 잃는 레이스를 원천 차단한다(058C 리뷰 반영).
 */
export default function EquipmentsView() {
  const { t, i18n } = useTranslation('solution');
  const canWrite = usePermission('solution:write');
  const crud = useCrudResource<Equipment, UpsertEquipment>('equipments');
  const { selected, selectedId, toggle } = useMasterDetailSelection(crud.items);

  // null = 로딩 중(추가/편집 게이트) · [] = 로드 실패(폴백 목록 + 전 타입 JSON 모드).
  const [typeDefs, setTypeDefs] = useState<EquipmentTypeDef[] | null>(null);
  useEffect(() => {
    let cancelled = false;
    fetchTypeDefs()
      .then((defs) => {
        if (!cancelled) setTypeDefs(defs);
      })
      .catch(() => {
        if (!cancelled) setTypeDefs([]);
      });
    return () => {
      cancelled = true;
    };
  }, []);
  const ready = typeDefs !== null;

  const typeOptions = useMemo(
    () =>
      typeDefs && typeDefs.length > 0
        ? typeDefs.map((d) => d.equipment_type)
        : FALLBACK_EQUIPMENT_TYPES,
    [typeDefs],
  );
  const typeFields = useMemo(() => {
    const entries = (typeDefs ?? [])
      .filter((d) => d.schema != null)
      .map((d) => [d.equipment_type, specFieldsOf(d.schema)] as const)
      .filter(([, fields]) => fields.length > 0);
    return Object.fromEntries(entries) as Record<string, SpecFieldDef[]>;
  }, [typeDefs]);

  const formSchema = useMemo(
    () =>
      z
        .object({
          name: z.string().trim().min(1, t('equipments.validation.nameRequired')),
          equipment_type: z.string().min(1),
          specs: z.record(z.string(), z.union([z.string(), z.boolean()])),
          propertiesJson: z.string(),
          capabilities: z.array(z.string()),
          organization_id: z.string(),
          manufacturer_id: z.string(),
        })
        .superRefine((values, ctx) => {
          const fields = typeFields[values.equipment_type];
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
          const raw = values.propertiesJson;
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
              path: ['propertiesJson'],
              message: t('equipments.validation.propertiesJson'),
            });
          }
        }),
    [t, typeFields],
  );

  const form = useForm<FormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // 편집 진입 시점의 원본 properties/타입 — 스키마 밖 키 보존과 "원래 타입으로
  // 되돌아오면 원본 값 복원" 시딩의 기준. 다른 타입으로 바꾸면 빈 기반을 쓴다.
  const [original, setOriginal] = useState<{
    type: string | null;
    props: Record<string, unknown>;
  }>({ type: null, props: {} });
  // 편집 진입 시점 원본 — 폼이 못 읽는 비문자열 항목 보존(TASK-058D 규칙).
  const [originalCapabilities, setOriginalCapabilities] = useState<unknown>(null);
  const capabilityOptions = useCapabilityOptions('equipment');
  const baseFor = useCallback(
    (type: string) => (type === original.type ? original.props : {}),
    [original],
  );

  const resetForm = useCallback(
    (data: Equipment | null) => {
      // 서버 저장값을 그대로 쓴다 — 목록 밖 타입을 기본값으로 강제 변환하면
      // 이름만 고친 저장이 타입/제원을 재작성한다(058C 리뷰 반영).
      const type = data?.equipment_type ?? typeOptions[0];
      const props =
        data?.properties && typeof data.properties === 'object' && !Array.isArray(data.properties)
          ? (data.properties as Record<string, unknown>)
          : {};
      setOriginal({ type: data ? type : null, props });
      setOriginalCapabilities(data?.capabilities ?? null);
      const fields = typeFields[type];
      form.reset({
        name: data?.name ?? '',
        equipment_type: type,
        specs: fields ? seedSpecValues(fields, props) : {},
        propertiesJson: JSON.stringify(props, null, 2),
        capabilities: asStringArray(data?.capabilities),
        organization_id: data?.organization_id ?? '',
        manufacturer_id: data?.manufacturer_id ?? '',
      });
    },
    [form, typeFields, typeOptions],
  );
  const edit = useCrudEditDialog<Equipment, UpsertEquipment>(crud, resetForm);
  const orgs = useOrganizations();
  const orgFilter = useOrganizationFilter(crud);
  const orgLabel = useOrganizationLabel(orgs.byId);
  const grid = useCrudGridModels(crud);

  const { patchFilter } = crud;
  const onNameFilterChange = useDebouncedCallback((value: string) => {
    patchFilter('name', value);
  });

  const currentType = useWatch({ control: form.control, name: 'equipment_type' });
  const activeFields = typeFields[currentType];
  // 편집 중인 행의 타입이 서버 목록에 없어도(레거시/API 유래) 보이고 유지되게.
  const selectOptions = useMemo(
    () =>
      original.type && !typeOptions.includes(original.type)
        ? [...typeOptions, original.type]
        : typeOptions,
    [typeOptions, original.type],
  );

  // 좌 452 px — 이름과 타입만. 등록일은 상세 속성으로 옮겼다.
  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('equipments.columns.name'), flex: 1, minWidth: 150 },
      {
        field: 'equipment_type',
        headerName: t('equipments.columns.type'),
        width: 130,
        renderCell: (params) => (
          <Chip
            size="small"
            variant="outlined"
            label={t(`equipments.types.${String(params.value)}`, {
              defaultValue: String(params.value),
            })}
          />
        ),
      },
    ],
    [t],
  );

  /**
   * 선택 설비의 제원 속성 — 타입 스키마(`GET /equipment-types`)가 라벨과 순서를
   * 정한다. 스키마 없는 타입은 저장된 키를 그대로 보여준다: 폼이 JSON 폴백으로
   * 편집하는 값이라 화면에서만 사라지면 "저장이 안 됐다"로 읽힌다.
   */
  const selectedSpecs = useMemo(() => {
    if (!selected) return [];
    const props =
      selected.properties && typeof selected.properties === 'object' && !Array.isArray(selected.properties)
        ? (selected.properties as Record<string, unknown>)
        : {};
    const fields = typeFields[selected.equipment_type];
    const render = (value: unknown) =>
      typeof value === 'boolean'
        ? t(value ? 'equipments.detail.on' : 'equipments.detail.off')
        : value === null || value === undefined || value === ''
          ? '—'
          : String(value);
    if (fields) {
      return fields.map((f) => ({
        label: t(`equipments.props.${f.key}`, { defaultValue: f.title ?? f.key }),
        value: render(props[f.key]),
      }));
    }
    return Object.entries(props).map(([key, value]) => ({ label: key, value: render(value) }));
  }, [selected, typeFields, t]);

  const onSubmit = form.handleSubmit(async (values) => {
    const fields = typeFields[values.equipment_type];
    const body: UpsertEquipment = {
      name: values.name,
      equipment_type: values.equipment_type,
      properties: fields
        ? specsToProperties(fields, values.specs, baseFor(values.equipment_type))
        : values.propertiesJson.trim()
          ? (JSON.parse(values.propertiesJson) as Record<string, unknown>)
          : {},
      capabilities: mergeCapabilities(originalCapabilities, values.capabilities),
      organization_id: values.organization_id || null,
      manufacturer_id: values.manufacturer_id || null,
    };
    await edit.submit(body);
  });

  return (
    <Box sx={{ p: 2, height: '100%', boxSizing: 'border-box' }}>
      <MasterDetailLayout
        placeholder={{
          title: t('equipments.detail.placeholderTitle'),
          description: t('equipments.detail.placeholderDescription'),
        }}
        list={
          <CrudTable
            title={t('equipments.title')}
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
              <>
                <TextField
                  size="small"
                  placeholder={t('equipments.filterPlaceholder')}
                  onChange={(e) => onNameFilterChange(e.target.value.trim())}
                />
                <OrganizationFilter
                  organizations={orgs.organizations}
                  value={orgFilter.value}
                  onChange={orgFilter.onChange}
                />
              </>
            }
            onAdd={canWrite && ready ? edit.openCreate : undefined}
            onEdit={canWrite && ready ? (id) => void edit.openEdit(id) : undefined}
            onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
          />
        }
        detail={
          selected ? (
            <MasterDetailShell
              title={selected.name}
              titleAdornment={
                <Chip
                  size="small"
                  variant="outlined"
                  label={t(`equipments.types.${selected.equipment_type}`, {
                    defaultValue: selected.equipment_type,
                  })}
                />
              }
              onEdit={
                canWrite && ready ? () => void edit.openEdit(selected.id) : undefined
              }
              attributes={[
                {
                  label: t('organizations.field.label'),
                  value: orgLabel(selected.organization_id),
                },
                {
                  label: t('organizations.field.manufacturerLabel'),
                  value: orgLabel(selected.manufacturer_id),
                },
                {
                  label: t('equipments.columns.type'),
                  value: t(`equipments.types.${selected.equipment_type}`, {
                    defaultValue: selected.equipment_type,
                  }),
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
            >
              <Typography variant="subtitle2" sx={{ mb: 1.25 }}>
                {t('equipments.form.specSection')}
              </Typography>
              {selectedSpecs.length > 0 ? (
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

              {/* 시안 우측 본문은 "설비 인스턴스" 목록이지만, 설치 유닛 2-tier 는
                  ui_spec §3.1.1 이 서버 확장 시점으로 명시 이월한 항목이다
                  (자산번호·설치 위치·최근 점검 모두 계약에 없다). 자리를 비워
                  두는 대신 왜 없는지를 적는다. */}
              <Alert severity="info" icon={false} sx={{ mt: 2.5, py: 0.5 }}>
                <Typography variant="caption">{t('equipments.detail.instancesDeferred')}</Typography>
              </Alert>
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
          name="manufacturer_id"
          control={form.control}
          render={({ field }) => (
            <ManufacturerSelect
              organizations={orgs.organizations}
              value={field.value}
              onChange={(value) => field.onChange(value ?? '')}
            />
          )}
        />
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
              onChange={(_, value) => field.onChange(normalizeChips(value))}
              renderTags={(value, getTagProps) =>
                value.map((option, index) => (
                  <Chip label={option} size="small" {...getTagProps({ index })} key={option} />
                ))
              }
              renderInput={(params) => (
                <TextField
                  {...params}
                  label={t('equipments.form.capabilities')}
                  helperText={t('equipments.form.capabilitiesHelp')}
                />
              )}
            />
          )}
        />
        <Controller
          name="equipment_type"
          control={form.control}
          render={({ field }) => (
            <TextField
              {...field}
              select
              label={t('equipments.form.type')}
              required
              helperText={t('equipments.form.typeHelp')}
              onChange={(e) => {
                field.onChange(e);
                // 타입 전환 = 두 표현(스키마 필드·JSON 폴백) 모두 재시드 —
                // 이전 타입의 제원이 폴백 JSON 에 잔류해 저장되는 누출 차단.
                const type = e.target.value;
                const base = baseFor(type);
                const fields = typeFields[type];
                form.setValue('specs', fields ? seedSpecValues(fields, base) : {});
                form.setValue('propertiesJson', JSON.stringify(base, null, 2));
              }}
            >
              {selectOptions.map((type) => (
                <MenuItem key={type} value={type}>
                  {t(`equipments.types.${type}`, { defaultValue: type })}
                </MenuItem>
              ))}
            </TextField>
          )}
        />

        {/* 타입 제원 섹션 (시안 J3) — 스키마 모드 또는 JSON 폴백. */}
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

        {activeFields ? (
          <SchemaFields<FormValues>
            fields={activeFields}
            control={form.control}
            namePrefix="specs"
            getLabel={(f) => t(`equipments.props.${f.key}`, { defaultValue: f.title ?? f.key })}
            getHelp={(f) => t(`equipments.propHelp.${f.key}`, { defaultValue: '' })}
            getOptionLabel={(f, option) =>
              t(`equipments.propOptions.${f.key}.${option}`, { defaultValue: option })
            }
          />
        ) : (
          <>
            <Alert severity="warning" icon={false} sx={{ py: 0.5 }}>
              <Typography variant="caption">{t('equipments.form.noSchema')}</Typography>
            </Alert>
            <Controller
              name="propertiesJson"
              control={form.control}
              render={({ field, fieldState }) => (
                <TextField
                  {...field}
                  label={t('equipments.form.propertiesJson')}
                  multiline
                  minRows={4}
                  error={!!fieldState.error}
                  helperText={fieldState.error?.message ?? t('equipments.form.propertiesJsonHelp')}
                  slotProps={{ input: { sx: { fontFamily: 'monospace', fontSize: 13 } } }}
                />
              )}
            />
          </>
        )}
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
