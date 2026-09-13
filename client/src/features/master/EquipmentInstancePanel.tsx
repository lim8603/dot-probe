import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { zodResolver } from '@hookform/resolvers/zod';
import { z } from 'zod';
import { Autocomplete, Box, Chip, MenuItem, Stack, TextField, Typography } from '@mui/material';
import type { GridColDef } from '@mui/x-data-grid';
import { useTranslation } from 'react-i18next';
import CrudTable from '../../components/CrudTable/CrudTable';
import CrudEditFormDialog from '../../components/CrudForm/CrudEditFormDialog';
import CrudConfirmDeleteDialog from '../../components/CrudForm/CrudConfirmDeleteDialog';
import BatchCreateDialog from '../../components/master/BatchCreateDialog';
import { useCrudResource } from '../../hooks/useCrudResource';
import { useCrudEditDialog } from '../../hooks/useCrudEditDialog';
import { useCrudGridModels } from '../../hooks/useCrudGridModels';
import { asStringArray, mergeCapabilities, useCapabilityOptions } from './capabilityList';
import { normalizeChips } from '../../components/chips';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizations, useOrganizationLabel } from './useOrganizations';
import { useBatchPrefix } from '../settings/useSettings';
import { useProtocolCatalog } from './useProtocols';
import { formatPortSummary } from './equipmentPorts';
import EquipmentPortsField from '../../components/master/EquipmentPortsField';
import { type EquipmentPort, portsOf, summarizePorts } from '../../components/master/equipmentPortList';

type EquipmentType = components['schemas']['EquipmentType'];
type Equipment = components['schemas']['Equipment'];
type UpsertEquipment = components['schemas']['UpsertEquipment'];

/** `Equipment.placements` 한 항목 — 서버 뷰(0040)가 채운다. */
interface EquipmentPlacement {
  solution_id: string;
  solution_name: string;
  map_id: string;
  lifecycle: string;
}
function placementsOf(unit: Equipment): EquipmentPlacement[] {
  if (!Array.isArray(unit.placements)) return [];
  return unit.placements.filter(
    (p): p is EquipmentPlacement =>
      typeof p === 'object' &&
      p !== null &&
      typeof (p as EquipmentPlacement).solution_name === 'string' &&
      typeof (p as EquipmentPlacement).lifecycle === 'string',
  );
}

interface InstanceFormValues {
  name: string;
  /** 타입 교체 — 편집에서만 바뀐다. 같은 종류의 실제 모델만 후보(범용은 후보가 아니다). */
  type_id: string;
  /** 조직 라벨 — **개체에만** 붙는다(타입은 벤더 카탈로그, ADR-030). */
  organization_id: string;
  /** 선언 능력 — 카탈로그 제안 + `x-` 벤더 확장 (ADR-038, 판정은 (로봇×설비) 쌍). */
  capabilities: string[];
  /** 이 한 대에만 해당하는 값 (자유 JSON, 선택). 공유 제원은 타입이 든다. */
  propertiesJson: string;
  /** 개체가 소유하는 포트(ADR-066 Amendment 2) — 편집에서만 보낸다(생성은 서버가 타입 배열로 채운다). */
  ports: EquipmentPort[];
}

const EMPTY_FORM: InstanceFormValues = {
  name: '',
  type_id: '',
  organization_id: '',
  capabilities: [],
  propertiesJson: '{}',
  ports: [],
};

