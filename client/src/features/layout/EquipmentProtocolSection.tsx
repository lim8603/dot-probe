import { useState } from 'react';
import {
  Button,
  Dialog,
  DialogActions,
  DialogContent,
  DialogTitle,
  MenuItem,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { alpha } from '@mui/material/styles';
import { Link as RouterLink } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import type { Protocol } from '../master/useProtocols';
import type { OverlayDirectComm, OverlayEquipment } from './overlayTypes';

export interface EquipmentProtocolSectionProps {
  equipment: OverlayEquipment;
  /** 표준 템플릿 + 이 솔루션 조직의 규약 (`useProtocolCatalog`). */
  protocols: Protocol[];
  readOnly: boolean;
  onChange: (next: OverlayDirectComm | undefined) => void;
}

/** 읽기 표 한 행 — 규약 기준과 다른 단계만 강조된다(#195 C ⑨). */
interface OverrideRow {
  index: number;
  name: string;
  base: number;
  current: number | undefined;
  changed: boolean;
}

/**
 * 설비 카드의 「규약」 절 (ADR-063 결정 5 · 시안 `LayoutEditor` #195 C ⑧ ⑨).
 *
 * 배치는 규약을 **참조**만 한다 — 콤보 하나(항목 꼬리에 매체 · 버전 · 단계 수) + 타임아웃
 * 오버라이드 **읽기 표**(기준 · 현재 오른쪽 정렬 · 규약과 다른 단계만 강조) + 「편집」 → 전
 * 단계 편집 다이얼로그(행마다 「기본값」). 규약 본문은 기준정보에서만 고친다. 「없음」 =
 * `direct_comm` 없음 = 물리만. 설명 문장은 두지 않는다(규칙 3).
 */
export default function EquipmentProtocolSection({ equipment, protocols, readOnly, onChange }: EquipmentProtocolSectionProps) {
  const { t } = useTranslation('solution');
  const [editOpen, setEditOpen] = useState(false);
  const current = equipment.direct_comm;
  const protocol = current ? protocols.find((p) => p.id === current.protocol_id) : undefined;
  const stages = protocol?.body.stages ?? [];
  const overrides = current?.timeout_overrides ?? {};

  const pick = (protocolId: string) => {
    if (!protocolId) {
      onChange(undefined);
      return;
    }
    // 규약이 바뀌면 단계 인덱스의 뜻도 바뀐다 — 오버라이드는 비운다.
    onChange({ protocol_id: protocolId });
  };

  const setOverride = (index: number, raw: string) => {
    if (!current) return;
    const next: Record<string, number> = { ...overrides };
    const seconds = Number(raw);
    if (!raw.trim() || !Number.isFinite(seconds) || seconds < 1) delete next[String(index)];
    else next[String(index)] = Math.floor(seconds);
    onChange({
      protocol_id: current.protocol_id,
      ...(Object.keys(next).length ? { timeout_overrides: next } : {}),
    });
  };

  const rows: OverrideRow[] = stages.map((stage, index) => {
    const current = overrides[String(index)];
    return {
      index,
      name: stage.name,
      base: stage.timeout_s,
      current,
      changed: current !== undefined && current !== stage.timeout_s,
    };
  });
  const changedCount = rows.filter((r) => r.changed).length;
  const tail = (p: Protocol) =>
    [p.medium, t('layoutEditor.properties.protocolVersion', { version: p.version }), t('layoutEditor.properties.protocolStages', { count: p.body.stages.length })].join(' · ');

  const cell = (align: 'left' | 'right', width?: number) => ({
    width,
    flex: width ? 'none' : 1,
    minWidth: 0,
    textAlign: align,
    fontVariantNumeric: 'tabular-nums',
  });

  return (
    <Stack spacing={0.75} sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }} data-equipment-protocol>
      <Stack direction="row" alignItems="center" spacing={1}>
        <Typography variant="caption" fontWeight={700} color="text.secondary" sx={{ flex: 1 }}>
          {t('layoutEditor.properties.protocol')}
        </Typography>
        {current && (
          <Button component={RouterLink} to="/master/protocols" size="small" variant="text" sx={{ textTransform: 'none', minWidth: 0, px: 0.5 }}>
            {t('layoutEditor.properties.protocolOpen')}
          </Button>
        )}
      </Stack>
      <TextField
        select
        size="small"
        label={t('layoutEditor.properties.protocolSelect')}
        value={current?.protocol_id ?? ''}
        disabled={readOnly}
        onChange={(event) => pick(event.target.value)}
      >
        <MenuItem value="">{t('layoutEditor.properties.protocolNone')}</MenuItem>
        {protocols.map((p) => (
          <MenuItem key={p.id} value={p.id}>
            <Stack direction="row" alignItems="baseline" spacing={1} sx={{ width: '100%', minWidth: 0 }}>
              <Typography variant="body2" noWrap sx={{ flex: 1 }}>
                {p.name}
                {p.is_system ? ` · ${t('protocols.system.badge')}` : ''}
              </Typography>
              {/* 매체 · 버전 · 단계 수는 항목 꼬리에 흐리게(#195 C ⑧) — 요약 박스는 없다 */}
              <Typography variant="caption" color="text.disabled" noWrap>
                {tail(p)}
              </Typography>
            </Stack>
          </MenuItem>
        ))}
        {/* 카탈로그 밖 참조(다른 조직·삭제됨)도 원문 유지 — 저장이 참조를 지우지 않게. */}
        {current && !protocol && (
          <MenuItem value={current.protocol_id}>{current.protocol_name ?? current.protocol_id.slice(0, 8)}</MenuItem>
        )}
      </TextField>

      {current && stages.length > 0 && (
        <Stack spacing={0.25} data-testid="protocol-overrides">
          <Stack direction="row" alignItems="center" spacing={1}>
            <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
              {t('layoutEditor.properties.protocolOverrides')}
            </Typography>
            {changedCount > 0 && (
              <Typography variant="caption" color="warning.main" fontWeight={700}>
                {t('layoutEditor.properties.protocolOverrideCount', { count: changedCount })}
              </Typography>
            )}
            <Button size="small" variant="outlined" disabled={readOnly} onClick={() => setEditOpen(true)} sx={{ minWidth: 0, py: 0, px: 1 }}>
              {t('layoutEditor.properties.protocolEdit')}
            </Button>
          </Stack>
          <Stack direction="row" spacing={0.75} sx={{ px: 0.25 }}>
            <Typography variant="caption" color="text.disabled" sx={cell('right', 14)}>#</Typography>
            <Typography variant="caption" color="text.disabled" sx={cell('left')}>{t('layoutEditor.properties.protocolStage')}</Typography>
            <Typography variant="caption" color="text.disabled" sx={cell('right', 40)}>{t('layoutEditor.properties.protocolBase')}</Typography>
            <Typography variant="caption" color="text.disabled" sx={cell('right', 52)}>{t('layoutEditor.properties.protocolCurrent')}</Typography>
          </Stack>
          {rows.map((row) => (
            <Stack key={row.index} direction="row" spacing={0.75} sx={{ px: 0.25 }} data-testid="protocol-override-row">
              <Typography variant="caption" color="text.disabled" sx={cell('right', 14)}>{row.index}</Typography>
              <Typography variant="caption" noWrap fontWeight={row.changed ? 700 : 500} color={row.changed ? 'warning.main' : 'text.primary'} sx={cell('left')}>
                {row.name}
              </Typography>
              <Typography variant="caption" color="text.disabled" sx={cell('right', 40)}>{row.base}s</Typography>
              <Typography variant="caption" fontWeight={700} color={row.changed ? 'warning.main' : 'text.secondary'} sx={cell('right', 52)}>
                {row.current ?? row.base}s
              </Typography>
            </Stack>
          ))}
        </Stack>
      )}

      {/* 전 단계 편집창(#195 C ⑨) — 기준 · 현재 오른쪽 정렬 · 행마다 「기본값」. 스크롤 없이 한 화면(규칙 11). */}
      <Dialog open={editOpen} onClose={() => setEditOpen(false)} maxWidth="xs" fullWidth>
        <DialogTitle sx={{ pb: 0.5 }}>
          {t('layoutEditor.properties.protocolOverrides')}
          <Typography variant="caption" display="block" color="text.secondary">
            {equipment.label ?? equipment.equipment_type} · {protocol?.name ?? current?.protocol_name ?? ''}
          </Typography>
        </DialogTitle>
        <DialogContent>
          <Stack spacing={0.5} sx={{ pt: 1 }}>
            <Stack direction="row" spacing={1} alignItems="center">
              <Typography variant="caption" color="text.disabled" sx={cell('right', 16)}>#</Typography>
              <Typography variant="caption" color="text.disabled" sx={cell('left')}>{t('layoutEditor.properties.protocolStage')}</Typography>
              <Typography variant="caption" color="text.disabled" sx={cell('right', 44)}>{t('layoutEditor.properties.protocolBase')}</Typography>
              <Typography variant="caption" color="text.disabled" sx={cell('right', 72)}>{t('layoutEditor.properties.protocolCurrent')}</Typography>
              <Typography variant="caption" sx={cell('right', 56)} />
            </Stack>
            {rows.map((row) => (
              <Stack key={row.index} direction="row" spacing={1} alignItems="center" sx={{ borderRadius: 1, bgcolor: (theme) => (row.changed ? alpha(theme.palette.warning.main, 0.1) : 'transparent'), px: 0.25 }}>
                <Typography variant="caption" color="text.disabled" sx={cell('right', 16)}>{row.index}</Typography>
                <Typography variant="body2" noWrap fontWeight={row.changed ? 700 : 500} sx={cell('left')}>
                  {row.name}
                </Typography>
                <Typography variant="caption" color="text.disabled" sx={cell('right', 44)}>{row.base}s</Typography>
                <TextField
                  size="small"
                  type="number"
                  placeholder={String(row.base)}
                  value={row.current ?? ''}
                  disabled={readOnly}
                  inputProps={{ min: 1, style: { fontSize: 12, padding: '3px 6px', textAlign: 'right' }, 'aria-label': `${t('protocols.editor.timeout')} ${row.index}` }}
                  sx={{ width: 72, flex: 'none' }}
                  onChange={(event) => setOverride(row.index, event.target.value)}
                />
                <Stack sx={{ width: 56, flex: 'none', alignItems: 'flex-end' }}>
                  {row.current !== undefined && (
                    <Button size="small" variant="text" sx={{ minWidth: 0, px: 0.5, py: 0 }} disabled={readOnly} onClick={() => setOverride(row.index, '')}>
                      {t('layoutEditor.properties.protocolDefault')}
                    </Button>
                  )}
                </Stack>
              </Stack>
            ))}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1, pl: 1 }}>
            {changedCount > 0 ? t('layoutEditor.properties.protocolOverrideCount', { count: changedCount }) : ''}
          </Typography>
          <Button onClick={() => setEditOpen(false)}>{t('layoutEditor.properties.protocolClose')}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
