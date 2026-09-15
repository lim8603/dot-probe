import { type ReactNode, useEffect, useMemo, useState } from 'react';
import { Controller, useForm, useWatch } from 'react-hook-form';
import { Autocomplete, Box, Chip, Divider, IconButton, Stack, TextField, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { apiClient } from '../../api/client';
import { ApiError, type Paged, type components } from '../../api/types';
import { useAppDispatch } from '../../app/hooks';
import { normalizeChips } from '../../components/chips';
import { Edit as EditIcon, SwapHoriz } from '../../components/icons';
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

type Equipment = components['schemas']['Equipment'];
type EquipmentType = components['schemas']['EquipmentType'];
type UpsertEquipment = components['schemas']['UpsertEquipment'];

interface CardValues {
  name: string;
  organization_id: string;
  capabilities: string[];
  propertiesJson: string;
  ports: EquipmentPort[];
}

function propertiesOf(unit: Equipment): Record<string, unknown> {
  const props = unit.properties;
  return props && typeof props === 'object' && !Array.isArray(props) ? (props as Record<string, unknown>) : {};
}

function valuesOf(unit: Equipment): CardValues {
  return {
    name: unit.name,
    organization_id: unit.organization_id ?? '',
    capabilities: asStringArray(unit.capabilities),
    propertiesJson: JSON.stringify(propertiesOf(unit), null, 2),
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

/** 속성 한 행 — 라벨 왼쪽 96 · 값은 오른쪽 끝을 한 세로선에 맞춘다(규칙 36 · 디자인 4차 M8). */
function CardRow({ label, children }: { label: string; children: ReactNode }) {
  return (
    <Stack direction="row" alignItems="center" spacing={1.5} sx={{ minHeight: 36 }}>
      <Typography sx={{ width: 96, flex: 'none', fontSize: 12.5, color: 'text.secondary' }}>{label}</Typography>
      <Box sx={{ flex: 1, minWidth: 0, display: 'flex', justifyContent: 'flex-end', textAlign: 'right' }}>
        {children}
      </Box>
    </Stack>
  );
}

const RIGHT = { htmlInput: { sx: { textAlign: 'right' } } } as const;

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
  canWrite,
  onSaved,
  onSwapped,
}: {
  unit: Equipment;
  type: EquipmentType;
  canWrite: boolean;
  /** 저장 뒤 서버 행 — 부모가 카드와 목록을 새 값으로 세운다. */
  onSaved: (unit: Equipment) => void;
  /** 타입이 바뀌어 이 목록을 떠났다. */
  onSwapped: () => void;
}) {
  const { t, i18n } = useTranslation('solution');
  const { t: tc } = useTranslation('common');
  const dispatch = useAppDispatch();
  const orgs = useOrganizations();
  const orgLabel = useOrganizationLabel(orgs.byId);
  const capabilityOptions = useCapabilityOptions('equipment');
  const geometry = useMemo(() => parseCellArray(type.ports), [type.ports]);

  const [editing, setEditing] = useState(false);
  const [saving, setSaving] = useState(false);
  const form = useForm<CardValues>({ defaultValues: valuesOf(unit) });
  useEffect(() => {
    form.reset(valuesOf(unit));
    setEditing(false);
  }, [unit, form]);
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
  const iconSx = { width: 28, height: 28 } as const;

  return (
    <Stack sx={{ height: '100%', minHeight: 0 }} data-testid="equipment-unit-card">
      <Stack direction="row" alignItems="center" spacing={0.5} sx={{ px: 2, pt: 1.75, pb: 1.25, flex: 'none' }}>
        <Box sx={{ minWidth: 0, flex: 1 }}>
          <Typography sx={{ fontSize: 11.5, fontWeight: 600, color: 'text.disabled' }}>
            {t('equipments.instances.card.title')}
          </Typography>
          <Typography component="h3" noWrap sx={{ fontSize: 16, fontWeight: 600 }}>
            {unit.name}
          </Typography>
        </Box>
        {canWrite && !editing && (
          <>
            <Tooltip title={t('equipments.instances.swap.action')}>
              <IconButton size="small" aria-label={t('equipments.instances.swap.action')} onClick={() => void openSwap()} sx={iconSx}>
                <SwapHoriz fontSize="small" />
              </IconButton>
            </Tooltip>
            <Tooltip title={t('equipments.instances.card.edit')}>
              <IconButton
                size="small"
                aria-label={t('equipments.instances.card.edit')}
                onClick={() => setEditing(true)}
                data-testid="unit-card-edit"
                sx={iconSx}
              >
                <EditIcon fontSize="small" />
              </IconButton>
            </Tooltip>
          </>
        )}
      </Stack>
      <Divider />

      <Box sx={{ flex: 1, minHeight: 0, overflowY: 'auto', px: 2, py: 1.5 }}>
        <Stack spacing={0.25}>
          <CardRow label={t('equipments.instances.form.name')}>
            {editing ? (
              <Controller
                name="name"
                control={form.control}
                rules={{ validate: (v) => v.trim().length > 0 || t('equipments.validation.nameRequired') }}
                render={({ field, fieldState }) => (
                  <TextField
                    {...field}
                    size="small"
                    fullWidth
                    error={!!fieldState.error}
                    helperText={fieldState.error?.message}
                    slotProps={{ htmlInput: { ...RIGHT.htmlInput, 'aria-label': t('equipments.instances.form.name') } }}
                  />
                )}
              />
            ) : (
              <Typography noWrap>{unit.name}</Typography>
            )}
          </CardRow>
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
                    size="small"
                    options={capabilityOptions}
                    value={field.value}
                    onChange={(_, value) => field.onChange(normalizeChips(value))}
                    renderTags={(value, getTagProps) =>
                      value.map((option, index) => (
                        <Chip label={option} size="small" {...getTagProps({ index })} key={option} />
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
                  <Chip key={cap} label={cap} size="small" variant="outlined" />
                ))}
              </Stack>
            ) : (
              <Typography color="text.disabled">—</Typography>
            )}
          </CardRow>
          <CardRow label={t('equipments.instances.columns.placement')}>
            {placements.length > 0 ? (
              <Typography noWrap title={placements.join(' · ')}>
                {placements.join(' · ')}
              </Typography>
            ) : (
              <Chip size="small" color="warning" variant="outlined" label={t('equipments.instances.unplaced')} />
            )}
          </CardRow>
          <CardRow label={t('equipments.instances.columns.registeredAt')}>
            <Typography color="text.secondary">{new Date(unit.created_at).toLocaleDateString(i18n.language)}</Typography>
          </CardRow>
          <CardRow label={t('equipments.instances.form.propertiesJson')}>
            {editing ? (
              <Controller
                name="propertiesJson"
                control={form.control}
                render={({ field, fieldState }) => (
                  <TextField
                    {...field}
                    size="small"
                    fullWidth
                    multiline
                    minRows={2}
                    error={!!fieldState.error}
                    helperText={fieldState.error?.message}
                    slotProps={{ input: { sx: { fontFamily: 'monospace', fontSize: 12.5 } } }}
                  />
                )}
              />
            ) : Object.keys(props).length > 0 ? (
              <Typography noWrap sx={{ fontFamily: 'monospace', fontSize: 12.5 }} title={JSON.stringify(props)}>
                {JSON.stringify(props)}
              </Typography>
            ) : (
              <Typography color="text.disabled">—</Typography>
            )}
          </CardRow>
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
            form.reset(valuesOf(unit));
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
