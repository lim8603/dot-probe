import type { IntakeLive } from './fleetTypes';

/** The items the popup lists, in order: the robot's own state first, then each fleet finding. */
export const INTAKE_ITEMS = ['robot', 'contract', 'layout', 'clock', 'payload', 'capabilities'] as const;
export type IntakeItem = (typeof INTAKE_ITEMS)[number];

/** The robot-state reasons the fleet sends; at most one of them, or `alarm:<code>`, leads the list. */
export const ROBOT_REASONS = [
  'silent',
  'settling',
  'no_handover',
  'initializing',
  'not_automatic',
  'emergency_stop',
  'fault',
] as const;

/** A reason the console words: a robot-state reason or a fleet finding. */
export type IntakeReason = (typeof ROBOT_REASONS)[number] | keyof typeof FINDINGS;

/** Each fleet finding and the item it is shown on. */
const FINDINGS = {
  contract_unsupported: 'contract',
  layout_mismatch: 'layout',
  clock_off: 'clock',
  payload_mismatch: 'payload',
} as const satisfies Record<string, IntakeItem>;

const ALARM_PREFIX = 'alarm:';

/**
 * Where an item stands. `notJudged` is the fleet's own word for a robot that announced nothing:
 * its contract and fitted capabilities are not looked at, which is not the same as meeting them.
 */
export type IntakeState = 'met' | 'unmet' | 'notJudged';

/**
 * The section's header word. `partial` = nothing holds the robot back, but work that needs a fitted
 * capability its announcement lacks is kept from it; the rest still comes.
 */
export type IntakeHeadline = 'met' | 'refused' | 'partial';

export interface IntakeRow {
  item: IntakeItem;
  state: IntakeState;
  /** The reason code that makes the item unmet; for an alarm, `alarm` with the code apart. */
  reason: IntakeReason | 'alarm' | null;
  /** The alarm code behind an `alarm:<code>` reason, looked up among the standing alarms. */
  alarmCode: string | null;
  /** The fitted capabilities missing from the announcement; on the capabilities row only. */
  capabilities: string[];
}

export interface IntakeView {
  headline: IntakeHeadline;
  rows: IntakeRow[];
  /** Reason codes this build does not know, shown as they came rather than dropped. */
  unknown: string[];
}

const row = (item: IntakeItem, state: IntakeState = 'met'): IntakeRow => ({
  item,
  state,
  reason: null,
  alarmCode: null,
  capabilities: [],
});

/**
 * What the popup shows of a robot's intake: one row per item, met or not and why.
 *
 * A reason this build cannot place still keeps work from the robot, so it counts toward `refused`
 * and is listed apart; dropping it would show a refused robot as ready.
 */
export function intakeView(intake: IntakeLive): IntakeView {
  const rows = new Map<IntakeItem, IntakeRow>(INTAKE_ITEMS.map((item) => [item, row(item)]));
  const unknown: string[] = [];
  const announced = intake.contract_version != null;
  if (!announced) {
    rows.set('contract', row('contract', 'notJudged'));
    rows.set('capabilities', row('capabilities', 'notJudged'));
  }
  for (const reason of intake.refused) {
    if (reason.startsWith(ALARM_PREFIX)) {
      rows.set('robot', { ...row('robot', 'unmet'), reason: 'alarm', alarmCode: reason.slice(ALARM_PREFIX.length) });
    } else if ((ROBOT_REASONS as readonly string[]).includes(reason)) {
      rows.set('robot', { ...row('robot', 'unmet'), reason: reason as IntakeReason });
    } else if (Object.hasOwn(FINDINGS, reason)) {
      const finding = reason as keyof typeof FINDINGS;
      const item = FINDINGS[finding];
      rows.set(item, { ...row(item, 'unmet'), reason: finding });
    } else {
      unknown.push(reason);
    }
  }
  if (intake.missing_capabilities.length > 0) {
    rows.set('capabilities', { ...row('capabilities', 'unmet'), capabilities: [...intake.missing_capabilities] });
  }
  const headline: IntakeHeadline =
    intake.refused.length > 0 ? 'refused' : intake.missing_capabilities.length > 0 ? 'partial' : 'met';
  return { headline, rows: INTAKE_ITEMS.map((item) => rows.get(item)!), unknown };
}
