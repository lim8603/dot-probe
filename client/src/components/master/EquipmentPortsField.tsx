import { useState } from 'react';
import { Button, Chip, FormControlLabel, Stack, Switch, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { type components } from '../../api/types';
import { type CellArray, listGeometryOf } from './cellArray';
import { CardRow, CardValue } from './CardRow';
import { type EquipmentPort, directionOf, summarizePorts } from './equipmentPortList';
import { PortDirectionField, PortOffsetField } from './portFields';
import PortLayout from './PortLayout';
import PortProtocolField from './PortProtocolField';

type Protocol = components['schemas']['Protocol'];

/**
 * 설비 개체의 **포트 절** (ADR-066 결정 4 · 5 · ADR-063 Amendment 1) — 개체가 소유하는 포트의
 * 값을 고친다. 포트의 **수와 배치**는 타입이 정한다 — 이 절은 더하거나 지우지 않는다.
 *
 * 표시는 타입 추가 · 편집기와 **같은 조각**이다(`PortLayout` · 디자인 4차 M1 · M6): 타입이
 * 셀 구조면 격자, 아니면 행 목록이고 행 끝 꼬리가 규약을 든다. 고른 포트의 속성은 늘 표시
 * **바로 아래** 한 자리다(M10).
 *
 * 통신 ID 는 **규약 매체가 RF 일 때만** 선다 — IR 은 마주봄이 주소다(ADR-061 · 규칙 24).
 * 읽기에서 고른 포트는 라벨 왼쪽 · 값 오른쪽 행으로 읽는다(규칙 36) — 입력칸은 편집 중에만 선다.
 */
export default function EquipmentPortsField({
  value,
  onChange,
  editable,
  protocols,
  geometry,
}: {
  value: EquipmentPort[];
  onChange: (next: EquipmentPort[]) => void;
  editable: boolean;
  /** 표준 템플릿 + 이 개체 조직의 규약 (`useProtocolCatalog`). */
  protocols: Protocol[];
  /** 개체 타입의 포트 배열 — 칸의 위치를 든다. 키가 맞지 않으면 키 순서의 행 목록으로 그린다. */
  geometry?: CellArray;
}) {
  const { t } = useTranslation('solution');
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  // 여러 개를 골랐으면 값은 **먼저 고른 칸**이 대표로 보인다 — 고친 것은 고른 전부에 간다.
  const selected = value.find((p) => p.id === selectedIds[0]) ?? null;
  const portOf = (id: string) => value.find((p) => p.id === id);
  /** 고른 칸들의 오프셋이 갈리는가 — 갈리면 대표값 대신 「여러 값」이 선다(🧭 2026-09-20 답 2). */
  const offsetMixed =
    selectedIds.length > 1 &&
    new Set(selectedIds.map((id) => JSON.stringify(portOf(id)?.offset ?? null))).size > 1;
  const layout =
    geometry && geometry.cells.length === value.length && geometry.cells.every((c) => portOf(c.id))
      ? geometry
      : listGeometryOf(value.map((p) => p.id));

  const patch = (next: Partial<EquipmentPort>) => {
    if (selectedIds.length === 0) return;
    onChange(value.map((p) => (selectedIds.includes(p.id) ? { ...p, ...next } : p)));
  };

  const protocolOf = (port: EquipmentPort) =>
    port.direct_comm ? protocols.find((p) => p.id === port.direct_comm?.protocol_id) : undefined;
  /** 카탈로그를 못 읽었어도 규약이 붙어 있으면 그 사실은 말한다(이름 대신 축약 id). */
  const protocolName = (port: EquipmentPort) =>
    protocolOf(port)?.name ?? (port.direct_comm ? port.direct_comm.protocol_id.slice(0, 8) : null);
  const usesCommId = (port: EquipmentPort) => protocolOf(port)?.medium === 'RF';

  return (
    <Stack spacing={1} data-testid="equipment-ports">
      <Stack direction="row" alignItems="baseline" spacing={1}>
        <Typography variant="subtitle2" sx={{ flex: 1 }}>
          {t('equipments.instances.ports.title')}
        </Typography>
        {value.length > 0 && (
          <Typography variant="caption" color="text.secondary">
            {summarizePorts(value, t)}
          </Typography>
        )}
      </Stack>

      {value.length === 0 ? (
        <Typography variant="body2" color="probe.textFaint">
          {t('equipments.instances.ports.none')}
        </Typography>
      ) : (
        <PortLayout
          geometry={layout}
          viewOf={(id) => {
            const port = portOf(id);
            return port
              ? { label: port.label, enabled: port.enabled !== false, direction: directionOf(port.direction), offset: port.offset }
              : undefined;
          }}
          selectedIds={selectedIds}
          onSelectionChange={setSelectedIds}
          showHelp={editable}
          tailOf={(id) => {
            const port = portOf(id);
            if (!port) return null;
            const name = protocolName(port);
            const commMissing = usesCommId(port) && !port.comm_id;
            return (
              <Typography
                variant="caption"
                noWrap
                color={commMissing ? 'warning.main' : name ? 'text.primary' : 'probe.textFaint'}
                fontWeight={commMissing ? 700 : 400}
              >
                {commMissing
                  ? `${name ?? ''} · ${t('equipments.instances.ports.commId')} ${t('equipments.instances.ports.commIdMissing')}`
                  : (name ?? t('port.protocolNone'))}
              </Typography>
            );
          }}
          testId="equipment-port-layout"
          rowTestId="equipment-port-row"
        />
      )}

      {value.length > 0 && (
        <Stack direction="row" alignItems="center" spacing={1}>
          <Typography variant="caption" color={selectedIds.length > 0 ? 'primary' : 'text.secondary'} sx={{ flex: 1 }}>
            {selectedIds.length > 0
              ? t('cellArray.selectedCount', { count: selectedIds.length })
              : t('cellArray.noneSelected')}
          </Typography>
          <Button
            variant="outlined"
            color="inherit"
            onClick={() => setSelectedIds(selectedIds.length === value.length ? [] : value.map((p) => p.id))}
          >
            {selectedIds.length === value.length ? t('cellArray.deselect') : t('cellArray.selectAll')}
          </Button>
        </Stack>
      )}

      {selected && !editable && (
        <Stack
          data-testid="equipment-port-selected"
          sx={{ px: 1.5, py: 0.75, borderRadius: 1, border: 1, borderColor: 'divider', bgcolor: 'probe.bgSubtle' }}
        >
          <CardRow label={<Chip color="primary" variant="outlined" label={t('equipments.instances.ports.title')} />}>
            <CardValue dim={false}>
              {selectedIds.length > 1 ? t('cellArray.selectedCount', { count: selectedIds.length }) : selected.id}
            </CardValue>
          </CardRow>
          {selectedIds.length === 1 && (
            <CardRow label={t('equipments.instances.ports.alias')}>
              <CardValue>{selected.label || '—'}</CardValue>
            </CardRow>
          )}
          <CardRow label={t('port.direction')}>
            <CardValue>{t(`port.directionOption.${directionOf(selected.direction)}`)}</CardValue>
          </CardRow>
          <CardRow label={t('port.protocol')}>
            <CardValue>{protocolName(selected) ?? t('port.protocolNone')}</CardValue>
          </CardRow>
          {usesCommId(selected) && (
            <CardRow label={t('equipments.instances.ports.commId')}>
              <CardValue>{selected.comm_id || '—'}</CardValue>
            </CardRow>
          )}
          {(['x', 'y', 'z'] as const).map((axis) => (
            <CardRow key={axis} label={`${t('port.offset')} ${t(`port.offsetAxis.${axis}`)} · mm`}>
              <CardValue>{offsetMixed ? t('cellArray.multipleValues') : (selected.offset?.[axis] ?? '—')}</CardValue>
            </CardRow>
          ))}
          <CardRow label={t('equipments.instances.ports.use')}>
            <CardValue>{t(selected.enabled !== false ? 'port.useOn' : 'port.useOff')}</CardValue>
          </CardRow>
        </Stack>
      )}

      {selected && editable && (
        <Stack
          spacing={1}
          data-testid="equipment-port-selected"
          sx={{ p: 1.25, borderRadius: 1, border: 1, borderColor: 'divider' }}
        >
          <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap>
            <Chip
              label={selectedIds.length > 1 ? t('cellArray.selectedCount', { count: selectedIds.length }) : selected.id}

            />
            {/* 별칭은 한꺼번에 덮어쓸 값이 아니다 — 잠그는 대신 행째로 걷는다(CellArrayField 와 같은 규칙). */}
            {selectedIds.length === 1 && (
              <TextField
                label={t('equipments.instances.ports.alias')}
                value={selected.label ?? ''}
                disabled={!editable}
                onChange={(e) => patch({ label: e.target.value || null })}
                sx={{ flex: 1, minWidth: 160 }}
              />
            )}
            <FormControlLabel
              sx={{ mr: 0 }}
              control={
                <Switch
                  checked={selected.enabled !== false}
                  disabled={!editable}
                  onChange={(e) => patch({ enabled: e.target.checked })}
                  slotProps={{ input: { role: 'switch', 'aria-label': t('equipments.instances.ports.use') } }}
                />
              }
              label={t('equipments.instances.ports.use')}
            />
          </Stack>

          {/* 방향 · 오프셋 = 그 실물의 사실이라 개체가 든다(ADR-066 결정 5). */}
          <Stack direction="row" spacing={1} alignItems="flex-start" flexWrap="wrap" useFlexGap>
            <PortDirectionField
              value={directionOf(selected.direction)}
              onChange={(next) => patch({ direction: next })}
              disabled={!editable}
            />
            <PortOffsetField
              value={selected.offset}
              mixed={offsetMixed}
              onChange={(next) => patch({ offset: next })}
              disabled={!editable}
            />
          </Stack>

          {/* 규약과 통신 ID 는 한 축이다 — 매체가 RF 인 규약에서만 주소가 뜻을 갖는다. */}
          <Stack direction="row" spacing={1} alignItems="flex-start" flexWrap="wrap" useFlexGap>
            <PortProtocolField
              value={selected.direct_comm}
              protocols={protocols}
              disabled={!editable}
              onChange={(next) => patch({ direct_comm: next })}
            />
            {usesCommId(selected) && (
              <TextField
                label={t('equipments.instances.ports.commId')}
                value={selected.comm_id ?? ''}
                disabled={!editable}
                error={!selected.comm_id}
                helperText={selected.comm_id ? undefined : t('equipments.instances.ports.commIdMissing')}
                onChange={(e) => patch({ comm_id: e.target.value.trim() || null })}
                slotProps={{ htmlInput: { 'data-testid': 'port-comm-id' } }}
                sx={{ width: 150, flex: 'none' }}
              />
            )}
          </Stack>
        </Stack>
      )}
    </Stack>
  );
}
