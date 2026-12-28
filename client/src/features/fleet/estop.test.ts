import { describe, expect, it } from 'vitest';
import i18n from '../../i18n';
import {
  GROUP_OF_REASON,
  estopStage,
  standingByGroup,
  stopAnswer,
  stopOf,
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
      { robot_id: 'e', reason: 'stop_not_taken' },
    ]);
    expect(groups).toEqual({
      unanswered: [{ robotId: 'e', reason: 'stop_not_taken' }],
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
  it('takes a robot to stand on its own word, and not to answer on the word of the fleet', () => {
    const robot = { robotId: 'a', fault: 'None' };
    const held = estop('engaged', stop('mine', 'a'));
    const told = (reason: StandReason) => ({ ...held, standing: [{ robot_id: 'a', reason }] });
    expect(stopAnswer(estop('none'), robot, [])).toBe('none');
    // The fleet gives it time before it says anything of it.
    expect(stopAnswer(held, robot, [])).toBe('asked');
    expect(stopAnswer(told('stop_not_taken'), robot, [])).toBe('unanswered');
    // What it said before contact was lost does not say that it stopped for this stop.
    expect(stopAnswer(told('stop_unconfirmed'), { ...robot, fault: 'EmergencyStop' }, [])).toBe('unanswered');
    expect(stopAnswer(held, { ...robot, fault: 'EmergencyStop' }, [])).toBe('stands');
    // A fault is not a stop, and another robot's pause says nothing of this one.
    expect(stopAnswer(held, { ...robot, fault: 'Fault' }, [])).toBe('asked');
    const paused = (source: string) => [{ code: 'VDA5050_STOPPED_BY_PAUSE', source }];
    expect(stopAnswer(held, { ...robot, paused: true }, paused('a'))).toBe('stands');
    expect(stopAnswer(held, { ...robot, paused: true }, paused('b'))).toBe('asked');
    // The alarm may stand while the robot still brakes: it stands once it says it is paused too.
    const atRobot = [{ code: 'VDA5050_PAUSED_AT_ROBOT', source: 'a' }];
    expect(stopAnswer(held, { ...robot, paused: false }, atRobot)).toBe('asked');
    expect(stopAnswer(held, { ...robot, paused: true }, atRobot)).toBe('stands');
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
