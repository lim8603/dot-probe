import type { TFunction } from 'i18next';

import { NIL_ROBOT, type HeldMission, type PayloadFound } from './heldApi';

/** Words and times for held missions (TASK-169), shared by the panel list, its dialogs and the KPI strip. */

export type FleetT = TFunction<'fleet'>;

export function heldCause(t: FleetT, code: string): string {
  return t(`held.causes.${code}`, { defaultValue: code });
}

export function heldOutcome(t: FleetT, code: string): string {
  return t(`held.outcomes.${code}`, { defaultValue: code });
}

/**
 * Whether the robot waits, its order still under way, to be told where its payload is to go: the
 * upstream withdrew the order and the fleet refused.
 */
export function waitsForPlace(row: HeldMission): boolean {
  return row.cause === 'upstream_cancel' && row.outcome === 'mission_failed';
}

/** Why a row is held, a withdrawal the fleet refused told apart from one it took. */
export function heldBecause(t: FleetT, row: HeldMission): string {
  return waitsForPlace(row) ? t('held.waitsForPlace') : heldCause(t, row.cause);
}

/**
 * Why a row cannot resume. An order withdrawn or overdue since it was held ends as that says, while
 * its cause goes on naming what stopped it, which would not have kept it from resuming.
 */
export function heldNoResume(t: FleetT, row: HeldMission): string {
  if (row.outcome === 'cancelled' && row.cause !== 'operator_cancel') return heldCause(t, 'upstream_cancel');
  if (row.outcome === 'deadline_exceeded') return heldCause(t, 'deadline_exceeded');
  return heldBecause(t, row);
}

/**
 * What the order is reported as once it ends anywhere but at its own destination. One whose
 * withdrawal was refused ends as the upstream asked, though the row says it would fail.
 */
export function heldEndsAs(t: FleetT, row: HeldMission): string {
  return heldOutcome(t, waitsForPlace(row) ? 'cancelled' : row.outcome);
}

/**
 * The payload column: where it is, plus "unconfirmed" when the judgement is unknown but a place is
 * still named (an unknown place already says so).
 */
export function heldPlace(t: FleetT, row: HeldMission): string {
  const { kind, target, place } = row.place;
  const where =
    kind === 'named'
      ? (place ?? '')
      : [t(`held.places.${kind}`, { defaultValue: kind }), target].filter(Boolean).join(' · ');
  return row.judgement === 'unknown' && kind !== 'unknown'
    ? `${where} · ${t('held.unconfirmed')}`
    : where;
}

/** A step that hands a payload over: failed, it may have moved the payload or not. */
export type HandoverStep = 'pick' | 'drop';

/** The pick or drop a row stopped in; null where it stopped on a drive or before that step went out. */
export function stoppedStep(row: HeldMission): HandoverStep | null {
  return row.stopped_in === 'pick' || row.stopped_in === 'drop' ? row.stopped_in : null;
}

/** Whether a payload `found` there means the step is done, rather than to be run again or finished. */
function stepIsDone(step: HandoverStep, found: PayloadFound): boolean {
  return found === (step === 'pick' ? 'on_robot' : 'at_equipment');
}

/**
 * Whether resuming with the payload `found` there completes the order at once: the step is done and
 * nothing follows it. `stepsLeft` counts that step too; where it is null, a drop is taken for the last.
 */
export function resumeCompletes(step: HandoverStep, found: PayloadFound, stepsLeft: number | null): boolean {
  return stepIsDone(step, found) && (stepsLeft === null ? step === 'drop' : stepsLeft <= 1);
}

/** The steps left at the pick of an order for one payload: the pick, the drive and the drop. */
const ONE_DELIVERY = 3;

/**
 * What the robot does once resumed with the payload `found` there. The destination is named only
 * where the robot goes there next: an order may have more to pick first.
 */
export function resumeNext(
  t: FleetT,
  step: HandoverStep,
  found: PayloadFound,
  stepsLeft: number | null,
  destination: string | null,
): string {
  if (found === 'between') return t('held.next.between');
  if (!stepIsDone(step, found)) return t(`held.next.${step}`);
  if (resumeCompletes(step, found, stepsLeft)) return t('held.next.completes');
  return step === 'pick' && destination && (stepsLeft ?? ONE_DELIVERY) <= ONE_DELIVERY
    ? t('held.next.destination', { destination })
    : t('held.next.step');
}

/** Whole minutes since the mission was held, on the Fleet sim clock. */
export function heldMinutes(nowMs: number | null, sinceMs: number): number | null {
  return nowMs === null ? null : Math.max(0, Math.floor((nowMs - sinceMs) / 60_000));
}

/** The longest a mission has been held, in minutes; null without a clock or without rows. */
export function oldestHeldMinutes(held: HeldMission[], nowMs: number | null): number | null {
  const minutes = held.map((h) => heldMinutes(nowMs, h.since_ms));
  return minutes.length === 0 || minutes.some((m) => m === null)
    ? null
    : Math.max(...(minutes as number[]));
}

export function hasRobot(row: HeldMission): boolean {
  return row.robot_id !== NIL_ROBOT;
}
