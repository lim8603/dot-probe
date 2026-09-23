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

type StateWord = 'created' | 'runningSimulation' | 'runningLive' | 'stopped' | 'error';
type StateLabelKey = `solutions.state.${StateWord}` | `solutions.lifecycle.${'draft' | 'live' | 'retired'}`;

const STATE_KEYS: Record<string, StateWord> = {
  Created: 'created',
  'Running(Simulation)': 'runningSimulation',
  'Running(Live)': 'runningLive',
  Stopped: 'stopped',
  Error: 'error',
};

/**
 * 실행 축 · 라이프사이클 원문 → 로케일 키(`solutions.state.*` · `solutions.lifecycle.*`). 이력의
 * `from`/`to` 는 둘 중 하나를 싣는다. 모르는 값은 `null` — 호출자가 원문을 그대로 쓴다.
 */
export function stateLabelKey(value: string): StateLabelKey | null {
  if (value in STATE_KEYS) return `solutions.state.${STATE_KEYS[value]}`;
  if (value === 'draft' || value === 'live' || value === 'retired') return `solutions.lifecycle.${value}`;
  return null;
}

/** 배정된 로봇 수 — 초안은 모델별 수량, 라이브는 개체 목록이다(배정의 두 모양). */
export function robotCountOf(assignments: unknown): number {
  if (!Array.isArray(assignments)) return 0;
  return assignments.reduce<number>((sum, item) => {
    if (!item || typeof item !== 'object') return sum;
    // 대수 = 배정한 로봇 수(ADR-073 — 수량 행은 은퇴했다).
    const row = item as { instances?: unknown };
    return sum + (Array.isArray(row.instances) ? row.instances.length : 0);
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

/** 게이트 그룹 표시 순서 — J6 다섯 칸 = 다섯 그룹 (ADR-075). 항목은 서버 카탈로그가 든다. */
export const GATE_GROUPS = [
  'composition',
  'route_graph',
  'geometry',
  'ports_instructions',
  'simulation',
] as const;
