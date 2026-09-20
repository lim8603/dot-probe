import { MenuItem, Stack, TextField, Typography } from '@mui/material';
import { useTranslation } from 'react-i18next';

import { CardRow, UnitTag } from './CardRow';
import { COMBO_CHEVRON_LEFT_SX, RIGHT_INPUT } from './fieldStyles';
import { PORT_DIRECTIONS, type PortDirection, type PortOffset, directionOf } from './equipmentPortList';

/**
 * 포트의 **방향**과 **오프셋** 입력 (ADR-066 Amendment 4 결정 20·21) — 설비 타입의 칸과
 * 설비 개체의 포트가 같은 꼴로 쓴다. 둘 다 「포트가 무엇인가」이므로 기준정보에만 서고,
 * 편집기는 읽기 행으로 보인다.
 */
export function PortDirectionField({
  value,
  onChange,
  disabled,
  width = 118,
  helperText,
  fullWidth = false,
  bare = false,
}: {
  value: PortDirection | null | undefined;
  onChange: (next: PortDirection | null) => void;
  disabled?: boolean;
  width?: number;
  /** 칸 밑 한 줄 — 편집기의 물리 포트 칸만 쓴다(포트 표에서는 열 머리가 그 몫을 한다). */
  helperText?: string;
  /** 세로로 쌓는 속성 패널에서는 폭을 꽉 채운다. */
  fullWidth?: boolean;
  /** 카드 행 안 — 라벨은 행이 들고, 콤보는 v 왼쪽 · 글자 오른쪽(규칙 36). */
  bare?: boolean;
}) {
  const { t } = useTranslation('solution');
  return (
    <TextField
      select
      size="small"
      label={bare ? undefined : t('port.direction')}
      value={directionOf(value)}
      disabled={disabled}
      // `Both` 는 캐노니컬 기본이라 값으로 싣지 않는다 — 빈 값이 곧 양방향이다.
      onChange={(event) => onChange(event.target.value === 'Both' ? null : (event.target.value as PortDirection))}
      helperText={helperText}
      slotProps={{
        htmlInput: { 'data-testid': 'port-direction' },
        // 라벨이 없는 카드 행에서는 콤보 div 가 접근 이름을 든다.
        select: bare ? { SelectDisplayProps: { 'aria-label': t('port.direction') } } : undefined,
      }}
      sx={{ ...(fullWidth ? {} : { width, flex: 'none' }), ...(bare ? COMBO_CHEVRON_LEFT_SX : {}) }}
    >
      {PORT_DIRECTIONS.map((dir) => (
        <MenuItem key={dir} value={dir}>
          {t(`port.directionOption.${dir}`)}
        </MenuItem>
      ))}
    </TextField>
  );
}

const AXES = ['x', 'y', 'z'] as const;

/**
 * 설비 원점 기준 위치, 축마다 한 칸에 mm 태그(규칙 25). **세 축이 다 차야 실측값**이다 —
 * 하나라도 비면 오프셋 자체가 없는 것으로 저장하고(`0, 0, 0` 은 원점 그 자리를 가리키는
 * 실측이라 「없음」과 같지 않다), 처음 한 축을 적으면 나머지는 0 으로 선다.
 */
export function PortOffsetField({
  value,
  onChange,
  disabled,
  mixed = false,
  layout = 'row',
  labelWidth = 84,
}: {
  value: PortOffset | null | undefined;
  onChange: (next: PortOffset | null) => void;
  disabled?: boolean;
  /**
   * 고른 칸들의 오프셋이 서로 다른가. 오프셋은 **한 값으로 덮어써도 되는 값**이라 칸을
   * 남기되, 대표값 하나를 보이면 남의 값이 그 값인 것처럼 읽힌다 — 비우고 「여러 값」을
   * 자리표시로 세운다(🧭 2026-09-20 답 2. 별칭은 반대로 행째 걷는다).
   */
  mixed?: boolean;
  /**
   * `row` = 한 줄에 세 칸(포트 표 · 설비 속성). `stacked` = 축마다 카드 한 행(편집기 카드 —
   * 라벨 왼쪽 · 값 오른쪽, 규칙 36). 같은 값 · 같은 판정이고 배치만 다르다.
   */
  layout?: 'row' | 'stacked';
  labelWidth?: number;
}) {
  const { t } = useTranslation('solution');
  const current = value ?? null;

  const patch = (axis: (typeof AXES)[number], raw: string) => {
    if (raw.trim() === '') {
      // 한 축을 비우면 「재본 적 없음」으로 돌아간다 — 반쪽 좌표는 남기지 않는다.
      onChange(null);
      return;
    }
    const parsed = Math.trunc(Number(raw));
    if (!Number.isFinite(parsed)) return;
    onChange({ ...(current ?? { x: 0, y: 0, z: 0 }), [axis]: parsed });
  };

  if (layout === 'stacked') {
    return (
      <Stack data-testid="port-offset">
        {AXES.map((axis) => {
          const label = `${t('port.offset')} ${t(`port.offsetAxis.${axis}`)}`;
          return (
            <CardRow key={axis} label={label} labelWidth={labelWidth}>
              <TextField
                size="small"
                fullWidth
                value={mixed || !current ? '' : String(current[axis])}
                placeholder={mixed ? t('cellArray.multipleValues') : undefined}
                disabled={disabled}
                onChange={(event) => patch(axis, event.target.value)}
                slotProps={{
                  htmlInput: {
                    ...RIGHT_INPUT.htmlInput,
                    step: 1,
                    inputMode: 'numeric',
                    'aria-label': label,
                    'data-testid': `port-offset-${axis}`,
                  },
                  input: { endAdornment: <UnitTag>mm</UnitTag> },
                }}
              />
            </CardRow>
          );
        })}
      </Stack>
    );
  }

  return (
    <Stack direction="row" spacing={0.75} alignItems="center" data-testid="port-offset">
      <Typography variant="caption" color="text.secondary" sx={{ flex: 'none' }}>
        {t('port.offset')}
      </Typography>
      {AXES.map((axis) => (
        <TextField
          key={axis}
          size="small"
          // `type="number"` 를 쓰지 않는다 — 스피너 화살표가 좁은 칸에서 네 자리 음수를
          // 가린다(치수 칸이 쓰는 관용구와 같다).
          // 보이는 라벨은 축 글자 하나 — 「오프셋」을 세 번 되뇌면 칸만 넓어진다. 읽어 주는
          // 이름은 축만으로 모호하므로 `aria-label` 에 전체를 둔다.
          label={t(`port.offsetAxis.${axis}`)}
          value={mixed || !current ? '' : String(current[axis])}
          placeholder={mixed ? t('cellArray.multipleValues') : undefined}
          disabled={disabled}
          onChange={(event) => patch(axis, event.target.value)}
          slotProps={{
            htmlInput: {
              step: 1,
              inputMode: 'numeric',
              'aria-label': `${t('port.offset')} ${t(`port.offsetAxis.${axis}`)}`,
              'data-testid': `port-offset-${axis}`,
            },
            input: {
              endAdornment: (
                <Typography variant="caption" color="text.disabled">
                  mm
                </Typography>
              ),
            },
          }}
          sx={{ width: 92, flex: 'none' }}
        />
      ))}
    </Stack>
  );
}
