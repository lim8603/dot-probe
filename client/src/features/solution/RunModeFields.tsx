import { MenuItem, Stack, TextField, ToggleButton, ToggleButtonGroup, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { RUN_MODES, type RunMode, type SwInstanceRow } from './runMode';

/**
 * 실행 모드 표시 — 시뮬레이션 · 라이브 둘 (ADR-070 결정 2). **읽기 전용이다**: 라이브로
 * 올리는 것은 **승격 게이트 하나**이고(`promote` 가 `lifecycle` 과 `environment_profile` 을
 * 함께 세운다), 사람이 초안의 프로파일만 라이브로 돌리면 시작도 승격도 못 하는 막다른
 * 상태가 된다 — 시작은 「게이트를 먼저 통과하라」로 거절되고, 승격은 어차피 프로파일을
 * 제 손으로 세운다.
 *
 * 축을 감추지는 않는다(규칙 18) — 두 칸을 보이고 지금 어느 쪽인지 표시한 뒤, 옆에서
 * 바꾸는 길이 어디인지 말한다.
 */
export function RunModeSegment({
  value,
  size = 'small',
}: {
  value: RunMode;
  size?: 'small' | 'medium';
}) {
  const { t } = useTranslation('solution');
  return (
    <ToggleButtonGroup
      exclusive
      size={size}
      value={value}
      disabled
      data-testid="solution-run-mode"
    >
      {RUN_MODES.map((mode) => (
        <ToggleButton key={mode} value={mode} sx={{ px: 1.5 }}>
          {t(`solutions.runMode.${mode}`)}
        </ToggleButton>
      ))}
    </ToggleButtonGroup>
  );
}

/**
 * 시뮬레이터 한 칸. 시뮬레이션 모드에서 **필수**다 — 비어 있으면 솔루션을 시작할 수
 * 없고(서버 422), 그 사실을 고를 때 미리 말한다. 「없음」 항목은 두지 않는다: 비는 것은
 * 고르는 값이 아니라 거절되는 상태다.
 */
export function SimulatorSelect({
  which,
  value,
  onChange,
  items,
  loading,
  disabled = false,
  required = true,
}: {
  which: 'order' | 'robot';
  value: string;
  onChange?: (next: string) => void;
  items: SwInstanceRow[];
  loading: boolean;
  disabled?: boolean;
  required?: boolean;
}) {
  const { t } = useTranslation('solution');
  const nameOf = (row: SwInstanceRow) =>
    [row.package_name, row.release_version].filter(Boolean).join(' ') || row.host_name;
  return (
    <TextField
      select
      label={t(`solutions.simulator.${which}`)}
      // 필수는 **라벨의 별**이 말한다 — 아직 아무것도 고르지 않은 사람에게 빨간 칸을
      // 들이대지 않는다. 정말 막는 것은 시작이고, 그때 서버가 빠진 쪽을 이름으로 부른다.
      required={required}
      // 후보 밖의 값(다른 조직 · 지워진 설치본)은 빈 칸으로 두되 저장은 건드리지 않는다.
      value={!value || items.some((r) => r.id === value) ? value : ''}
      disabled={disabled || loading}
      // 필수는 라벨의 「필수」 태그가 말한다 — 같은 말을 칸 밑에 한 번 더 두지 않는다(규칙 3).
      helperText={loading ? t('solutions.simulator.loading') : undefined}
      onChange={(event) => onChange?.(event.target.value)}
      slotProps={{
        htmlInput: { 'data-testid': `solution-sim-${which}` },
        // 닫힌 칸은 이름만 — 좁은 칸에서 호스트가 이름을 밀어내지 않는다(호스트는 펼친 목록이 든다).
        select: {
          renderValue: (selected) => {
            const row = items.find((r) => r.id === selected);
            return row ? nameOf(row) : '';
          },
        },
      }}
      // 테마 기본 `fullWidth` 가 기준 폭을 100% 로 잡는다 — 기준 0 이라야 두 칸이 한 줄에 선다.
      sx={{ flex: '1 1 0', minWidth: 160 }}
    >
      {items.length === 0 && (
        <MenuItem value="" disabled>
          {loading ? t('solutions.simulator.loading') : t('solutions.simulator.none')}
        </MenuItem>
      )}
      {items.map((row) => (
        <MenuItem key={row.id} value={row.id}>
          {/* 이름이 먼저 — 폭이 모자라면 호스트가 줄어든다. */}
          <Stack direction="row" alignItems="baseline" spacing={1} sx={{ width: '100%', minWidth: 0 }}>
            <Typography variant="body2" noWrap sx={{ flex: '0 1 auto', minWidth: 0 }}>
              {nameOf(row)}
            </Typography>
            <Typography variant="caption" color="probe.textFaint" noWrap sx={{ flex: '1 1 0', minWidth: 0, textAlign: 'right' }}>
              {row.host_name}
            </Typography>
          </Stack>
        </MenuItem>
      ))}
    </TextField>
  );
}
