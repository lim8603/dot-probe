import type { AlarmLive, CheckStepLive, Robot, SelfCheckLive } from './fleetTypes';

/** When a check runs, as the console words it; anything this build does not know is `Unknown`. */
export type CheckOccasionKey = 'Boot' | 'AfterCharge' | 'Unknown';

/** What a step checks, as the console words it; anything this build does not know is `Unknown`. */
export type CheckItemKey =
  | 'DevicesAnswer'
  | 'SafetySelfTest'
  | 'MainContactorOpen'
  | 'BrakeHold'
  | 'BrakeReleaseTest'
  | 'FirstPose'
  | 'ChargeContactorOpen'
  | 'SteerDirection'
  | 'Unknown';

/** Where a step stands, as the console words it; anything this build does not know is `Unknown`. */
export type CheckStateKey = 'Waiting' | 'Running' | 'Passed' | 'Unconfirmed' | 'Failed' | 'Unknown';

/**
 * The section's header word.
 *
 * `unknown` = the robot sends no check (an older robot, a recorded frame), which is said rather than
 * hidden. `allPassed` folds the list behind the header; a check with a step unconfirmed or failed
 * stays open as `last` until the next check replaces it.
 */
export type CheckHeadline = 'unknown' | 'running' | 'last' | 'allPassed';

export interface SelfCheckView {
  headline: CheckHeadline;
  /** `null` when there is no check to place in time. */
  occasion: CheckOccasionKey | null;
  /** The steps that have started, in the robot's order; one line each. */
  steps: CheckStepLive[];
  /**
   * How many steps have not started. They fold into one line so the popup stays within the map
   * height during a boot check, where most steps are still ahead.
   */
  waiting: number;
}

const OCCASIONS: readonly string[] = ['Boot', 'AfterCharge'];
const ITEMS: readonly string[] = [
  'DevicesAnswer',
  'SafetySelfTest',
  'MainContactorOpen',
  'BrakeHold',
  'BrakeReleaseTest',
  'FirstPose',
  'ChargeContactorOpen',
  'SteerDirection',
];
const STATES: readonly string[] = ['Waiting', 'Running', 'Passed', 'Unconfirmed', 'Failed'];

export function occasionKey(value: string): CheckOccasionKey {
  return OCCASIONS.includes(value) ? (value as CheckOccasionKey) : 'Unknown';
}

export function itemKey(value: string): CheckItemKey {
  return ITEMS.includes(value) ? (value as CheckItemKey) : 'Unknown';
}

export function stateKey(value: string): CheckStateKey {
  return STATES.includes(value) ? (value as CheckStateKey) : 'Unknown';
}

/**
 * What the popup shows of a robot's self check.
 *
 * A finished check counts as all passed only when every step ran and passed: a check that ended with
 * steps never started, or with a step whose state this build cannot read, is not a pass.
 */
export function selfCheckView(check: SelfCheckLive | null | undefined): SelfCheckView {
  if (!check) return { headline: 'unknown', occasion: null, steps: [], waiting: 0 };
  const steps = check.steps.filter((step) => stateKey(step.state) !== 'Waiting');
  const waiting = check.steps.length - steps.length;
  const allPassed =
    check.finished &&
    waiting === 0 &&
    steps.length > 0 &&
    steps.every((step) => stateKey(step.state) === 'Passed');
  return {
    headline: !check.finished ? 'running' : allPassed ? 'allPassed' : 'last',
    occasion: occasionKey(check.occasion),
    steps,
    waiting,
  };
}

/**
 * Whether the robot is checking itself now, for the roster chip.
 *
 * Only a running check: a finished one is the popup's to show. The chip does not say whether the
 * robot takes work; the run state and the alarms say that.
 */
export function isSelfChecking(robot: Pick<Robot, 'selfCheck'>): boolean {
  return robot.selfCheck != null && !robot.selfCheck.finished;
}

/**
 * The standing alarm a step raised, which decides the step's grade and sentence.
 *
 * `null` once the alarm has cleared (the step's code is still shown) or before its frame arrives.
 */
export function stepAlarm(
  alarms: readonly AlarmLive[],
  robotId: string,
  code: string | null | undefined,
): AlarmLive | null {
  if (!code) return null;
  return alarms.find((alarm) => alarm.source === robotId && alarm.code === code) ?? null;
}

/**
 * A running step's wait as `elapsed / limit`, or `null` when the robot gave no limit.
 *
 * Lengths only, never instants: they are on the robot's clock, and the console's clock is another.
 */
export function stepWait(step: CheckStepLive): { elapsed: string; limit: string } | null {
  if (stateKey(step.state) !== 'Running') return null;
  if (step.limit_ms == null || step.limit_ms <= 0 || step.elapsed_ms == null) return null;
  return { elapsed: seconds(step.elapsed_ms), limit: seconds(step.limit_ms) };
}

/** Milliseconds as seconds to one decimal place, a trailing `.0` dropped. */
function seconds(ms: number): string {
  return `${Math.round(ms / 100) / 10} s`;
}
