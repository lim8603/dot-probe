import { describe, expect, it } from 'vitest';
import type { TFunction } from 'i18next';

import ko from '../../locales/ko/fleet.json';
import { NIL_ROBOT, type HeldMission } from './heldApi';
import { hasRobot, heldBecause, heldEndsAs, heldNoResume, heldPlace, oldestHeldMinutes } from './heldText';

/** A `t` over the Korean fleet bundle, enough for these words. */
const t = ((key: string, opts?: { defaultValue?: string }) => {
  const value = key.split('.').reduce<unknown>((node, part) => (node as Record<string, unknown>)?.[part], ko);
  return typeof value === 'string' ? value : (opts?.defaultValue ?? key);
}) as unknown as TFunction<'fleet'>;

const row = (over: Partial<HeldMission>): HeldMission => ({
  mission_id: 'm',
  order_id: 'o',
  external_id: 'WMS-1',
  robot_id: 'r',
  cause: 'task_failed',
  judgement: 'present',
  outcome: 'mission_failed',
  place: { kind: 'on_robot' },
  since_ms: 0,
  resumable: false,
  can_resume: true,
  can_redirect: true,
  can_finish_midway: false,
  ...over,
});

describe('held mission words', () => {
  it('names the place with its port, and says when nobody confirmed it', () => {
    expect(heldPlace(t, row({ place: { kind: 'origin', target: 'P-1' } }))).toBe('출발 포트 · P-1');
    expect(heldPlace(t, row({ judgement: 'unknown', place: { kind: 'origin', target: 'P-1' } }))).toBe(
      '출발 포트 · P-1 · 확인 안 됨',
    );
    // An unknown place already says it is unknown.
    expect(heldPlace(t, row({ judgement: 'unknown', place: { kind: 'unknown' } }))).toBe('모름');
    expect(heldPlace(t, row({ place: { kind: 'named', place: '창고 뒤편' } }))).toBe('창고 뒤편');
  });

  it('tells a cancel the fleet refused from one it took, and says what each ends as', () => {
    const waits = row({ cause: 'upstream_cancel', outcome: 'mission_failed' });
    expect([heldBecause(t, waits), heldEndsAs(t, waits)]).toEqual(['취소 거절 · 새 목적지 대기', '취소']);
    const taken = row({ cause: 'upstream_cancel', outcome: 'cancelled' });
    expect([heldBecause(t, taken), heldEndsAs(t, taken)]).toEqual(['상위 취소', '취소']);
    expect([heldBecause(t, row({})), heldEndsAs(t, row({}))]).toEqual(['태스크 실패', '실패']);
  });

  it('says that a withdrawn or overdue order is why it cannot resume, not what stopped it before', () => {
    const stopped = (outcome: string) => row({ cause: 'emergency_stop', outcome, can_resume: false });
    expect(heldNoResume(t, stopped('cancelled'))).toBe('상위 취소');
    expect(heldNoResume(t, stopped('deadline_exceeded'))).toBe('기한 초과');
    expect(heldNoResume(t, stopped('mission_failed'))).toBe('비상정지');
    expect(heldNoResume(t, row({ cause: 'operator_cancel', outcome: 'cancelled', can_resume: false }))).toBe('운영자 취소');
  });

  it('knows a row without a robot', () => {
    expect(hasRobot(row({ robot_id: NIL_ROBOT }))).toBe(false);
    expect(hasRobot(row({}))).toBe(true);
  });

  it('reports the longest wait in whole minutes, or nothing without a clock', () => {
    const held = [row({ since_ms: 0 }), row({ since_ms: 120_000 })];
    expect(oldestHeldMinutes(held, 330_000)).toBe(5);
    expect(oldestHeldMinutes(held, null)).toBeNull();
    expect(oldestHeldMinutes([], 330_000)).toBeNull();
  });
});
