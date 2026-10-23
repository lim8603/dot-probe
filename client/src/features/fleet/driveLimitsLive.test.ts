import { describe, expect, it } from 'vitest';
import { liveLimitsOf } from './driveLimitsLive';

describe('liveLimitsOf', () => {
  it('keys the reported axes and names each source as the preview does', () => {
    expect(
      liveLimitsOf({
        robot_id: 'r',
        reported: {
          axes: [
            { axis: 'speed_mps', value: 0.4, source: 'slowing_held' },
            { axis: 'lateral_accel_mps2', value: 0.2, source: 'calculated', payload: 'tote', rule: 'sliding' },
            { axis: 'decel_mps2', value: 0.3, source: 'tag', payload: 'tote', tag: 'open' },
            { axis: 'jerk_mps3', value: 1, source: 'from_the_future' },
          ],
        },
      }),
    ).toEqual({
      speed_mps: { value: 0.4, source: { kind: 'slowing_held' } },
      lateral_accel_mps2: { value: 0.2, source: { kind: 'calculated', payload: 'tote', rule: 'sliding' } },
      decel_mps2: { value: 0.3, source: { kind: 'tag', payload: 'tote', tag: 'open' } },
      jerk_mps3: { value: 1, source: { kind: 'unknown' } },
    });
  });

  it('reads a robot that reports nothing as no limits, not as empty ones', () => {
    expect(liveLimitsOf({ robot_id: 'r', reported: null })).toBeNull();
  });
});
