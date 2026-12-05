import { describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import { sourceLabel } from '../master/driveLimits';
import { liveLimitsOf, sourceOfLive } from './driveLimitsLive';

type SolutionT = Parameters<typeof sourceLabel>[0];
const tOf = (lng: string) => i18n.getFixedT(lng, 'solution') as unknown as SolutionT;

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
          without_settings: false,
        },
      }),
    ).toEqual({
      axes: {
        speed_mps: { value: 0.4, source: { kind: 'slowing_held' } },
        lateral_accel_mps2: { value: 0.2, source: { kind: 'calculated', payload: 'tote', rule: 'sliding' } },
        decel_mps2: { value: 0.3, source: { kind: 'tag', payload: 'tote', tag: 'open' } },
        jerk_mps3: { value: 1, source: { kind: 'unknown' } },
      },
      reported: true,
      withoutSettings: false,
      hardware: {},
    });
  });

  it('carries a robot driving without drive settings, and reads a fleet that leaves the flag out as with them', () => {
    const hardware = [{ axis: 'speed_mps', value: 1.2, source: 'hardware' }];
    expect(liveLimitsOf({ robot_id: 'r', reported: { axes: hardware, without_settings: true } })).toEqual({
      reported: true,
      axes: { speed_mps: { value: 1.2, source: { kind: 'hardware' } } },
      withoutSettings: true,
      hardware: {},
    });
    const older = { axes: hardware } as unknown as Parameters<typeof liveLimitsOf>[0]['reported'];
    expect(liveLimitsOf({ robot_id: 'r', reported: older })?.withoutSettings).toBe(false);
  });

  it('carries what the hardware can do by axis as announced, leaving out an axis announced as nothing', () => {
    const limits = liveLimitsOf({
      robot_id: 'r',
      reported: { axes: [{ axis: 'speed_mps', value: 0.6, source: 'battery' }], without_settings: false },
      hardware: [
        { axis: 'speed_mps', value: 2 },
        { axis: 'accel_mps2', value: 0 },
      ],
    });
    expect(limits?.hardware).toEqual({ speed_mps: 2 });
  });

  it('reads a robot that reports nothing as no limits, not as empty ones', () => {
    expect(liveLimitsOf({ robot_id: 'r', reported: null })).toBeNull();
    expect(liveLimitsOf({ robot_id: 'r', reported: null, hardware: [{ axis: 'speed_mps', value: 0 }] })).toBeNull();
  });

  it('keeps the hardware a robot announced before it reports any limit, as not reported', () => {
    expect(liveLimitsOf({ robot_id: 'r', reported: null, hardware: [{ axis: 'speed_mps', value: 1.6 }] })).toEqual({
      reported: false,
      axes: {},
      withoutSettings: false,
      hardware: { speed_mps: 1.6 },
    });
  });
});

describe('sourceOfLive', () => {
  it('tells a speed an alarm grade holds down from one the battery does, in every language', () => {
    const alarm = sourceOfLive({ axis: 'speed_mps', value: 0.5, source: 'alarm_grade' });
    expect(alarm).toEqual({ kind: 'alarm_grade' });
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      const word = sourceLabel(t, alarm);
      expect(word).not.toBe(sourceLabel(t, { kind: 'battery' }));
      expect(word).not.toBe(sourceLabel(t, { kind: 'unknown' }));
      expect(word).not.toContain('driveLimits.');
    }
  });

  it('names a speed the fleet caps for traffic apart from the robot and battery limits, in every language', () => {
    const traffic = sourceOfLive({ axis: 'speed_mps', value: 0.3, source: 'fleet_traffic' });
    expect(traffic).toEqual({ kind: 'fleet_traffic' });
    for (const lng of ['ko', 'en', 'zh']) {
      const t = tOf(lng);
      const word = sourceLabel(t, traffic);
      for (const other of ['hardware', 'site_tuning', 'battery', 'alarm_grade', 'unknown'] as const) {
        expect(word).not.toBe(sourceLabel(t, { kind: other }));
      }
      expect(word).not.toContain('driveLimits.');
    }
  });
});
