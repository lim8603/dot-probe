/**
 * 실효 「사용」 판정 — 서버 `servers/fleet/src/overrides.rs` 와 같은 한 문장을
 * 화면 쪽에서도 지키는지 본다 (ADR-068).
 */
import { describe, expect, it } from 'vitest';

import {
  effectiveEnabled,
  isOverridePending,
  overrideOf,
  type SolutionOverride,
  toOverrideMap,
} from './useSolutionOverrides';

function row(kind: string, objectId: string, enabled: boolean): SolutionOverride {
  return {
    solution_id: 's1',
    kind,
    object_id: objectId,
    enabled,
    changed_at: '2026-09-13T00:00:00Z',
  };
}

describe('effectiveEnabled', () => {
  it('오버라이드가 있으면 그것이 설계값을 이긴다', () => {
    const map = toOverrideMap([row('link', 'L1', false)]);
    expect(effectiveEnabled(map, 'link', 'L1', true)).toBe(false);
  });

  // 오버라이드는 끄기 전용이 아니다 (ADR-068 결정 1) — 설계에서 꺼 둔 것을
  // 현장이 되살릴 수 있고, 그 방향도 같은 규칙으로 이긴다.
  it('설계에서 꺼 둔 것을 되살리는 방향도 같다', () => {
    const map = toOverrideMap([row('node', 'N9', true)]);
    expect(effectiveEnabled(map, 'node', 'N9', false)).toBe(true);
  });

  it('오버라이드가 없으면 설계값 그대로', () => {
    const map = toOverrideMap([row('link', 'L1', false)]);
    expect(effectiveEnabled(map, 'link', 'L2', true)).toBe(true);
    expect(effectiveEnabled(map, 'link', 'L3', false)).toBe(false);
  });

  // 영역과 노드가 같은 id 문자열을 쓸 수 있다 — 키가 종류를 포함해야 한다.
  it('종류가 다르면 같은 id 라도 섞이지 않는다', () => {
    const map = toOverrideMap([row('zone', 'A', false)]);
    expect(effectiveEnabled(map, 'zone', 'A', true)).toBe(false);
    expect(effectiveEnabled(map, 'node', 'A', true)).toBe(true);
  });

  // id 에 콜론이 있어도 첫 콜론이 구분자라 다른 짝과 겹치지 않는다.
  it('id 에 콜론이 있어도 키가 어긋나지 않는다', () => {
    const map = toOverrideMap([row('robot', 'AMR:07', false), row('robot', 'AMR', true)]);
    expect(effectiveEnabled(map, 'robot', 'AMR:07', true)).toBe(false);
    expect(effectiveEnabled(map, 'robot', 'AMR', false)).toBe(true);
  });

  // 서버가 모르는 종류를 보낼 일은 없지만, 보내도 그 행만 버린다 — 한 행 때문에
  // 목록 전체를 못 읽으면 전방 호환 확장이 장애가 된다.
  it('모르는 종류의 행은 버리고 아는 행은 남는다', () => {
    const map = toOverrideMap([row('aisle', 'X', false), row('port', 'P1', false)]);
    expect(map.size).toBe(1);
    expect(effectiveEnabled(map, 'port', 'P1', true)).toBe(false);
  });
});

describe('overrideOf', () => {
  it('걸린 행을 돌려준다 — 팝업이 사유·누가·언제를 읽는 길', () => {
    const withReason: SolutionOverride = {
      ...row('equipment', 'EQ1', false),
      reason: '컨베이어 수리',
      changed_by_name: 'kim',
    };
    const map = toOverrideMap([withReason]);
    expect(overrideOf(map, 'equipment', 'EQ1')?.reason).toBe('컨베이어 수리');
    expect(overrideOf(map, 'equipment', 'EQ2')).toBeUndefined();
  });
});

describe('isOverridePending', () => {
  it('쓰기가 도는 객체만 잠근다', () => {
    const pending = new Set(['link:L1']);
    expect(isOverridePending(pending, 'link', 'L1')).toBe(true);
    expect(isOverridePending(pending, 'link', 'L2')).toBe(false);
    expect(isOverridePending(pending, 'node', 'L1')).toBe(false);
  });
});
