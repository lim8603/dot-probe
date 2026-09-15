/**
 * 속성 행의 입력 스타일 — `CardRow` 와 한 벌이지만 상수는 컴포넌트 파일에 둘 수 없다(fast refresh).
 */
/** 입력 글자를 오른쪽 끝에 — `TextField slotProps` 에 그대로 편다. */
export const RIGHT_INPUT = { htmlInput: { sx: { textAlign: 'right' } } } as const;

/**
 * 콤보 = 펼침 표시(v) 왼쪽 · 글자 오른쪽(규칙 36 · P5) — 입력칸 · 콤보 · 읽기 값의 글자가 한
 * 세로선에서 끝난다. `TextField select` 의 `sx` 에 편다.
 */
export const COMBO_CHEVRON_LEFT_SX = {
  '& .MuiSelect-select': { textAlign: 'right', pl: 4, pr: '14px !important' },
  '& .MuiSelect-icon': { left: 7, right: 'auto' },
} as const;
