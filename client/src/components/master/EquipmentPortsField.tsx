import { useState } from 'react';
import {
  Alert,
  Box,
  Button,
  ButtonBase,
  Chip,
  FormControlLabel,
  Stack,
  Switch,
  TextField,
  Tooltip,
  Typography,
} from '@mui/material';
import { useTranslation } from 'react-i18next';

import { type components } from '../../api/types';
import { parseCellArray } from './cellArray';
import { type EquipmentPort, directionOf, nextPortKey, summarizePorts } from './equipmentPortList';
import { PortDirectionField, PortOffsetField } from './portFields';
import PortProtocolField from './PortProtocolField';

type Protocol = components['schemas']['Protocol'];

/** 표의 열 폭 — 키 · 규약은 남는 폭을 나눠 쓰고 나머지는 고정이다. */
const COL = { key: 80, direction: 52, commId: 84 } as const;

/**
 * 설비 개체의 **포트 절** (ADR-066 Amendment 2 · 4 · ADR-063 Amendment 1) — 개체가 소유하는
 * 포트 목록. 포트가 드는 값이 여섯 축(별칭 · 단 · 방향 · 오프셋 · 규약 · 통신 ID)으로 늘면서
 * 한 행에 다 늘어놓을 수 없게 되었으므로 **두 층**으로 나눈다:
 *
 * - **읽기 표** — 키 · 방향 · 규약 · 통신 ID 를 한눈에. 꺼진 포트는 취소선 + 흐림으로
 *   말한다(색만으로 말하지 않는다 · 셀 배열 격자와 같은 어휘).
 * - **고른 포트 상세** — 그 한 포트의 여섯 축을 고친다. 한 번에 하나만 그리므로 포트가
 *   늘어도 폼 길이가 함께 늘지 않는다(규칙 11).
 *
 * 통신 ID 는 **규약 매체가 RF 일 때만** 선다 — IR 은 마주봄이 주소다(ADR-061 · 규칙 24).
 * 타입 배열과 개수가 어긋나면 띠가 선다(개체 목록이 정본). 고장은 「사용」을 끄는 것이지
 * 지우는 것이 아니다 — 지우면 이 개체를 가리키는 배치의 접점도 풀린다.
 */
