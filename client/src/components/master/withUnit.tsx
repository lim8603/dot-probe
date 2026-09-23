import { InputAdornment } from '@mui/material';

/** 단위 셀을 붙일 수 있는 `TextField` 슬롯 — 호출부의 기존 슬롯은 합쳐진다. */
interface UnitSlots {
  input?: Record<string, unknown>;
  htmlInput?: Record<string, unknown>;
}

/**
 * 「최대 적재 (kg)」 → 보이는 라벨 「최대 적재」 + 오른쪽 단위 셀 「kg」(TASK-189 A8 · 시안 `unitTag`).
 * 접근성 이름은 단위가 든 원문 그대로다 — 읽는 사람도 테스트도 같은 이름을 찾는다. 괄호 단위가 없는
 * 라벨은 그대로 돌려준다. 셀 모양은 테마가 `probe-unit` 클래스로 입힌다. `TextField` 에 `{...withUnit(label, slotProps)}` 로 편다.
 */
/** 입력 오른쪽 단위 셀 한 벌(#212 리뷰 R4) — 라벨에 괄호 단위가 없는 칸(편집기 수치 · 포트 치수)도 같은 셀을 쓴다. */
export function unitAdornment(unit: string) {
  return (
    <InputAdornment position="end" className="probe-unit">
      {unit}
    </InputAdornment>
  );
}

export function withUnit(label: string, slotProps: UnitSlots = {}) {
  const match = /^(.*?)\s*\(([^()]+)\)\s*$/.exec(label);
  if (!match) return { label, slotProps };
  const [, base, unit] = match;
  return {
    label: base,
    slotProps: {
      ...slotProps,
      htmlInput: { ...slotProps.htmlInput, 'aria-label': label },
      input: { ...slotProps.input, endAdornment: unitAdornment(unit) },
    },
  };
}
