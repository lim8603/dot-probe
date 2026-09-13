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
import { useTranslation } from 'react-i18next';

import { type components } from '../../api/types';
import { type PortProtocol } from './equipmentPortList';

type Protocol = components['schemas']['Protocol'];

/** 읽기 표 한 행 — 규약 기준과 다른 단계만 강조된다. */
interface OverrideRow {
  index: number;
  name: string;
  base: number;
  current: number | undefined;
  changed: boolean;
}

/**
 * 한 포트의 **규약** (ADR-063 Amendment 1 결정 8) — 규약 하나를 고르고, 단계별 타임아웃을
 * 이 포트에만 다르게 둘 수 있다. 규약 **본문**은 기준정보 「규약」이 들고 여기서는 참조만
 * 한다: 콤보 항목 꼬리에 매체 · 버전 · 단계 수를 흐리게 적고, 오버라이드는 「기준 · 현재」
 * 읽기 표에 두어 다른 단계만 강조하며, 전 단계 편집은 창을 따로 띄운다.
 *
 * 이 조각은 편집기의 설비 카드에 있던 것을 **설비 기준정보로 옮긴 것**이다 — 규약의 주인이
 * 배치에서 개체 포트로 내려왔기 때문이다(TASK-182). 「규약 열기」 링크는 두지 않는다: 편집
 * 중에 페이지를 떠나면 적던 값을 잃는다.
 */
