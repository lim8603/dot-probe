import { describe, expect, it } from 'vitest';

import type { FleetRunStatus } from './fleetRunApi';
import { liveAlarmCount, otherLiveAlarmTotal, statusAlarmCount } from './liveAlarms';

describe('statusAlarmCount', () => {
  const status = (active: number, byGrade: Record<string, number>): FleetRunStatus =>
    ({ active_alarms: active, active_alarms_by_grade: byGrade }) as FleetRunStatus;
  const grades = { Caution: 1, Warning: 4, Danger: 0, Emergency: 2, Critical: 1 };

  it('counts every alarm unless warnings are left out', () => {
    expect(statusAlarmCount(status(8, grades), false)).toBe(8);
  });

  it('leaves out only the grade the console calls a warning', () => {
    expect(statusAlarmCount(status(8, grades), true)).toBe(4);
  });

  it('keeps an alarm whose grade is not in the map counted when warnings are left out', () => {
    expect(statusAlarmCount(status(2, {}), true)).toBe(2);
    expect(statusAlarmCount(status(3, { Warning: 1 }), true)).toBe(2);
    expect(statusAlarmCount(status(3, { Warning: 1, Unheard: 1 }), true)).toBe(2);
  });
});

describe('liveAlarmCount', () => {
  it('takes the active host of a pair: the standby answers 0', () => {
    expect(liveAlarmCount([0, 3])).toBe(3);
    expect(liveAlarmCount([4])).toBe(4);
  });

  it('counts the answers it has and knows nothing when none came', () => {
    expect(liveAlarmCount([null, 2])).toBe(2);
    expect(liveAlarmCount([null, null])).toBeNull();
    expect(liveAlarmCount([])).toBeNull();
  });
});

describe('otherLiveAlarmTotal', () => {
  it('sums every floor but the visible one', () => {
    expect(otherLiveAlarmTotal({ a: 2, b: 3, c: 1 }, 'b')).toBe(3);
    expect(otherLiveAlarmTotal({ a: 2, b: 3 }, null)).toBe(5);
  });

  it('is 0 when the other floors are quiet or unknown, which hides the chip', () => {
    expect(otherLiveAlarmTotal({ a: 0, b: 7 }, 'b')).toBe(0);
    expect(otherLiveAlarmTotal({}, 'a')).toBe(0);
  });
});
