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
  'not_localized',
  'emergency_stop',
  'fault',
] as const;

/**
 * What the fleet itself holds a robot to besides its findings, each under the key it is worded by.
 * A hold is a row only while it stands.
 */
export const HOLDS = {
  circuit_breaker: 'circuit_breaker',
  'fleet_move:park': 'fleet_move_park',
  'fleet_move:wait': 'fleet_move_wait',
  'fleet_move:rejoin': 'fleet_move_rejoin',
} as const;

/** A reason the console words: a robot-state reason, a fleet finding or a hold. */
export type IntakeReason =
  | (typeof ROBOT_REASONS)[number]
  | keyof typeof FINDINGS
  | (typeof HOLDS)[keyof typeof HOLDS];

/** Each fleet finding and the item it is shown on. */
const FINDINGS = {
  contract_unsupported: 'contract',
  layout_mismatch: 'layout',
  clock_off: 'clock',
  payload_mismatch: 'payload',
} as const satisfies Record<string, IntakeItem>;

const ALARM_PREFIX = 'alarm:';

/** The items the fleet can say it has no input to judge; the robot's own state is always judged. */
export const JUDGED_ITEMS = ['contract', 'layout', 'clock', 'payload', 'capabilities'] as const;
export type JudgedItem = (typeof JUDGED_ITEMS)[number];

/**
 * Where an item stands. `notJudged` = the fleet has no input to judge the item on (no announcement,
 * no layout on either side, no clock in the frame, no readable load sensor or work under way), so
 * nothing speaks for or against it; it is not the same as meeting it. `unconfirmed` = no finding is
 * on the item, but the frame cannot vouch that it was judged and met: see {@link UnconfirmedBy}.
 */
export type IntakeState = 'met' | 'unmet' | 'notJudged' | 'unconfirmed';

/**
 * Why items with no finding are not confirmed met. `oldFleet` = the frame is from a fleet that did not
 * yet list the items it left unjudged, so silence is no judgement. `unknownReason` = a reason this
 * build cannot place may belong to any item, the robot's own state included.
 */
export type UnconfirmedBy = 'oldFleet' | 'unknownReason';

/**
 * The section's header word. `partial` = nothing holds the robot back, but work that needs a fitted
 * capability its announcement lacks is kept from it; the rest still comes. `unjudged` = nothing
 * holds it back and nothing is missing, but some items were not judged, so it is not all met.
 * `unconfirmed` = the same, but on a frame that cannot say which items were judged.
 */
export type IntakeHeadline = 'met' | 'refused' | 'partial' | 'unjudged' | 'unconfirmed';

export interface IntakeRow {
  /** An item the fleet judges, or `hold` for one thing it holds the robot to. */
  item: IntakeItem | 'hold';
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
  /**
   * Every judged item is not judged, as before the fleet's first judgement: one line says so
   * rather than a reason on each row.
   */
  nothingJudged: boolean;
  /** Why the items with no finding are drawn unconfirmed rather than met; `null` when they are met. */
  unconfirmed: UnconfirmedBy | null;
}

const row = (item: IntakeRow['item'], state: IntakeState = 'met'): IntakeRow => ({
  item,
  state,
  reason: null,
  alarmCode: null,
  capabilities: [],
});

/**
 * What the popup shows of a robot's intake: what the fleet holds it to first, then one row per item,
 * met or not and why.
 *
 * A reason this build cannot place still keeps work from the robot, so it counts toward `refused`
 * and is listed apart; dropping it would show a refused robot as ready. A finding outranks not
 * judged on the same item. An item is drawn met only when the frame vouches for it: a frame from
 * before the fleet sent `not_judged` leaves every judged item without a finding unconfirmed, and a
 * reason this build cannot place leaves every row without a finding unconfirmed, the robot's too.
 */
export function intakeView(intake: IntakeLive): IntakeView {
  const rows = new Map<IntakeItem, IntakeRow>(INTAKE_ITEMS.map((item) => [item, row(item)]));
  const unknown: string[] = [];
  const holds: IntakeRow[] = [];
  const notJudged = JUDGED_ITEMS.filter((item) => (intake.not_judged ?? []).includes(item));
  for (const item of notJudged) rows.set(item, row(item, 'notJudged'));
  for (const reason of intake.refused) {
    if (reason.startsWith(ALARM_PREFIX)) {
      rows.set('robot', { ...row('robot', 'unmet'), reason: 'alarm', alarmCode: reason.slice(ALARM_PREFIX.length) });
    } else if ((ROBOT_REASONS as readonly string[]).includes(reason)) {
      rows.set('robot', { ...row('robot', 'unmet'), reason: reason as IntakeReason });
    } else if (Object.hasOwn(FINDINGS, reason)) {
      const finding = reason as keyof typeof FINDINGS;
      const item = FINDINGS[finding];
      rows.set(item, { ...row(item, 'unmet'), reason: finding });
    } else if (Object.hasOwn(HOLDS, reason)) {
      holds.push({ ...row('hold', 'unmet'), reason: HOLDS[reason as keyof typeof HOLDS] });
    } else {
      unknown.push(reason);
    }
  }
  if (intake.missing_capabilities.length > 0) {
    rows.set('capabilities', { ...row('capabilities', 'unmet'), capabilities: [...intake.missing_capabilities] });
  }
  const unconfirmed: UnconfirmedBy | null =
    unknown.length > 0 ? 'unknownReason' : intake.not_judged === undefined ? 'oldFleet' : null;
  if (unconfirmed) {
    const open: readonly IntakeItem[] = unconfirmed === 'unknownReason' ? INTAKE_ITEMS : JUDGED_ITEMS;
    for (const item of open) if (rows.get(item)!.state === 'met') rows.set(item, row(item, 'unconfirmed'));
  }
  const headline: IntakeHeadline =
    intake.refused.length > 0
      ? 'refused'
      : intake.missing_capabilities.length > 0
        ? 'partial'
        : notJudged.length > 0
          ? 'unjudged'
          : unconfirmed
            ? 'unconfirmed'
            : 'met';
  return {
    headline,
    rows: [...holds, ...INTAKE_ITEMS.map((item) => rows.get(item)!)],
    unknown,
    nothingJudged: notJudged.length === JUDGED_ITEMS.length,
    unconfirmed,
  };
}