/**
 * 설비 개체(설치 유닛) 하위 목록 — 선택된 타입으로 등록된 개체만 보인다
 * (`type_id` 필터). Pattern B 의 인스턴스 tier (ADR-062 ②).
 *
 * 부모(EquipmentsView)가 `key={type.id}` 로 렌더하므로 타입을 바꾸면 이 패널이
 * 재마운트되고 `useCrudResource` 의 초기 필터가 새 type_id 로 고정된다.
 *
 * 개체는 **여기서만 만든다** — 레이아웃 편집기는 등록된 개체를 골라 놓기만
 * 한다(Master #182 "기준정보는 AppShell, 편집기는 배치"). 「설치 위치」는 서버
 * `placements`(어느 솔루션 도면이 이 개체를 가리키는가)이고, 「미배치」 필터는
 * 그 그림자 `placed=false` 다(S3). 「타입 교체」(벤더 확정)는 편집 다이얼로그의
 * 타입 선택 — 배치·포트·직접통신은 배치가 개체를 가리키므로 바뀌지 않는다.
 *
 * 디자인 A(#188~#191): 개체 추가 = **일괄 다이얼로그**(자산번호 접두어 기본값은 전역 설정 ·
 * 설비는 시리얼 컬럼이 없어 `name` 을 채번한다) · 패널 머리에 타입 포트 배열 요약(「2포트 · 1×2」).
 *
 * **포트는 개체가 소유한다**(ADR-066 Amendment 2 · 4 · ADR-063 Amendment 1): 등록 때 타입
 * 배열이 채우고, 편집 다이얼로그의 포트 절에서 별칭 · 단 · **방향 · 오프셋 · 규약** · 통신 ID ·
 * 「사용」 · 가감을 정한다 — 포트가 **무엇인가**는 전부 여기 있다. 표의 「포트」 열은
 * 「n포트 · 비활성 m」이고 타입 배열과 어긋나면 그 사실만 말한다(개체 목록이 정본). 카드형 상세
 * (편집 토글 · 저장 막대)는 TASK-180 S9.
 */
