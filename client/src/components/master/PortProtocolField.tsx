import { MenuItem, Stack, TextField, Typography } from '@mui/material';
import { alpha } from '@mui/material/styles';
import { useTranslation } from 'react-i18next';

import { type components } from '../../api/types';
import { type PortProtocol, stageTimeouts } from './equipmentPortList';
import { fs } from '../../theme/tokens';
import { unitAdornment } from './withUnit';

type Protocol = components['schemas']['Protocol'];

/**
 * 한 포트의 **규약** (ADR-063 Amendment 1 결정 8) — 규약 하나를 고르고, 단계별 타임아웃을
 * 이 포트에만 다르게 둘 수 있다. 규약 **본문**은 기준정보 「규약」이 들고 여기서는 참조만
 * 한다: 콤보 항목 꼬리에 매체 · 버전 · 단계 수를 흐리게 적는다.
 *
 * 타임아웃은 **단계마다 한 줄**을 그 자리에서 고친다(디자인 4차 M5 · 질문 E 답): 입력의
 * placeholder 가 규약 기본값이고, 값을 적으면 행이 강조되며 꼬리가 「설정」, 비우면 「기본」이다.
 * 되돌리기는 입력을 비우는 것 하나다. 화면 낱말에 「오버라이드」가 없다(규칙 37).
 */
export default function PortProtocolField({
  value,
  protocols,
  onChange,
  disabled = false,
}: {
  value: PortProtocol | null | undefined;
  /** 표준 템플릿 + 이 개체 조직의 규약 (`useProtocolCatalog`). */
  protocols: Protocol[];
  onChange: (next: PortProtocol | null) => void;
  disabled?: boolean;
}) {
  const { t } = useTranslation('solution');
  const protocol = value ? protocols.find((p) => p.id === value.protocol_id) : undefined;
  const overrides = value?.timeout_overrides ?? {};
  const rows = stageTimeouts(protocol?.body.stages ?? [], overrides);
  const setCount = rows.filter((row) => row.current !== undefined).length;

  const pick = (protocolId: string) => {
    // 규약이 바뀌면 단계 인덱스의 뜻도 바뀐다 — 정한 타임아웃은 비운다.
    onChange(protocolId ? { protocol_id: protocolId } : null);
  };

  const setStageTimeout = (index: number, raw: string) => {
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

  const tail = (p: Protocol) =>
    t('port.protocolTail', { medium: p.medium, version: p.version, count: p.body.stages.length });

  return (
    <Stack spacing={0.75} sx={{ flex: 1, minWidth: 220 }} data-testid="port-protocol">
      <TextField
        select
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
              <Typography variant="caption" color="probe.textFaint" noWrap>
                {tail(p)}
              </Typography>
            </Stack>
          </MenuItem>
        ))}
        {/* 카탈로그 밖 참조(다른 조직 · 삭제됨)도 항목으로 남긴다 — 저장이 참조를 지우지 않게. */}
        {value && !protocol && <MenuItem value={value.protocol_id}>{value.protocol_id.slice(0, 8)}</MenuItem>}
      </TextField>

      {value && rows.length > 0 && (
        <Stack spacing={0.25} data-testid="port-protocol-timeouts">
          <Stack direction="row" alignItems="center" spacing={1}>
            <Typography variant="caption" color="text.secondary" sx={{ flex: 1 }}>
              {t('port.timeout')}
            </Typography>
            <Typography
              variant="caption"
              fontWeight={setCount > 0 ? 700 : 400}
              color={setCount > 0 ? 'warning.main' : 'probe.textFaint'}
            >
              {setCount > 0 ? t('port.timeoutSetCount', { count: setCount }) : t('port.timeoutDefault')}
            </Typography>
          </Stack>
          {rows.map((row) => {
            const set = row.current !== undefined;
            return (
              <Stack
                key={row.index}
                direction="row"
                alignItems="center"
                spacing={1}
                data-testid="port-protocol-timeout-row"
                sx={{
                  borderRadius: 1,
                  px: 0.5,
                  bgcolor: (theme) => (set ? alpha(theme.palette.warning.main, 0.1) : 'transparent'),
                }}
              >
                <Typography variant="body2" noWrap fontWeight={set ? 700 : 500} sx={{ flex: 1, minWidth: 0 }}>
                  {row.name}
                </Typography>
                <TextField
                  type="number"
                  placeholder={String(row.base)}
                  value={row.current ?? ''}
                  disabled={disabled}
                  slotProps={{
                    htmlInput: {
                      min: 1,
                      'aria-label': `${t('protocols.editor.timeout')} ${row.index}`,
                      style: { fontSize: fs.caption, padding: '3px 6px', textAlign: 'right' },
                    },
                    // 초 단위 셀 — 규약 판의 타임아웃과 같은 꼴(F13 · 규칙 25).
                    input: { endAdornment: unitAdornment('s') },
                  }}
                  sx={{ width: 92, flex: 'none' }}
                  onChange={(event) => setStageTimeout(row.index, event.target.value)}
                />
                <Typography
                  variant="caption"
                  fontWeight={set ? 700 : 400}
                  color={set ? 'warning.main' : 'probe.textFaint'}
                  sx={{ width: 28, flex: 'none', textAlign: 'right' }}
                >
                  {set ? t('port.timeoutSet') : t('port.timeoutDefault')}
                </Typography>
              </Stack>
            );
          })}
        </Stack>
      )}
    </Stack>
  );
}