export default function EquipmentPortsField({
  value,
  onChange,
  editable,
  typePorts,
  typeName,
  protocols,
}: {
  value: EquipmentPort[];
  onChange: (next: EquipmentPort[]) => void;
  editable: boolean;
  /** 타입의 포트 배열(`EquipmentType.ports`) — 어긋남 판정에만 쓴다. */
  typePorts: unknown;
  typeName: string;
  /** 표준 템플릿 + 이 개체 조직의 규약 (`useProtocolCatalog`). */
  protocols: Protocol[];
}) {
  const { t } = useTranslation('solution');
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const typeCount = parseCellArray(typePorts).cells.length;
  const mismatch = typeCount !== value.length;
  const selected = value.find((p) => p.id === selectedId) ?? null;

  const patch = (next: Partial<EquipmentPort>) => {
    if (!selected) return;
    onChange(value.map((p) => (p.id === selected.id ? { ...p, ...next } : p)));
  };

  const protocolOf = (port: EquipmentPort) =>
    port.direct_comm ? protocols.find((p) => p.id === port.direct_comm?.protocol_id) : undefined;
  /** 카탈로그를 못 읽었어도 규약이 붙어 있으면 그 사실은 말한다(이름 대신 축약 id). */
  const protocolName = (port: EquipmentPort) =>
    protocolOf(port)?.name ?? (port.direct_comm ? port.direct_comm.protocol_id.slice(0, 8) : null);
  const usesCommId = (port: EquipmentPort) => protocolOf(port)?.medium === 'RF';

  const add = () => {
    const key = nextPortKey(value);
    onChange([...value, { id: key, enabled: true }]);
    setSelectedId(key);
  };

  const removeSelected = () => {
    if (!selected) return;
    onChange(value.filter((p) => p.id !== selected.id));
    setSelectedId(null);
  };

  const headCell = (width?: number) => ({
    width,
    flex: width ? 'none' : 1,
    minWidth: 0,
    textAlign: 'left' as const,
  });

  return (
    <Stack spacing={1} data-testid="equipment-ports">
      <Stack direction="row" alignItems="center" spacing={1}>
        <Typography variant="subtitle2" sx={{ fontWeight: 600 }}>
          {t('equipments.instances.ports.title')}
        </Typography>
        <Chip size="small" variant="outlined" label={summarizePorts(value, t)} sx={{ height: 20, fontSize: 11.5 }} />
        <Box sx={{ flex: 1 }} />
        {editable && (
          <Button size="small" variant="outlined" onClick={add}>
            + {t('equipments.instances.ports.add')}
          </Button>
        )}
      </Stack>
      <Typography variant="caption" color="text.secondary">
        {t('equipments.instances.ports.seedHint', { type: typeName })}
      </Typography>
      {mismatch && (
        <Alert severity="warning" variant="outlined" sx={{ py: 0 }}>
          {t('equipments.instances.ports.mismatch', { typeCount, count: value.length })}
        </Alert>
      )}

      {value.length === 0 ? (
        <Typography variant="body2" color="text.disabled">
          {t('equipments.instances.ports.empty')}
        </Typography>
      ) : (
        <Stack spacing={0.25}>
          {/* 표 머리 — 키 아래 둘째 줄이 별칭이라 별칭 열은 따로 두지 않는다. */}
          <Stack direction="row" spacing={1} sx={{ px: 1 }}>
            <Typography variant="caption" color="text.disabled" sx={headCell(COL.key)}>
              {t('equipments.instances.ports.key')}
            </Typography>
            <Typography variant="caption" color="text.disabled" sx={headCell(COL.direction)}>
              {t('port.direction')}
            </Typography>
            <Typography variant="caption" color="text.disabled" sx={headCell()}>
              {t('port.protocol')}
            </Typography>
            <Typography variant="caption" color="text.disabled" sx={headCell(COL.commId)}>
              {t('equipments.instances.ports.commId')}
            </Typography>
          </Stack>
          {value.map((port) => {
            const off = port.enabled === false;
            const isSelected = port.id === selectedId;
            const name = protocolName(port);
            const commMissing = usesCommId(port) && !port.comm_id;
            const note = [off ? t('equipments.instances.ports.disabledText') : null, port.label]
              .filter(Boolean)
              .join(' · ');
            return (
              <ButtonBase
                key={port.id}
                data-testid="equipment-port-row"
                onClick={() => setSelectedId(isSelected ? null : port.id)}
                aria-pressed={isSelected}
                // 표의 물결은 산만하다 — 고른 행은 테두리와 배경이 말한다.
                disableRipple
                title={[port.id, note].filter(Boolean).join(' · ')}
                sx={{
                  px: 1,
                  py: 0.5,
                  borderRadius: 1,
                  border: 1,
                  borderColor: isSelected ? 'primary.main' : 'divider',
                  // 꺼진 포트 = 점선 + 취소선 + 흐림 (셀 배열 격자와 같은 어휘).
                  borderStyle: off ? 'dashed' : 'solid',
                  opacity: off ? 0.6 : 1,
                  bgcolor: isSelected ? 'action.selected' : 'transparent',
                  justifyContent: 'flex-start',
                }}
              >
                <Stack direction="row" spacing={1} alignItems="center" sx={{ width: '100%', minWidth: 0 }}>
                  <Stack sx={{ width: COL.key, flex: 'none', minWidth: 0, alignItems: 'flex-start' }}>
                    <Typography
                      variant="body2"
                      noWrap
                      sx={{ fontFamily: 'monospace', textDecoration: off ? 'line-through' : 'none' }}
                    >
                      {port.id}
                    </Typography>
                    {note && (
                      // 꺼짐은 취소선에 **글자를 함께** 붙인다 — 색과 선만으로 말하지 않는다(규칙 19).
                      <Typography variant="caption" color="text.secondary" noWrap sx={{ maxWidth: '100%' }}>
                        {note}
                      </Typography>
                    )}
                  </Stack>
                  <Typography variant="caption" noWrap sx={{ width: COL.direction, flex: 'none', textAlign: 'left' }}>
                    {t(`port.directionOption.${directionOf(port.direction)}`)}
                  </Typography>
                  <Typography
                    variant="caption"
                    noWrap
                    color={name ? 'text.primary' : 'text.disabled'}
                    sx={{ flex: 1, minWidth: 0, textAlign: 'left' }}
                  >
                    {name ?? t('port.protocolNone')}
                  </Typography>
                  <Typography
                    variant="caption"
                    noWrap
                    color={commMissing ? 'warning.main' : port.comm_id ? 'text.primary' : 'text.disabled'}
                    fontWeight={commMissing ? 700 : 400}
                    sx={{ width: COL.commId, flex: 'none', textAlign: 'left', fontFamily: port.comm_id ? 'monospace' : undefined }}
                  >
                    {port.comm_id ?? (commMissing ? t('equipments.instances.ports.commIdMissing') : '—')}
                  </Typography>
                </Stack>
              </ButtonBase>
            );
          })}
        </Stack>
      )}

      {value.length > 0 && !selected && (
        <Typography variant="caption" color="text.disabled">
          {t('equipments.instances.ports.pickHint')}
        </Typography>
      )}

      {selected && (
        <Stack
          spacing={1}
          data-testid="equipment-port-selected"
          sx={{ p: 1.25, borderRadius: 1, border: 1, borderColor: 'divider' }}
        >
          <Stack direction="row" spacing={1} alignItems="center" flexWrap="wrap" useFlexGap>
            <Chip size="small" label={selected.id} sx={{ fontFamily: 'monospace' }} />
            <TextField
              size="small"
              label={t('equipments.instances.ports.alias')}
              value={selected.label ?? ''}
              disabled={!editable}
              onChange={(e) => patch({ label: e.target.value || null })}
              sx={{ flex: 1, minWidth: 160 }}
            />
            <TextField
              size="small"
              type="number"
              label={t('equipments.instances.ports.level')}
              value={selected.level ?? ''}
              disabled={!editable}
              slotProps={{ htmlInput: { step: 1, inputMode: 'numeric' } }}
              onChange={(e) =>
                patch({ level: e.target.value === '' ? null : Math.trunc(Number(e.target.value)) })
              }
              sx={{ width: 72, flex: 'none' }}
            />
            <FormControlLabel
              sx={{ mr: 0 }}
              control={
                <Switch
                  size="small"
                  checked={selected.enabled !== false}
                  disabled={!editable}
                  onChange={(e) => patch({ enabled: e.target.checked })}
                />
              }
              label={t('equipments.instances.ports.use')}
            />
          </Stack>

          {/* 방향 · 오프셋 = 그 실물의 사실이라 개체가 든다(ADR-066 Amendment 4 결정 20·21). */}
          <Stack direction="row" spacing={1} alignItems="flex-start" flexWrap="wrap" useFlexGap>
            <PortDirectionField
              value={directionOf(selected.direction)}
              onChange={(next) => patch({ direction: next })}
              disabled={!editable}
            />
            <PortOffsetField value={selected.offset} onChange={(next) => patch({ offset: next })} disabled={!editable} />
          </Stack>

          {/* 규약과 통신 ID 는 한 축이다 — 매체가 RF 인 규약에서만 주소가 뜻을 갖는다. */}
          <Stack direction="row" spacing={1} alignItems="flex-start" flexWrap="wrap" useFlexGap>
            <PortProtocolField
              value={selected.direct_comm}
              protocols={protocols}
              disabled={!editable}
              portLabel={selected.label ? `${selected.id} · ${selected.label}` : selected.id}
              onChange={(next) => patch({ direct_comm: next })}
            />
            {usesCommId(selected) && (
              <TextField
                size="small"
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

          {editable && (
            <Stack direction="row" justifyContent="flex-end">
              {/* 지우기는 마지막 수단이다 — 먼저 「사용」을 끄라고 툴팁이 말한다(규칙 18). */}
              <Tooltip title={t('equipments.instances.ports.removeHint')}>
                <Button size="small" color="error" variant="text" sx={{ minWidth: 0 }} onClick={removeSelected}>
                  {t('equipments.instances.ports.remove')}
                </Button>
              </Tooltip>
            </Stack>
          )}
        </Stack>
      )}
    </Stack>
  );
}
