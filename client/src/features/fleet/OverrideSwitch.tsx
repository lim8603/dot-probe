/**
 * 「사용」 한 조각 — 맵 팝업 다섯 객체와 로봇 팝업이 같은 것을 쓴다 (ADR-068).
 *
 * 낱말은 **「사용」** 하나다(D11). 「활성화」 · 「설계값 사용」 · 「disabled」 는 쓰지
 * 않는다 — 계약이 `enabled` 인 것과 화면이 부르는 이름은 별개이고, 부르는 이름이
 * 여럿이면 같은 스위치가 화면마다 다른 것으로 읽힌다.
 *
 * **스위치는 즉시 듣는다.** 즉시 듣는 것이 이 층의 존재 이유이므로(ADR-068), 사유를
 * 받으려고 끄기를 붙들어 두지 않는다. 끈 **뒤에** 사유 칸이 열리고, 적어서 나가면
 * 같은 객체에 사유만 덧붙는다.
 *
 * 임시임을 말하는 것은 도형이 아니라 **이 자리**다(시안 회신 B) — 「설계값으로
 * 되돌리기」와 누가 · 언제가 여기 있고, 맵의 회색 점선은 편집기 설계값 꺼짐과 같다.
 */
import { useState } from 'react';
import { Box, Button, Stack, Switch, TextField, Tooltip, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import type { SolutionOverride } from './useSolutionOverrides';
import { fs } from '../../theme/tokens';
import { formatDateTime } from '../../lib/dateFormat';

export interface OverrideSwitchProps {
  /** 실효값 — 오버라이드가 있으면 그것, 없으면 설계값. */
  enabled: boolean;
  /**
   * 설계값. 실효값과 다를 때 「설계값으로 되돌리기」가 무엇으로 되돌아가는지
   * 말해야 하고, 같으면 되돌릴 것이 없다.
   */
  design: boolean;
  /** 이 객체에 걸린 오버라이드 행 — 없으면 설계값 그대로 도는 중이다. */
  override?: SolutionOverride;
  /** 매니저 이상인가 (`fleet:override`). 아니면 보이되 비활성 + 사유(규칙 18). */
  canWrite: boolean;
  /**
   * 못 쓰는 사유. 없으면 「매니저 이상입니다」로 읽는다.
   *
   * 사유가 둘로 갈리기 때문에 받는다 — 권한이 모자란 것과 **끌 이름이 없는 것**
   * (시리얼 없이 붙은 로봇, ADR-068 Amendment 2 결정 11)은 사람이 할 일이 다르다.
   */
  blockedReason?: string;
  /** 이 객체의 쓰기가 도는 중 — 그 토글만 잠근다. */
  busy?: boolean;
  onToggle: (enabled: boolean) => void;
  onSetReason: (reason: string) => void;
  /** 오버라이드를 지운다 = 설계값 복귀(별도 동사가 없는 이유). */
  onRevert: () => void;
}

export default function OverrideSwitch({
  enabled,
  design,
  override,
  canWrite,
  blockedReason,
  busy = false,
  onToggle,
  onSetReason,
  onRevert,
}: OverrideSwitchProps) {
  const { t } = useTranslation('fleet');

  /**
   * 적던 사유를 **무엇에 대한 것인지와 함께** 든다.
   *
   * 효과로 맞추지 않는 이유: 다른 객체를 고를 때 효과가 돌기 전 한 프레임 동안 앞
   * 객체의 사유가 이 객체의 칸에 서고, 그 사이 저장하면 남의 사유가 넘어간다.
   * 조합으로 들고 **렌더에서 가리면** 그 창이 없다.
   *
   * 키에 서버가 준 사유를 넣으므로, 저장이 끝나 서버 값이 바뀌면 적던 것이 버려지고
   * 서버 값으로 갈아탄다 — 그것이 정본이다.
   */
  const reasonKey = override
    ? `${override.kind}:${override.object_id}:${override.reason ?? ''}`
    : '';
  const [draft, setDraft] = useState<{ key: string; text: string }>({ key: '', text: '' });
  const reason = draft.key === reasonKey ? draft.text : (override?.reason ?? '');
  const setReason = (text: string) => setDraft({ key: reasonKey, text });

  const commitReason = () => {
    const next = reason.trim();
    if (next === (override?.reason ?? '')) return;
    onSetReason(next);
  };

  return (
    <Stack spacing={0.75}>
      <Stack direction="row" alignItems="center" spacing={0.5}>
        <Typography sx={{ fontSize: fs.caption, color: 'text.secondary', flex: 1 }}>
          {t('override.use')}
        </Typography>
        {/* 규칙 19 — 스위치의 위치(색)만으로 말하지 않고 값을 글자로 적는다. */}
        <Typography sx={{ fontSize: fs.caption, fontWeight: 600 }}>
          {enabled ? t('override.on') : t('override.off')}
        </Typography>
        <Tooltip
          title={canWrite ? '' : (blockedReason ?? t('override.needManager'))}
          placement="top"
        >
          {/* 비활성 요소는 이벤트를 내지 않아 Tooltip 이 붙지 않는다 — span 으로 싼다. */}
          <Box component="span" sx={{ display: 'inline-flex' }}>
            <Switch
              checked={enabled}
              disabled={!canWrite || busy}
              onChange={(e) => onToggle(e.target.checked)}
              // `inputProps` 는 MUI 7 `Switch` 가 넣는 `{ role: 'switch' }` 에 통째로 덮여 이름이
              // 사라졌다 — 입력 슬롯에 둘을 함께 적는다(편집기 「사용」 줄과 같은 규칙).
              slotProps={{ input: { role: 'switch', 'aria-label': t('override.use') } }}
            />
          </Box>
        </Tooltip>
      </Stack>

      {/* 규칙 18 — 못 쓰면 보이되 비활성이고, 사유를 글자로 말한다(툴팁만으로는
          짚어 봐야 읽힌다). */}
      {!canWrite && (
        <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }} data-override-blocked>
          {blockedReason ?? t('override.needManager')}
        </Typography>
      )}

      {/* 사유는 **오버라이드가 걸려 있을 때만** 묻는다. 설계값 그대로 도는 객체에
          사유 칸을 띄우면 무엇에 대한 사유인지 알 수 없다. */}
      {override && canWrite && (
        <TextField
          fullWidth
          value={reason}
          placeholder={t('override.reasonPlaceholder')}
          onChange={(e) => setReason(e.target.value)}
          onBlur={commitReason}
          onKeyDown={(e) => {
            if (e.key === 'Enter') {
              e.preventDefault();
              commitReason();
            }
          }}
          disabled={busy}
          inputProps={{ 'aria-label': t('override.reason'), maxLength: 200 }}
          sx={{ '& .MuiInputBase-input': { fontSize: fs.caption, py: 0.6 } }}
        />
      )}

      {/* 읽기만 되는 사람에게도 사유는 보여야 한다 — 무엇이 왜 꺼졌는지는
          오퍼레이터도 알아야 하는 사실이다. */}
      {override?.reason && !canWrite && (
        <Typography sx={{ fontSize: fs.help, color: 'text.secondary' }}>{override.reason}</Typography>
      )}

      {/* 누가 · 언제 — 임시임을 말하는 자리(시안 회신 B). */}
      {override && (
        <Typography sx={{ fontSize: fs.help, color: 'probe.textFaint' }} data-override-who>
          {t('override.setBy', {
            who: override.changed_by_name ?? t('override.unknownWho'),
            when: formatDateTime(override.changed_at),
          })}
        </Typography>
      )}

      {/* 되돌릴 것이 있을 때만 — 설계값과 실효값이 같으면 누를 이유가 없다. */}
      {override && canWrite && (
        <Button
          variant="text"
          onClick={onRevert}
          disabled={busy}
          data-override-revert
          sx={{ alignSelf: 'flex-start', fontSize: fs.help, px: 0.5, minWidth: 0 }}
        >
          {t(design ? 'override.revertToOn' : 'override.revertToOff')}
        </Button>
      )}
    </Stack>
  );
}