export default function EquipmentInstancePanel({
  type,
  canWrite,
}: {
  type: EquipmentType;
  canWrite: boolean;
}) {
  const { t, i18n } = useTranslation('solution');
  const crud = useCrudResource<Equipment, UpsertEquipment>('equipments', {
    filters: { type_id: type.id },
  });
  const grid = useCrudGridModels(crud);
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const capabilityOptions = useCapabilityOptions('equipment');
  const unplacedOnly = crud.query.filters.placed === 'false';
  const [batchOpen, setBatchOpen] = useState(false);
  const defaultPrefix = useBatchPrefix('equipment');
  const portSummary = formatPortSummary(type.ports, t);

  // 타입 교체 후보 — 같은 종류의 실제 모델(범용 제외). 다이얼로그를 열 때마다 최신.
  const [swapCandidates, setSwapCandidates] = useState<EquipmentType[]>([]);
  useEffect(() => {
    let alive = true;
    void apiClient
      .get<{ items: EquipmentType[] }>(
        `/equipment-types?page=0&page_size=100&sort=name:asc&filter[kind]=${encodeURIComponent(type.kind)}&filter[is_system]=false`,
      )
      .then((paged) => {
        if (alive) setSwapCandidates(paged.items);
      })
      .catch(() => {
        if (alive) setSwapCandidates([]);
      });
    return () => {
      alive = false;
    };
  }, [type.kind]);

  // 폼이 편집하지 못하는 비문자열 능력 항목은 저장 시 원본을 보존한다(058D 리뷰).
  const [originalCapabilities, setOriginalCapabilities] = useState<unknown>(null);
  const [editing, setEditing] = useState(false);

  const formSchema = useMemo(
    () =>
      z
        .object({
          name: z.string().trim().min(1, t('equipments.validation.nameRequired')),
          type_id: z.string(),
          organization_id: z.string(),
          capabilities: z.array(z.string()),
          propertiesJson: z.string(),
          ports: z.array(z.custom<EquipmentPort>()),
        })
        .superRefine((values, ctx) => {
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
    [t],
  );
  const form = useForm<InstanceFormValues>({
    resolver: zodResolver(formSchema),
    defaultValues: EMPTY_FORM,
  });

  // 포트의 규약 후보 = 표준 템플릿 + **폼이 고른 조직**의 규약. 조직을 바꾸면 후보도
  // 바뀌므로 저장본이 아니라 폼 값을 따른다(서버는 다른 조직의 규약을 422 로 거절한다).
  const formOrganizationId = useWatch({ control: form.control, name: 'organization_id' });
  const protocolCatalog = useProtocolCatalog(formOrganizationId || null);

  const resetForm = useCallback(
    (data: Equipment | null) => {
      const props =
        data?.properties && typeof data.properties === 'object' && !Array.isArray(data.properties)
          ? data.properties
          : {};
      setOriginalCapabilities(data?.capabilities ?? null);
      setEditing(data !== null);
      form.reset({
        name: data?.name ?? '',
        type_id: data?.type_id ?? type.id,
        organization_id: data?.organization_id ?? '',
        capabilities: asStringArray(data?.capabilities),
        propertiesJson: JSON.stringify(props, null, 2),
        ports: portsOf(data?.ports),
      });
    },
    [form, type.id],
  );
  const edit = useCrudEditDialog<Equipment, UpsertEquipment>(crud, resetForm);

  const columns: GridColDef[] = useMemo(
    () => [
      { field: 'name', headerName: t('equipments.instances.columns.name'), flex: 1, minWidth: 150 },
      {
        // 「설치 위치」 = 이 개체를 가리키는 도면(솔루션 · 라이프사이클). 없으면 「미배치」.
        field: 'placements',
        headerName: t('equipments.instances.columns.placement'),
        flex: 1,
        minWidth: 140,
        sortable: false,
        renderCell: (params) => {
          const placements = placementsOf(params.row as Equipment);
          if (placements.length === 0) {
            return (
              <Chip
                size="small"
                color="warning"
                variant="outlined"
                label={t('equipments.instances.unplaced')}
                sx={{ height: 22, fontSize: 11.5 }}
              />
            );
          }
          const first = placements[0];
          return (
            <Stack sx={{ minWidth: 0 }}>
              <Typography variant="body2" noWrap>
                {first.solution_name}
              </Typography>
              <Typography variant="caption" color="text.secondary" noWrap>
                {t(`solutions.lifecycle.${first.lifecycle}`, first.lifecycle)}
                {placements.length > 1
                  ? ` · ${t('equipments.instances.morePlacements', { count: placements.length - 1 })}`
                  : ''}
              </Typography>
            </Stack>
          );
        },
      },
      {
        // 「포트」 = 개체 소유 목록 요약. 타입 배열과 개수가 다르면 그 사실을 칩으로 덧붙인다.
        field: 'ports',
        headerName: t('equipments.instances.columns.ports'),
        width: 118,
        sortable: false,
        renderCell: (params) => {
          const unit = params.row as Equipment;
          return (
            <Stack direction="row" alignItems="center" spacing={0.5} sx={{ minWidth: 0 }}>
              <Typography variant="body2" noWrap>
                {summarizePorts(portsOf(unit.ports), t)}
              </Typography>
              {unit.ports_mismatch && (
                <Chip
                  size="small"
                  color="warning"
                  variant="outlined"
                  label={t('equipments.instances.ports.mismatchShort')}
                  sx={{ height: 20, fontSize: 11 }}
                />
              )}
            </Stack>
          );
        },
      },
      {
        field: 'organization_id',
        headerName: t('equipments.instances.columns.organization'),
        width: 140,
        sortable: false,
        valueFormatter: (value: string | null) => orgLabel(value),
      },
      {
        field: 'created_at',
        headerName: t('equipments.instances.columns.registeredAt'),
        width: 150,
        valueFormatter: (value: string) => new Date(value).toLocaleDateString(i18n.language),
      },
    ],
    [t, i18n.language, orgLabel],
  );

  const onSubmit = form.handleSubmit(async (values) => {
    const body: UpsertEquipment = {
      name: values.name,
      // 생성은 이 패널의 타입, 편집은 폼의 선택(타입 교체).
      type_id: values.type_id || type.id,
      properties: values.propertiesJson.trim()
        ? (JSON.parse(values.propertiesJson) as Record<string, unknown>)
        : {},
      capabilities: mergeCapabilities(originalCapabilities, values.capabilities),
      organization_id: values.organization_id || null,
      // 생성은 `ports` 를 빼서 서버가 타입 배열로 채우게 한다; 편집은 목록을 통째로 보낸다.
      ...(editing ? { ports: values.ports } : {}),
    };
    await edit.submit(body);
  });

  // 타입 교체 후보 목록: 현재 타입(범용이어도)을 맨 위에 두어 "그대로" 가 항상 가능하다.
  const swapOptions = useMemo(() => {
    const seen = new Set<string>();
    const list: EquipmentType[] = [];
    for (const candidate of [type, ...swapCandidates]) {
      if (seen.has(candidate.id)) continue;
      seen.add(candidate.id);
      list.push(candidate);
    }
    return list;
  }, [type, swapCandidates]);

  return (
    <Box>
      <Stack direction="row" alignItems="center" spacing={1}>
        <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
          {t('equipments.instances.title')}
        </Typography>
        <Chip
          size="small"
          label={crud.total}
          color="primary"
          variant="outlined"
          sx={{ height: 20, fontSize: 11.5, fontWeight: 700 }}
        />
        {/* 「포트」 = 타입의 포트 배열 요약 — 배치 시 포트가 이 배열대로 생긴다(ADR-066). */}
        <Chip
          size="small"
          variant="outlined"
          label={portSummary ?? t('equipments.ports.none')}
          sx={{ height: 20, fontSize: 11.5, color: portSummary ? 'text.secondary' : 'text.disabled' }}
        />
        <Box sx={{ flex: 1 }} />
        {/* 「전체 | 미배치」 — 서버 `placed` 그림자 필터(0041). */}
        <Chip
          size="small"
          label={t('equipments.instances.filterAll')}
          color={unplacedOnly ? 'default' : 'primary'}
          variant={unplacedOnly ? 'outlined' : 'filled'}
          onClick={() => crud.patchFilter('placed', '')}
          sx={{ height: 22, fontSize: 11.5 }}
        />
        <Chip
          size="small"
          label={t('equipments.instances.filterUnplaced')}
          color={unplacedOnly ? 'primary' : 'default'}
          variant={unplacedOnly ? 'filled' : 'outlined'}
          onClick={() => crud.patchFilter('placed', 'false')}
          sx={{ height: 22, fontSize: 11.5 }}
        />
      </Stack>
      <CrudTable
        columns={columns}
        rows={crud.items}
        rowCount={crud.total}
        loading={crud.loading}
        {...grid}
        onAdd={canWrite ? () => setBatchOpen(true) : undefined}
        onEdit={canWrite ? (id) => void edit.openEdit(id) : undefined}
        onDelete={canWrite ? (id) => void edit.openDelete(id) : undefined}
      />

      <BatchCreateDialog
        // 설정이 늦게 오면 접두어 기본값이 첫 렌더에 없다 — 값이 바뀌면 다시 세운다.
        key={defaultPrefix ?? ''}
        open={batchOpen}
        onClose={() => setBatchOpen(false)}
        onCreated={() => crud.refresh()}
        resource="equipments"
        ownerKey="type_id"
        ownerId={type.id}
        ownerName={type.name}
        defaultPrefix={defaultPrefix}
        noun="asset"
      />

      <CrudEditFormDialog
        edit={edit}
        createTitle={t('equipments.instances.form.createTitle', { type: type.name })}
        editTitle={t('equipments.instances.form.editTitle')}
        onSubmit={(e) => void onSubmit(e)}
      >
        <Controller
          name="name"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('equipments.instances.form.name')}
              required
              error={!!fieldState.error}
              helperText={fieldState.error?.message ?? t('equipments.instances.form.nameHelp')}
              autoFocus
            />
          )}
        />
        {editing && (
          <Controller
            name="type_id"
            control={form.control}
            render={({ field }) => (
              <TextField
                {...field}
                select
                label={t('equipments.instances.form.typeSwap')}
                helperText={
                  swapOptions.length > 1
                    ? t('equipments.instances.form.typeSwapHelp')
                    : t('equipments.instances.form.typeSwapNone', { kind: type.kind })
                }
              >
                {swapOptions.map((option) => (
                  <MenuItem key={option.id} value={option.id}>
                    {option.name}
                    {option.is_system ? ` ${t('equipments.instances.form.typeSwapGeneric')}` : ''}
                  </MenuItem>
                ))}
              </TextField>
            )}
          />
        )}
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
                  label={t('equipments.instances.form.capabilities')}
                  helperText={t('equipments.instances.form.capabilitiesHelp')}
                />
              )}
            />
          )}
        />
        {editing && (
          <Controller
            name="ports"
            control={form.control}
            render={({ field }) => (
              <EquipmentPortsField
                value={field.value}
                onChange={field.onChange}
                editable
                typePorts={type.ports}
                typeName={type.name}
                protocols={protocolCatalog.protocols}
              />
            )}
          />
        )}
        <Controller
          name="propertiesJson"
          control={form.control}
          render={({ field, fieldState }) => (
            <TextField
              {...field}
              label={t('equipments.instances.form.propertiesJson')}
              multiline
              minRows={3}
              error={!!fieldState.error}
              helperText={
                fieldState.error?.message ?? t('equipments.instances.form.propertiesJsonHelp')
              }
              slotProps={{ input: { sx: { fontFamily: 'monospace', fontSize: 13 } } }}
            />
          )}
        />
      </CrudEditFormDialog>

      <CrudConfirmDeleteDialog edit={edit} />
    </Box>
  );
}
