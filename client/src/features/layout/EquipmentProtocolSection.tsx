import { Button, Chip, MenuItem, Stack, TextField, Typography } from '@mui/material';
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

/**
 * 설비 카드의 「규약」 절 (ADR-063 결정 5 · 시안 `LayoutEditor` §설비 카드).
 *
 * 배치는 규약을 **참조**만 한다: 고르기 · 요약(매체 · 단계 수 · 버전) · 단계별
 * 타임아웃 오버라이드. 규약 본문은 기준정보에서만 고친다(개체 속성과 같은 규칙).
 * 「없음」 = `direct_comm` 없음 = 물리만.
 */
export default function EquipmentProtocolSection({ equipment, protocols, readOnly, onChange }: EquipmentProtocolSectionProps) {
  const { t } = useTranslation('solution');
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

  return (
    <Stack spacing={0.75} sx={{ p: 1.25, borderRadius: 1, bgcolor: 'action.hover' }} data-equipment-protocol>
      <Typography variant="caption" fontWeight={700} color="text.secondary">
        {t('layoutEditor.properties.protocol')}
      </Typography>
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
            {p.name}
            {p.is_system ? ` · ${t('protocols.system.badge')}` : ''} · {p.medium}
          </MenuItem>
        ))}
        {/* 카탈로그 밖 참조(다른 조직·삭제됨)도 원문 유지 — 저장이 참조를 지우지 않게. */}
        {current && !protocol && (
          <MenuItem value={current.protocol_id}>{current.protocol_name ?? current.protocol_id.slice(0, 8)}</MenuItem>
        )}
      </TextField>

      {current && (
        <>
          <Stack direction="row" spacing={0.5} alignItems="center" flexWrap="wrap" useFlexGap>
            <Chip size="small" variant="outlined" label={protocol?.medium ?? current.protocol_medium ?? '—'} sx={{ height: 20, fontSize: 11 }} />
            <Chip
              size="small"
              variant="outlined"
              label={t('layoutEditor.properties.protocolVersion', { version: protocol?.version ?? current.protocol_version ?? '?' })}
              sx={{ height: 20, fontSize: 11 }}
            />
            <Chip
              size="small"
              variant="outlined"
              label={t('layoutEditor.properties.protocolStages', { count: protocol?.body.stages.length ?? current.protocol_stage_count ?? 0 })}
              sx={{ height: 20, fontSize: 11 }}
            />
            <Button
              component={RouterLink}
              to="/master/protocols"
              size="small"
              variant="text"
              sx={{ textTransform: 'none', minWidth: 0, px: 0.5, ml: 'auto' }}
            >
              {t('layoutEditor.properties.protocolOpen')}
            </Button>
          </Stack>
          <Typography variant="caption" color="text.disabled">
            {t('layoutEditor.properties.protocolHint')}
          </Typography>
          {stages.length > 0 && (
            <Stack spacing={0.25}>
              <Typography variant="caption" color="text.secondary">
                {t('layoutEditor.properties.protocolOverrides')}
              </Typography>
              {stages.map((stage, index) => (
                <Stack key={index} direction="row" spacing={1} alignItems="center">
                  <Typography variant="caption" sx={{ width: 16, textAlign: 'right' }}>
                    {index}
                  </Typography>
                  <Typography variant="caption" noWrap sx={{ flex: 1 }}>
                    {stage.name}
                  </Typography>
                  <TextField
                    size="small"
                    type="number"
                    placeholder={String(stage.timeout_s)}
                    value={overrides[String(index)] ?? ''}
                    disabled={readOnly}
                    inputProps={{ min: 1, style: { fontSize: 12, padding: '2px 6px', width: 56 }, 'aria-label': `${t('protocols.editor.timeout')} ${index}` }}
                    onChange={(event) => setOverride(index, event.target.value)}
                  />
                </Stack>
              ))}
            </Stack>
          )}
        </>
      )}
    </Stack>
  );
}