export default function PortProtocolField({
  value,
  protocols,
  onChange,
  disabled = false,
  portLabel,
}: {
  value: PortProtocol | null | undefined;
  /** 표준 템플릿 + 이 개체 조직의 규약 (`useProtocolCatalog`). */
  protocols: Protocol[];
  onChange: (next: PortProtocol | null) => void;
  disabled?: boolean;
  /** 편집창 머리에 적는 포트 이름 — 어느 포트의 타임아웃인지 말한다. */
  portLabel: string;
}) {
  const { t } = useTranslation('solution');
  const [editOpen, setEditOpen] = useState(false);
  const protocol = value ? protocols.find((p) => p.id === value.protocol_id) : undefined;
  const stages = protocol?.body.stages ?? [];
  const overrides = value?.timeout_overrides ?? {};

  const pick = (protocolId: string) => {
    // 규약이 바뀌면 단계 인덱스의 뜻도 바뀐다 — 오버라이드는 비운다.
    onChange(protocolId ? { protocol_id: protocolId } : null);
  };

  const setOverride = (index: number, raw: string) => {
    if (!value) return;
    const next: Record<string, number> = { ...overrides };
    const seconds = Number(raw);
    if (!raw.trim() || !Number.isFinite(seconds) || seconds < 1) delete next[String(index)];
    else next[String(index)] = Math.floor(seconds);
    onChange({
      protocol_id: value.protocol_id,
      ...(Object.keys(next).length ? { timeout_overrides: next } : {}),
    });
  };

  const rows: OverrideRow[] = stages.map((stage, index) => {
    const own = overrides[String(index)];
    return {
      index,
      name: stage.name,
      base: stage.timeout_s,
      current: own,
      changed: own !== undefined && own !== stage.timeout_s,
    };
  });
  const changedCount = rows.filter((r) => r.changed).length;
  const tail = (p: Protocol) =>
    t('port.protocolTail', { medium: p.medium, version: p.version, count: p.body.stages.length });

  const cell = (align: 'left' | 'right', width?: number) => ({
    width,
    flex: width ? 'none' : 1,
    minWidth: 0,
    textAlign: align,
    fontVariantNumeric: 'tabular-nums' as const,
  });

  return (
    <Stack spacing={0.75} sx={{ flex: 1, minWidth: 220 }} data-testid="port-protocol">
      <TextField
        select
        size="small"
        label={t('port.protocol')}
        value={value?.protocol_id ?? ''}
        disabled={disabled}
        onChange={(event) => pick(event.target.value)}
        // 닫힌 콤보는 **이름만** 보인다 — 매체 · 버전 · 단계 수는 고를 때의 판단 재료이지
        // 고르고 난 뒤에도 칸을 차지할 값이 아니다.
        slotProps={{
          htmlInput: { 'data-testid': 'port-protocol-select' },
          select: {
            renderValue: (selectedId: unknown) => {
              if (!selectedId) return t('port.protocolNone');
              return protocols.find((p) => p.id === selectedId)?.name ?? String(selectedId).slice(0, 8);
            },
          },
        }}
      >
        <MenuItem value="">{t('port.protocolNone')}</MenuItem>
        {protocols.map((p) => (
          <MenuItem key={p.id} value={p.id}>
            <Stack direction="row" alignItems="baseline" spacing={1} sx={{ width: '100%', minWidth: 0 }}>
              <Typography variant="body2" noWrap sx={{ flex: 1 }}>
                {p.name}
                {p.is_system ? ` · ${t('protocols.system.badge')}` : ''}
              </Typography>
              {/* 매체 · 버전 · 단계 수는 항목 꼬리에 흐리게 — 요약 박스를 따로 두지 않는다. */}
              <Typography variant="caption" color="text.disabled" noWrap>
                {tail(p)}
              </Typography>
            </Stack>
          </MenuItem>
        ))}
        {/* 카탈로그 밖 참조(다른 조직 · 삭제됨)도 항목으로 남긴다 — 저장이 참조를 지우지 않게. */}
        {value && !protocol && <MenuItem value={value.protocol_id}>{value.protocol_id.slice(0, 8)}</MenuItem>}
      </TextField>

      {value && stages.length > 0 && (
        <Stack direction="row" alignItems="center" spacing={1} data-testid="port-protocol-overrides">
          <Typography
            variant="caption"
            color={changedCount > 0 ? 'warning.main' : 'text.secondary'}
            fontWeight={changedCount > 0 ? 700 : 400}
            sx={{ flex: 1 }}
          >
            {changedCount > 0
              ? t('port.protocolOverrideCount', { count: changedCount })
              : t('port.protocolOverrides')}
          </Typography>
          <Button size="small" variant="outlined" onClick={() => setEditOpen(true)} sx={{ minWidth: 0, py: 0, px: 1 }}>
            {t('port.protocolEdit')}
          </Button>
        </Stack>
      )}

      {/* 전 단계 편집창 — 기준 · 현재 오른쪽 정렬 · 행마다 「기본값」. 비우면 규약 기준값이다. */}
      <Dialog open={editOpen} onClose={() => setEditOpen(false)} maxWidth="xs" fullWidth>
        <DialogTitle sx={{ pb: 0.5 }}>
          {t('port.protocolOverrides')}
          <Typography variant="caption" display="block" color="text.secondary">
            {portLabel} · {protocol?.name ?? ''}
          </Typography>
        </DialogTitle>
        <DialogContent>
          <Stack spacing={0.5} sx={{ pt: 1 }}>
            <Stack direction="row" spacing={1} alignItems="center">
              <Typography variant="caption" color="text.disabled" sx={cell('right', 16)}>
                #
              </Typography>
              <Typography variant="caption" color="text.disabled" sx={cell('left')}>
                {t('port.protocolStage')}
              </Typography>
              <Typography variant="caption" color="text.disabled" sx={cell('right', 44)}>
                {t('port.protocolBase')}
              </Typography>
              <Typography variant="caption" color="text.disabled" sx={cell('right', 72)}>
                {t('port.protocolCurrent')}
              </Typography>
              <Typography variant="caption" sx={cell('right', 56)} />
            </Stack>
            {rows.map((row) => (
              <Stack
                key={row.index}
                direction="row"
                spacing={1}
                alignItems="center"
                data-testid="port-protocol-override-row"
                sx={{
                  borderRadius: 1,
                  px: 0.25,
                  bgcolor: (theme) => (row.changed ? alpha(theme.palette.warning.main, 0.1) : 'transparent'),
                }}
              >
                <Typography variant="caption" color="text.disabled" sx={cell('right', 16)}>
                  {row.index}
                </Typography>
                <Typography variant="body2" noWrap fontWeight={row.changed ? 700 : 500} sx={cell('left')}>
                  {row.name}
                </Typography>
                <Typography variant="caption" color="text.disabled" sx={cell('right', 44)}>
                  {row.base}s
                </Typography>
                <TextField
                  size="small"
                  type="number"
                  placeholder={String(row.base)}
                  value={row.current ?? ''}
                  disabled={disabled}
                  slotProps={{
                    htmlInput: {
                      min: 1,
                      'aria-label': `${t('protocols.editor.timeout')} ${row.index}`,
                      style: { fontSize: 12, padding: '3px 6px', textAlign: 'right' },
                    },
                  }}
                  sx={{ width: 72, flex: 'none' }}
                  onChange={(event) => setOverride(row.index, event.target.value)}
                />
                <Stack sx={{ width: 56, flex: 'none', alignItems: 'flex-end' }}>
                  {row.current !== undefined && (
                    <Button
                      size="small"
                      variant="text"
                      sx={{ minWidth: 0, px: 0.5, py: 0 }}
                      disabled={disabled}
                      onClick={() => setOverride(row.index, '')}
                    >
                      {t('port.protocolDefault')}
                    </Button>
                  )}
                </Stack>
              </Stack>
            ))}
          </Stack>
        </DialogContent>
        <DialogActions>
          <Typography variant="caption" color="text.secondary" sx={{ flex: 1, pl: 1 }}>
            {changedCount > 0 ? t('port.protocolOverrideCount', { count: changedCount }) : ''}
          </Typography>
          <Button onClick={() => setEditOpen(false)}>{t('port.protocolClose')}</Button>
        </DialogActions>
      </Dialog>
    </Stack>
  );
}
