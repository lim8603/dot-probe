import { describe, expect, it } from 'vitest';

import type { AlarmLive, CheckStepLive, SelfCheckLive } from './fleetTypes';
import { isSelfChecking, itemKey, selfCheckView, stateKey, stepAlarm, stepWait } from './selfCheck';

const step = (item: string, state: string, extra: Partial<CheckStepLive> = {}): CheckStepLive => ({
  item,
  state,
  waiting_for: [],
  ...extra,
});

const check = (occasion: string, finished: boolean, steps: CheckStepLive[]): SelfCheckLive => ({
  occasion,
  finished,
  steps,
});

const alarm = (source: string, code: string, grade = 'Warning'): AlarmLive => ({
  source,
  code,
  grade,
  message: 'robot words',
  recovery: 'Manual',
  origin: 'Robot',
  raised_at_ms: 0,
  params: {},
});

describe('selfCheckView', () => {
  it('says unknown when the robot sends no check', () => {
    expect(selfCheckView(null)).toEqual({ headline: 'unknown', occasion: null, steps: [], waiting: 0 });
    expect(selfCheckView(undefined).headline).toBe('unknown');
  });

  it('lists the started steps of a running boot check and folds the rest into a count', () => {
    const view = selfCheckView(
      check('Boot', false, [
        step('DevicesAnswer', 'Running'),
        step('SafetySelfTest', 'Waiting'),
        step('MainContactorOpen', 'Waiting'),
      ]),
    );
    expect(view.headline).toBe('running');
    expect(view.occasion).toBe('Boot');
    expect(view.steps.map((s) => s.item)).toEqual(['DevicesAnswer']);
    expect(view.waiting).toBe(2);
  });

  it('folds a finished check only when every step ran and passed', () => {
    expect(selfCheckView(check('AfterCharge', true, [step('ChargeContactorOpen', 'Passed')])).headline).toBe(
      'allPassed',
    );
    // A step not started at the end, an unread state or no steps at all is not a pass.
    expect(
      selfCheckView(check('Boot', true, [step('DevicesAnswer', 'Passed'), step('FirstPose', 'Waiting')])).headline,
    ).toBe('last');
    expect(selfCheckView(check('Boot', true, [step('DevicesAnswer', 'Halfway')])).headline).toBe('last');
    expect(selfCheckView(check('Boot', true, [])).headline).toBe('last');
  });

  it('keeps a finished check with a failure open', () => {
    const view = selfCheckView(
      check('Boot', true, [
        step('DevicesAnswer', 'Passed'),
        step('SafetySelfTest', 'Failed', { code: 'SAFETY_SELF_TEST_FAILED' }),
        step('MainContactorOpen', 'Waiting'),
      ]),
    );
    expect(view.headline).toBe('last');
    expect(view.steps).toHaveLength(2);
    expect(view.waiting).toBe(1);
  });

  it('reads an occasion this build does not know as unknown', () => {
    expect(selfCheckView(check('Unknown', true, [])).occasion).toBe('Unknown');
    expect(selfCheckView(check('Nightly', true, [])).occasion).toBe('Unknown');
  });
});

describe('keys', () => {
  it('reads values this build does not know as unknown', () => {
    expect(itemKey('BrakeReleaseTest')).toBe('BrakeReleaseTest');
    expect(itemKey('SteerDirection')).toBe('SteerDirection');
    expect(itemKey('EncoderDrift')).toBe('Unknown');
    expect(stateKey('Unconfirmed')).toBe('Unconfirmed');
    expect(stateKey('Skipped')).toBe('Unknown');
  });
});

describe('isSelfChecking', () => {
  it('marks only a running check', () => {
    expect(isSelfChecking({ selfCheck: check('AfterCharge', false, []) })).toBe(true);
    expect(isSelfChecking({ selfCheck: check('AfterCharge', true, []) })).toBe(false);
    expect(isSelfChecking({ selfCheck: null })).toBe(false);
    expect(isSelfChecking({})).toBe(false);
  });
});

describe('stepAlarm', () => {
  const alarms = [alarm('r2', 'CONTACTOR_OPEN_UNCONFIRMED'), alarm('r1', 'CONTACTOR_OPEN_UNCONFIRMED', 'Danger')];

  it("finds the robot's own standing alarm for the step's code", () => {
    expect(stepAlarm(alarms, 'r1', 'CONTACTOR_OPEN_UNCONFIRMED')?.grade).toBe('Danger');
  });

  it('is null without a code or once the alarm has cleared', () => {
    expect(stepAlarm(alarms, 'r1', null)).toBeNull();
    expect(stepAlarm(alarms, 'r1', 'SAFETY_SELF_TEST_FAILED')).toBeNull();
  });
});

describe('stepWait', () => {
  it('words a running step as elapsed over limit in seconds', () => {
    expect(stepWait(step('DevicesAnswer', 'Running', { elapsed_ms: 4200, limit_ms: 10000 }))).toEqual({
      elapsed: '4.2 s',
      limit: '10 s',
    });
  });

  it('is null for a step that is not running or has no limit', () => {
    expect(stepWait(step('DevicesAnswer', 'Passed', { elapsed_ms: 4200, limit_ms: 10000 }))).toBeNull();
    expect(stepWait(step('DevicesAnswer', 'Running', { elapsed_ms: 4200 }))).toBeNull();
    expect(stepWait(step('DevicesAnswer', 'Running', { elapsed_ms: 4200, limit_ms: 0 }))).toBeNull();
    expect(stepWait(step('DevicesAnswer', 'Running', { limit_ms: 10000 }))).toBeNull();
  });
});
