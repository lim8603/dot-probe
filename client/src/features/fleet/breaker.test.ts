import { describe, expect, it } from 'vitest';

import { releaseReasons } from './breaker';
import type { AlarmLive } from './fleetTypes';

const ROBOT = 'r-1';

const alarm = (code: string, extra: Partial<AlarmLive> = {}): AlarmLive => ({
  code,
  grade: 'Warning',
  message: 'server words',
  origin: 'Control',
  params: {},
  raised_at_ms: 0,
  recovery: 'None',
  source: ROBOT,
  ...extra,
});

const failing = alarm('robot_circuit_breaker_tripped');
const distrusted = alarm('robot_position_implausible', { grade: 'Danger', params: { variant: 'jumped' } });
const stray = alarm('robot_task_mismatch', { params: { variant: 'no_task', moved_m: '1.4' } });

describe('releaseReasons', () => {
  it('names each thing a person releases the robot from, in one order whichever alarm came first', () => {
    expect(releaseReasons([failing], ROBOT)).toEqual(['breaker']);
    expect(releaseReasons([distrusted], ROBOT)).toEqual(['position']);
    expect(releaseReasons([stray], ROBOT)).toEqual(['uncommanded']);
    expect(releaseReasons([stray, distrusted, failing], ROBOT)).toEqual(['breaker', 'position', 'uncommanded']);
  });

  it('knows a robot that moved with no order by the distance, whatever it says of its work', () => {
    for (const variant of ['unknown', 'taken', 'ended_kept']) {
      expect(releaseReasons([alarm('robot_task_mismatch', { params: { variant, moved_m: '2.0' } })], ROBOT)).toEqual([
        'uncommanded',
      ]);
      // Without it the robot was not stopped for moving, and the fleet has nothing to release.
      expect(releaseReasons([alarm('robot_task_mismatch', { params: { variant } })], ROBOT)).toEqual([]);
    }
  });

  it('leaves out a position in doubt that clears by itself, other alarms and other robots', () => {
    expect(releaseReasons([alarm('robot_position_implausible'), alarm('off_graph')], ROBOT)).toEqual([]);
    expect(releaseReasons([failing, distrusted, stray], 'r-2')).toEqual([]);
  });
});
