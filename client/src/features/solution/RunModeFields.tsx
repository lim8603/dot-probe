import { MenuItem, Stack, TextField, ToggleButton, ToggleButtonGroup, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { RUN_MODES, type RunMode, type SwInstanceRow } from './runMode';

/**
 * 실행 모드 세그먼트 — 시뮬레이션 · 라이브 둘 (ADR-070 결정 2). 읽기면 `disabled` 로
 * 그대로 두고 고른 쪽을 보인다(값을 감추지 않는다 · 규칙 18).
 */
export function RunModeSegment({
  value,
  onChange,
  disabled = false,
  size = 'small',
}: {
  value: RunMode;
  onChange?: (next: RunMode) => void;
  disabled?: boolean;
  size?: 'small' | 'medium';
}) {
  const { t } = useTranslation('solution');
  return (
    <ToggleButtonGroup
      exclusive
      size={size}
      value={value}
      disabled={disabled}
      onChange={(_, next: RunMode | null) => {
        // 같은 쪽을 다시 누르면 `null` 이 온다 — 실행 모드는 비는 값이 없다.
        if (next) onChange?.(next);
      }}
      data-testid="solution-run-mode"
    >
      {RUN_MODES.map((mode) => (
        <ToggleButton key={mode} value={mode} sx={{ textTransform: 'none', px: 1.5 }}>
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
  const missing = required && !value;
  return (
    <TextField
      select
      size="small"
      label={t(`solutions.simulator.${which}`)}
      // 필수는 **라벨의 별**이 말한다 — 아직 아무것도 고르지 않은 사람에게 빨간 칸을
      // 들이대지 않는다. 정말 막는 것은 시작이고, 그때 서버가 빠진 쪽을 이름으로 부른다.
      required={required}
      // 후보 밖의 값(다른 조직 · 지워진 설치본)은 빈 칸으로 두되 저장은 건드리지 않는다.
      value={!value || items.some((r) => r.id === value) ? value : ''}
      disabled={disabled || loading}
      helperText={
        loading
          ? t('solutions.simulator.loading')
          : missing && !disabled
            ? t('solutions.simulator.requiredHelp')
            : undefined
      }
      onChange={(event) => onChange?.(event.target.value)}
      slotProps={{ htmlInput: { 'data-testid': `solution-sim-${which}` } }}
      sx={{ flex: 1, minWidth: 200 }}
    >
      {items.length === 0 && (
        <MenuItem value="" disabled>
          {loading ? t('solutions.simulator.loading') : t('solutions.simulator.none')}
        </MenuItem>
      )}
      {items.map((row) => (
        <MenuItem key={row.id} value={row.id}>
          <Stack direction="row" alignItems="baseline" spacing={1} sx={{ width: '100%', minWidth: 0 }}>
            <Typography variant="body2" noWrap sx={{ flex: 1 }}>
              {[row.package_name, row.release_version].filter(Boolean).join(' ') || row.host_name}
            </Typography>
            <Typography variant="caption" color="text.disabled" noWrap>
              {row.host_name}
            </Typography>
          </Stack>
        </MenuItem>
      ))}
    </TextField>
  );
}
