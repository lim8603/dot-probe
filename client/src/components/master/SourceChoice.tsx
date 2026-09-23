import { ToggleButton, ToggleButtonGroup, Tooltip } from '@mui/material';

export interface SourceOption<K extends string> {
  key: K;
  label: string;
  /** 칸 설명 — 화면에 쓰지 않고 툴팁으로(규칙 4). */
  help?: string;
}

/**
 * 「원본」 고르기 — 추가 다이얼로그 첫 줄의 세그먼트 (#212 리뷰 F16).
 *
 * 배경 · 작업지시서 · 작업양식이 같은 꼴을 쓴다. 고른 쪽만 아래 칸이 서는 것은 호출자의 몫이다(규칙 24).
 * `label` 은 화면에 서지 않고 그룹의 접근성 이름이 된다. 하나만 고르는 칸이라 역할은 radiogroup · radio 다.
 */
export default function SourceChoice<K extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: K;
  options: SourceOption<K>[];
  onChange: (key: K) => void;
}) {
  return (
    <ToggleButtonGroup
      exclusive
      fullWidth
      role="radiogroup"
      aria-label={label}
      value={value}
      onChange={(_, next: K | null) => next && onChange(next)}
    >
      {options.map((option) => {
        const button = (
          <ToggleButton
            key={option.key}
            value={option.key}
            role="radio"
            aria-checked={value === option.key}
            aria-pressed={undefined}
          >
            {option.label}
          </ToggleButton>
        );
        return option.help ? (
          // describeChild — 설명은 aria-describedby 로 가고 접근성 이름은 버튼 글자 그대로 남는다.
          <Tooltip key={option.key} title={option.help} describeChild>
            {button}
          </Tooltip>
        ) : (
          button
        );
      })}
    </ToggleButtonGroup>
  );
}
