import type { ChipProps } from '@mui/material';

/**
 * Chip 공용 관용구 (#097 D4 — 도메인 폴더(`capabilityList`)에 살던 범용
 * 헬퍼의 이주 + 뷰마다 인라인 반복되던 on/off 모양 쌍의 추출).
 */

/** on/off 상태 칩의 공통 모양 — 켜짐 = filled+success, 꺼짐 = outlined+default. */
export function booleanStateChip(on: boolean): Pick<ChipProps, 'color' | 'variant'> {
  return on
    ? { color: 'success', variant: 'filled' }
    : { color: 'default', variant: 'outlined' };
}

/** Chip 입력 정규화 — 공백 제거 + 빈 값 제거 + 중복 제거(입력 순서 유지). */
export function normalizeChips(value: readonly string[]): string[] {
  const seen = new Set<string>();
  const out: string[] = [];
  for (const raw of value) {
    const s = raw.trim();
    if (s && !seen.has(s)) {
      seen.add(s);
      out.push(s);
    }
  }
  return out;
}
