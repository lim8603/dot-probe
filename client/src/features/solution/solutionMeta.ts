import type { ChipProps } from '@mui/material';

/**
 * 솔루션 표시 메타 (TASK-058E, ui_spec §3.1.2 / ADR-020).
 *
 * 두 상태 축을 한 배지에 섞지 않는다:
 * - 승격 축 `lifecycle`: draft → live ⇄ (스위칭) → retired
 * - 실행 축 `state`: Created / Running(...) / Stopped / Error (Live일 때만 칩 표시)
 */

/** 승격 축 배지 색 — J5: Draft=outlined 중립 / Live=success 채움 / Retired=회색. */
export function lifecycleChip(value: string): {
  color: ChipProps['color'];
  variant: ChipProps['variant'];
} {
  switch (value) {
    case 'live':
      return { color: 'success', variant: 'filled' };
    case 'retired':
      return { color: 'default', variant: 'filled' };
    default:
      return { color: 'default', variant: 'outlined' };
  }
}

/** 실행 중 여부 — 서버 `is_running`과 동일 판정. */
export function isRunning(state: string): boolean {
  return state.startsWith('Running');
}

/** 배정된 로봇 수 — 초안은 모델별 수량, 라이브는 개체 목록이다(배정의 두 모양). */
export function robotCountOf(assignments: unknown): number {
  if (!Array.isArray(assignments)) return 0;
  return assignments.reduce<number>((sum, item) => {
    if (!item || typeof item !== 'object') return sum;
    const row = item as { count?: unknown; instances?: unknown };
    if (Array.isArray(row.instances)) return sum + row.instances.length;
    return sum + (typeof row.count === 'number' ? row.count : 0);
  }, 0);
}

/**
 * 「업데이트 가능」 — 핀한 배경 버전보다 새 번호가 발행됐다(TASK-178 S1-a · 0065).
 * 핀은 스스로 움직이지 않으므로(ADR-020 §4) 이것은 알림이지 상태가 아니다.
 */
export function updateAvailable(row: {
  map_version_no?: number | null;
  map_latest_version_no?: number | null;
}): boolean {
  return (
    row.map_version_no != null &&
    row.map_latest_version_no != null &&
    row.map_latest_version_no > row.map_version_no
  );
}

/** 월드팩 해시 축약 — J5 배경 핀 표기(`@a1b2c3d4`). */
export function shortHash(hash: string): string {
  return hash.length > 8 ? hash.slice(0, 8) : hash;
}

/** 게이트 체크 항목 순서 — J6 체크리스트 5항목 고정 (ADR-020). */
export const GATE_CHECKS = [
  'replay_passed',
  'benchmark_passed',
  'contract_test_passed',
  'compatibility_passed',
  'layout_integrity_passed',
] as const;

export type GateCheckKey = (typeof GATE_CHECKS)[number];
