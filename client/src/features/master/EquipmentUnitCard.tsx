import { useCallback, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { Autocomplete, Box, Button, Chip, Divider, IconButton, Stack, TextField, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import { ApiError, type Paged, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { normalizeChips } from '../../components/chips';
import SchemaFields from '../../components/CrudForm/SchemaFields';
import type { SpecFieldDef, SpecValues } from '../../components/CrudForm/schemaSpec';
import { SPEC_NUMBER_RE } from '../../components/CrudForm/schemaSpec';
import { Close } from '../../components/icons';
import { CardRow } from '../../components/master/CardRow';
import EditToggleBar from '../../components/master/EditToggleBar';
import EquipmentPortsField from '../../components/master/EquipmentPortsField';
import TypeSwapDialog, { type SwapOption } from '../../components/master/TypeSwapDialog';
import { parseCellArray } from '../../components/master/cellArray';
import { type EquipmentPort, portsOf } from '../../components/master/equipmentPortList';
import { notificationEnqueued } from '../ui/uiSlice';
import { asStringArray, mergeCapabilities, useCapabilityOptions } from './capabilityList';
import { formatPortSummary } from './equipmentPorts';
import { OrganizationSelect } from './OrganizationField';
import { useOrganizationLabel, useOrganizations } from './useOrganizations';
import { useProtocolCatalog } from './useProtocols';
import { MONO_FONT } from '../../theme/theme';
import { fs } from '../../theme/tokens';
import { formatDate } from '../../lib/dateFormat';
import { formatSpecValue, specLabel } from './equipmentSpec';

type Equipment = components['schemas']['Equipment'];
type EquipmentType = components['schemas']['EquipmentType'];
type UpsertEquipment = components['schemas']['UpsertEquipment'];

interface CardValues {
  name: string;
  organization_id: string;
  capabilities: string[];
  /** 종류 스키마 칸의 값(숫자 · 선택 = 문자열, 스위치 = boolean) — 빈 값 = 타입 값을 따른다. */
  specs: SpecValues;
  /** 스키마 밖 키만 — 원문 JSON(없으면 `{}`). */
  propertiesJson: string;
  ports: EquipmentPort[];
}

function propertiesOf(unit: Equipment): Record<string, unknown> {
  const props = unit.properties;
  return props && typeof props === 'object' && !Array.isArray(props) ? (props as Record<string, unknown>) : {};
}

/** 개체 속성 = 타입 제원의 덮어쓰기 — 스키마 칸은 폼으로, 나머지 키만 JSON 칸에 남는다(F16). */
function valuesOf(unit: Equipment, fields: SpecFieldDef[], typeSpec: Record<string, unknown>): CardValues {
  const props = propertiesOf(unit);
  const specs: SpecValues = {};
  const rest: Record<string, unknown> = { ...props };
  for (const f of fields) {
    const v = props[f.key];
    delete rest[f.key];
    // 스위치는 빈 값이 없다 — 개체 값이 없으면 타입 값을 보인다(저장은 바뀔 때만 싣는다).
    if (f.kind === 'boolean') specs[f.key] = typeof v === 'boolean' ? v : typeSpec[f.key] === true;
    else specs[f.key] = v == null ? '' : String(v);
  }
  return {
    name: unit.name,
    organization_id: unit.organization_id ?? '',
    capabilities: asStringArray(unit.capabilities),
    specs,
    propertiesJson: JSON.stringify(rest, null, 2),
    ports: portsOf(unit.ports),
  };
}

/** `Equipment.placements` 의 도면 이름들 — 서버 뷰(0040)가 채운다. 모양이 어긋나면 빈 목록. */
function placementNames(unit: Equipment): string[] {
  if (!Array.isArray(unit.placements)) return [];
  return unit.placements.flatMap((p) =>
    typeof p === 'object' && p !== null && typeof (p as { solution_name?: unknown }).solution_name === 'string'
      ? [(p as { solution_name: string }).solution_name]
      : [],
  );
}


/**
 * 「설비 속성」 카드 — 설비 페이지 세 칸의 오른쪽(Master #201 「설비만 세 칸」 · 7차 Master
 * 스케치 · 디자인 4차 M8 · M13 · 🧭 2026-09-15). 고른 **개체 하나**만 든다 — 타입의 값은
 * 가운데 칸의 타입 머리에 있다.
 *
 * 읽기로 열리고 머리의 「편집」(아이콘)이 값을 푼다(규칙 13). 편집 다이얼로그는 은퇴했다.
 * 포트 절은 타입 추가 · 편집기와 같은 조각이고, 포트의 **수**는 타입이 정한다(ADR-066 결정 4).
 * 「타입 교체」는 머리 아이콘 → 공통 교체 다이얼로그(로봇 · 운반물과 같은 꼴 · ADR-069).
 */
export default function EquipmentUnitCard({
  unit,
  type,
  fields = [],
  canWrite,
  onClose,
  onSaved,
  onSwapped,
}: {
  unit: Equipment;
  type: EquipmentType;
  /** 타입 종류의 제원 스키마 칸 — 개체 속성도 같은 칸 · 같은 단위로 읽고 고친다(F16). */
  fields?: SpecFieldDef[];
  canWrite: boolean;
  /** 카드를 닫는다(개체 선택 해제) — 세 칸 · 드로어 모두. */
  onClose: () => void;
  /** 저장 뒤 서버 행 — 부모가 카드와 목록을 새 값으로 세운다. */
  onSaved: (unit: Equipment) => void;
  /** 타입이 바뀌어 이 목록을 떠났다. */
  onSwapped: () => void;
}) {
  const { t } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const capabilityOptions = useCapabilityOptions('equipment');
  const geometry = useMemo(() => parseCellArray(type.ports), [type.ports]);
  const typeSpec = useMemo(() => propertiesOf({ properties: type.spec } as Equipment), [type.spec]);
  // 개체 속성은 덮어쓰기라 필수 칸이 없다(빈 값 = 타입 값).
  const unitFields = useMemo(() => fields.map((f) => ({ ...f, required: false })), [fields]);
  const initial = useCallback(() => valuesOf(unit, unitFields, typeSpec), [unit, unitFields, typeSpec]);

  const [editing, setEditing] = useState(false);
  const [saving, setSaving] = useState(false);
  const form = useForm<CardValues>({ defaultValues: initial() });
  useEffect(() => {
    form.reset(initial());
    setEditing(false);
  }, [initial, form]);
  // 포트의 규약 후보 = 표준 템플릿 + **폼이 고른 조직**의 규약(서버는 다른 조직의 규약을 422 로 거절한다).
  const formOrganizationId = useWatch({ control: form.control, name: 'organization_id' });
  const protocolCatalog = useProtocolCatalog(formOrganizationId || null);

  const fail = (error: unknown) => {
    if (error instanceof ApiError && error.status === 412) {
      dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
      return;
    }
    const detail = error instanceof Error ? error.message : String(error);
    dispatch(notificationEnqueued(tc('crud.failed', { detail }), 'error'));
  };

  const save = form.handleSubmit(async (values) => {
    let properties: Record<string, unknown> = {};
    if (values.propertiesJson.trim()) {
      try {
        const parsed: unknown = JSON.parse(values.propertiesJson);
        if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) throw new Error('not an object');
        properties = parsed as Record<string, unknown>;
      } catch {
        form.setError('propertiesJson', { message: t('equipments.validation.propertiesJson') });
        return;
      }
    }
    const original = propertiesOf(unit);
    for (const f of unitFields) {
      const v = values.specs[f.key];
      if (f.kind === 'boolean') {
        // 원래 개체 값이 있었거나 타입 값과 다를 때만 싣는다 — 안 건드린 스위치가 덮어쓰기가 되지 않게.
        if (typeof original[f.key] === 'boolean' || v !== (typeSpec[f.key] === true)) properties[f.key] = v === true;
        continue;
      }
      const text = typeof v === 'string' ? v.trim() : '';
      if (!text) continue;
      if (f.kind === 'number' && !SPEC_NUMBER_RE.test(text)) {
        form.setError(`specs.${f.key}`, { message: t('equipments.validation.specNumber') });
        return;
      }
      properties[f.key] = f.kind === 'number' ? Number(text) : text;
    }
    setSaving(true);
    try {
      // 낙관적 잠금: 카드가 보여 준 행과 서버 행이 같을 때만 그 ETag 로 쓴다(타입 카드와 같은 뜻).
      const { data, etag } = await apiClient.getWithMeta<Equipment>(`/equipments/${unit.id}`);
      if (data.updated_at !== unit.updated_at) {
        dispatch(notificationEnqueued(tc('crud.conflictTitle'), 'warning'));
        onSaved(data);
        return;
      }
      const body: UpsertEquipment = {
        name: values.name.trim(),
        type_id: unit.type_id,
        properties,
        capabilities: mergeCapabilities(unit.capabilities, values.capabilities),
        organization_id: values.organization_id || null,
        ports: values.ports,
      };
      const updated = await apiClient.put<Equipment>(`/equipments/${unit.id}`, body, etag ? { ifMatch: etag } : undefined);
      dispatch(notificationEnqueued(tc('crud.updated'), 'success'));
      onSaved(updated);
    } catch (error) {
      fail(error);
    } finally {
      setSaving(false);
    }
  });

  // 「타입 교체」 — 후보 = 같은 종류의 실제 모델(범용 제외). 열 때 한 번 읽는다.
  const [swapOpen, setSwapOpen] = useState(false);
  const [swapOptions, setSwapOptions] = useState<SwapOption[]>([]);
  const [swapBusy, setSwapBusy] = useState(false);
  const openSwap = async () => {
    setSwapOpen(true);
    setSwapOptions([]);
    try {
      const page = await apiClient.get<Paged<EquipmentType>>(
        `/equipment-types?page=0&page_size=100&sort=name:asc&filter[kind]=${encodeURIComponent(type.kind)}&filter[is_system]=false`,
      );
      setSwapOptions(
        page.items
          .filter((candidate) => candidate.id !== type.id)
          .map((candidate) => ({
            id: candidate.id,
            name: candidate.name,
            meta: formatPortSummary(candidate.ports, t) ?? undefined,
          })),
      );
    } catch (error) {
      fail(error);
    }
  };
  const applySwap = async (typeId: string) => {
    setSwapBusy(true);
    try {
      const { data, etag } = await apiClient.getWithMeta<Equipment>(`/equipments/${unit.id}`);
      // 포트는 새 타입의 칸을 따른다 — 같은 키의 값은 서버가 잇는다(ADR-066 결정 4 · TASK-185 D4).
      const body: UpsertEquipment = {
        name: data.name,
        type_id: typeId,
        properties: propertiesOf(data),
        capabilities: data.capabilities,
        organization_id: data.organization_id ?? null,
      };
      await apiClient.put<Equipment>(`/equipments/${unit.id}`, body, etag ? { ifMatch: etag } : undefined);
      const target = swapOptions.find((o) => o.id === typeId)?.name ?? typeId;
      dispatch(notificationEnqueued(t('equipments.instances.swap.done', { name: unit.name, type: target }), 'success'));
      setSwapOpen(false);
      onSwapped();
    } catch (error) {
      fail(error);
    } finally {
      setSwapBusy(false);
    }
  };

  const placements = placementNames(unit);
  const capabilities = asStringArray(unit.capabilities);
  const props = propertiesOf(unit);
  const fieldOf = (key: string) => unitFields.find((f) => f.key === key);
  const extraKeys = Object.keys(props).filter((key) => !fieldOf(key));
  return (
    <Stack sx={{ height: '100%', minHeight: 0 }} data-testid="equipment-unit-card">
      <Stack direction="row" alignItems="baseline" spacing={1} sx={{ px: 2, pt: 1.75, pb: 1.25, flex: 'none' }}>
        <Typography variant="h5" component="h2" sx={{ flex: 1 }}>
          {t('equipments.instances.card.title')}
        </Typography>
        <Typography variant="caption" color="text.secondary" noWrap sx={{ minWidth: 0 }}>
          {type.name}
        </Typography>
        <Tooltip title={tc('action.close')}>
          <IconButton aria-label={tc('action.close')} onClick={onClose} sx={{ alignSelf: 'center', mr: -0.75 }}>
            <Close fontSize="small" />
          </IconButton>
        </Tooltip>
      </Stack>
      <Divider />
      {/* 개체 머리 = 이름 + 회색 외곽선 글자 버튼(규칙 38 · 디자인 답 7ⓔ). 편집 중에는 이름이 입력으로 풀린다. */}
      <Stack direction="row" alignItems="center" spacing={1} sx={{ px: 2, pt: 1.5, flex: 'none' }}>
        {editing ? (
          <Controller
            name="name"
            control={form.control}
            rules={{ validate: (v) => v.trim().length > 0 || t('equipments.validation.nameRequired') }}
            render={({ field, fieldState }) => (
              <TextField
                {...field}
                fullWidth
                error={!!fieldState.error}
                helperText={fieldState.error?.message}
                slotProps={{ htmlInput: { 'aria-label': t('equipments.instances.form.name') } }}
              />
            )}
          />
        ) : (
          <Typography component="h3" variant="h6" noWrap sx={{ flex: 1, minWidth: 0 }}>
            {unit.name}
          </Typography>
        )}
        {canWrite && !editing && (
          <>
            <Button variant="outlined" color="inherit" onClick={() => void openSwap()}>
              {t('equipments.instances.swap.action')}
            </Button>
            <Button variant="outlined" color="inherit" onClick={() => setEditing(true)} data-testid="unit-card-edit">
              {t('equipments.instances.card.edit')}
            </Button>
          </>
        )}
      </Stack>

      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', px: 2, py: 1.5 }}>
        <Stack spacing={0.25}>
          <CardRow label={t('equipments.instances.columns.organization')}>
            {editing ? (
              <Controller
                name="organization_id"
                control={form.control}
                render={({ field }) => (
                  <OrganizationSelect
                    organizations={orgs.organizations}
                    value={field.value}
                    onChange={(value) => field.onChange(value ?? '')}
                    inRow
                  />
                )}
              />
            ) : (
              <Typography noWrap>{orgLabel(unit.organization_id)}</Typography>
            )}
          </CardRow>
          <CardRow label={t('equipments.instances.columns.capabilities')}>
            {editing ? (
              <Controller
                name="capabilities"
                control={form.control}
                render={({ field }) => (
                  <Autocomplete
                    multiple
                    freeSolo
                    fullWidth
                    options={capabilityOptions}
                    value={field.value}
                    onChange={(_, value) => field.onChange(normalizeChips(value))}
                    renderTags={(value, getTagProps) =>
                      value.map((option, index) => (
                        <Chip label={option} {...getTagProps({ index })} key={option} />
                      ))
                    }
                    renderInput={(params) => (
                      <TextField {...params} slotProps={{ htmlInput: { ...params.inputProps, 'aria-label': t('equipments.instances.columns.capabilities') } }} />
                    )}
                  />
                )}
              />
            ) : capabilities.length > 0 ? (
              <Stack direction="row" spacing={0.5} flexWrap="wrap" useFlexGap justifyContent="flex-end">
                {capabilities.map((cap) => (
                  <Chip key={cap} label={cap} variant="outlined" />
                ))}
              </Stack>
            ) : (
              <Typography color="probe.textFaint">—</Typography>
            )}
          </CardRow>
          <CardRow label={t('equipments.instances.columns.placement')}>
            {placements.length > 0 ? (
              <Typography noWrap title={placements.join(' · ')}>
                {placements.join(' · ')}
              </Typography>
            ) : (
              <Typography color="warning.main">{t('equipments.instances.unplaced')}</Typography>
            )}
          </CardRow>
          <CardRow label={t('equipments.instances.columns.registeredAt')}>
            <Typography color="text.secondary">{formatDate(unit.created_at)}</Typography>
          </CardRow>
          {editing ? (
            <>
              {/* 스키마 칸 = 타입 제원과 같은 칸 · 단위 · 선택지(F16). 비우면 타입 값을 따른다. */}
              <SchemaFields<CardValues>
                layout="row"
                fields={unitFields}
                control={form.control}
                namePrefix="specs"
                getLabel={(f) => specLabel(f, f.key, t)}
                getHelp={(f) => t(`equipments.propHelp.${f.key}`, { defaultValue: '' })}
                getOptionLabel={(f, option) => formatSpecValue(f, f.key, option, t)}
                emptyOption="—"
              />
              {/* 스키마 밖 키만 원문으로 — 있을 때만 선다. */}
              {extraKeys.length > 0 && (
                <CardRow label={t('equipments.instances.form.extraProperties')}>
                  <Controller
                    name="propertiesJson"
                    control={form.control}
                    render={({ field, fieldState }) => (
                      <TextField
                        {...field}
                        fullWidth
                        multiline
                        minRows={2}
                        error={!!fieldState.error}
                        helperText={fieldState.error?.message}
                        slotProps={{
                          htmlInput: { 'aria-label': t('equipments.instances.form.extraProperties') },
                          input: { sx: { fontFamily: MONO_FONT, fontSize: fs.label } },
                        }}
                      />
                    )}
                  />
                </CardRow>
              )}
            </>
          ) : (
            // 읽기는 키마다 한 행 — 라벨 · 단위 · 선택지 낱말은 타입 제원과 같다(규칙 37 · F16).
            Object.entries(props).map(([key, value]) => (
              <CardRow key={key} label={specLabel(fieldOf(key), key, t)}>
                <Typography noWrap>{formatSpecValue(fieldOf(key), key, value, t)}</Typography>
              </CardRow>
            ))
          )}
        </Stack>

        <Box sx={{ mt: 2 }}>
          <Controller
            name="ports"
            control={form.control}
            render={({ field }) => (
              <EquipmentPortsField
                value={field.value}
                onChange={field.onChange}
                editable={editing}
                protocols={protocolCatalog.protocols}
                geometry={geometry}
              />
            )}
          />
        </Box>
      </Box>

      {editing && (
        <EditToggleBar
          onCancel={() => {
            form.reset(initial());
            setEditing(false);
          }}
          onSave={() => void save()}
          saving={saving}
        />
      )}

      <TypeSwapDialog
        open={swapOpen}
        title={t('equipments.instances.swap.title')}
        subtitle={t('equipments.instances.swap.subtitle', { name: unit.name })}
        note={t('equipments.instances.swap.note')}
        emptyText={t('equipments.instances.swap.empty')}
        pickLabel={t('equipments.instances.swap.pick')}
        applyLabel={t('equipments.instances.swap.apply')}
        options={swapOptions}
        busy={swapBusy}
        onClose={() => setSwapOpen(false)}
        onApply={(id) => void applySwap(id)}
      />
    </Stack>
  );
}
