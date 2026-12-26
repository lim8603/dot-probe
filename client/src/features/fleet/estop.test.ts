import { describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import {
  GROUP_OF_REASON,
  estopStage,
  standingByGroup,
  stopAnswer,
  stopOf,
  unansweredRobots,
  type EstopLive,
  type EstopStop,
  type StandReason,
} from './estop';

const stop = (id: string, robot_id: string | null): EstopStop => ({
  id,
  scope: robot_id ? 'robot' : 'fleet',
  robot_id,
  by: { kind: 'unknown' },
  cause: 'immediate_stop',
  since_ms: 0,
});
const estop = (phase: EstopLive['phase'], ...stops: EstopStop[]): EstopLive => ({ phase, stops, standing: [] });

describe('emergency stop', () => {
  it('parts the standing robots by who moves them, an unknown reason with those to be visited', () => {
    const groups = standingByGroup([
      { robot_id: 'a', reason: 'traffic' },
      { robot_id: 'b', reason: 'not_automatic' },
      { robot_id: 'c', reason: 'offline' },
      { robot_id: 'd', reason: 'said_by_a_newer_fleet' as StandReason },
    ]);
    expect(groups).toEqual({
      go: [
        { robotId: 'b', reason: 'not_automatic' },
        { robotId: 'd', reason: null },
      ],
      itself: [{ robotId: 'a', reason: 'traffic' }],
      offline: [{ robotId: 'c', reason: 'offline' }],
    });
  });

  it("names a robot's own stop before the fleet's, and not another robot's", () => {
    expect(stopOf(estop('engaged', stop('all', null), stop('mine', 'a')), 'a')?.id).toBe('mine');
    expect(stopOf(estop('engaged', stop('all', null), stop('mine', 'a')), 'b')?.id).toBe('all');
    expect(stopOf(estop('engaged', stop('mine', 'a')), 'b')).toBeNull();
    expect(stopOf(null, 'a')).toBeNull();
  });

  /** A robot's own stop still in force must not hold back the resume of the others. */
  it('reads where it stands from the phase, not from the stops still in force', () => {
    const own = stop('mine', 'a');
    expect(estopStage(estop('engaged', stop('all', null), own))).toBe('engaged');
    expect(estopStage(estop('engaged', own))).toBe('robots');
    expect(estopStage(estop('released', own))).toBe('released');
    expect(estopStage(estop('resuming', own))).toBe('resuming');
    expect(estopStage(estop('none'))).toBeNull();
  });

  /** The fleet takes a stop at once; the robot stands only when it says so. */
  it('takes a robot to stand on its own word, and one out of contact or late not to answer', () => {
    const robot = { robotId: 'a', status: 'Working', fault: 'None' } as const;
    const held = { ...estop('engaged', stop('mine', 'a')), stops: [{ ...stop('mine', 'a'), since_ms: 10_000 }] };
    expect(stopAnswer(estop('none'), robot, [], 10_000)).toBe('none');
    expect(stopAnswer(held, robot, [], 11_000)).toBe('asked');
    expect(stopAnswer(held, robot, [], 13_000)).toBe('unanswered');
    expect(stopAnswer(held, robot, [], null)).toBe('unanswered');
    expect(stopAnswer(held, { ...robot, status: 'Offline' }, [], 10_000)).toBe('unanswered');
    expect(stopAnswer(held, { ...robot, fault: 'EmergencyStop' }, [], 11_000)).toBe('stands');
    // A fault is not a stop, and another robot's pause says nothing of this one.
    expect(stopAnswer(held, { ...robot, fault: 'Fault' }, [], 13_000)).toBe('unanswered');
    const paused = (source: string) => [{ code: 'VDA5050_STOPPED_BY_PAUSE', source }];
    expect(stopAnswer(held, robot, paused('a'), 13_000)).toBe('stands');
    expect(stopAnswer(held, robot, paused('b'), 13_000)).toBe('unanswered');
    const others = [robot, { ...robot, robotId: 'b' }, { ...robot, robotId: 'c', status: 'Offline' as const }];
    expect(unansweredRobots(estop('engaged', stop('all', null)), others, paused('b'), 13_000)).toEqual([
      { robotId: 'a', offline: false },
      { robotId: 'c', offline: true },
    ]);
  });

  it('does not take stops not read yet for none, nor a fleet that sends no such field for either', () => {
    expect(estopStage(null)).toBe('unread');
    expect(estopStage(undefined)).toBeNull();
  });

  it.each(['ko', 'en', 'zh'])('words every reason in %s', (lng) => {
    const missing = Object.keys(GROUP_OF_REASON).filter(
      (reason) => !i18n.exists(`estopStatus.reason.${reason}`, { lng, ns: 'fleet', fallbackLng: [] }),
    );
    expect(missing).toEqual([]);
  });
});
