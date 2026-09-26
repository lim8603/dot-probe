import { describe, expect, it } from 'vitest';
import type { TFunction } from 'i18next';

import ko from '../../locales/ko/fleet.json';
import { NIL_ROBOT, type HeldMission } from './heldApi';
import { hasRobot, heldPlace, oldestHeldMinutes } from './heldText';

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
