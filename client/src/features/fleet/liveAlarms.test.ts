import { describe, expect, it } from 'vitest';

import { liveAlarmCount, otherLiveAlarmTotal } from './liveAlarms';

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
