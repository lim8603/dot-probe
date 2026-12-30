import type { TFunction } from 'i18next';

import { NIL_ROBOT, type HeldMission, type PayloadFound } from './heldApi';
import { awaitsPayloadId, hasWrongPayload } from './payloadIdentity';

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

/**
 * Whether a person asked for the hold. A row held under a fleet that had no word for it says a cancel
 * whose order goes on for the upstream, which a cancel ends.
 */
export function heldByPerson(row: HeldMission): boolean {
  return row.cause === 'held_by_person' || (row.cause === 'operator_cancel' && row.outcome === 'mission_failed');
}

/**
 * Why a row is held: a withdrawal the fleet refused told apart from one it took, a person's hold from
 * their cancel, work held with another of its robot from the other, and work that failed under way from work a robot refused or that never went out to it.
 */
export function heldBecause(t: FleetT, row: HeldMission): string {
  if (waitsForPlace(row)) return t('held.waitsForPlace');
  if (heldByPerson(row)) return t('held.byPerson');
  // Nothing is against its own payload: the cause it carries is that of the work it was held with.
  if (row.held_with) return t('held.withAnother');
  if (row.cause === 'task_failed' && row.refused_reason) return t('held.refused.cause');
  if (row.cause === 'task_failed' && row.blocked_by) return t('held.blocked.cause');
  return heldCause(t, row.cause);
}

/**
 * What kept the work of `row` from going out to its robot as it was held, or null where nothing did. A
 * code this console has no words for is shown as it came.
 */
export function blockedWhy(t: FleetT, row: HeldMission): string | null {
  return row.blocked_by ? t(`held.blocked.why.${row.blocked_by}`, { defaultValue: row.blocked_by }) : null;
}

/**
 * Why the wrong payload of `row` was not taken to the site's put-away port, where it is to be, or null.
 * A code this console has no words for says only that it could not go there.
 */
export function notPutAwayWhy(t: FleetT, row: HeldMission): string | null {
  if (!row.not_put_away) return null;
  return t(`held.notPutAway.why.${row.not_put_away}`, { defaultValue: t('held.notPutAway.other') });
}

/** What became of the thing that stopped a row's work. */
export type CauseState = 'stands' | 'cleared';

/**
 * Whether what stopped the work of `row` still stands, or null where the fleet does not say. Its
 * `resumable` tells only that the robot is back, sound and free. It never turns true for work that waits
 * for a word on the payload or that a person had held, which has no cause to clear; and it does for work
 * the robot refused or that could not go out to it, though the same would keep it again.
 */
export function causeState(row: HeldMission): CauseState | null {
  if (waitsForPlace(row) || heldByPerson(row)) return null;
  if (row.waits_for || row.cause === 'payload_unread' || hasWrongPayload(row)) return null;
  if (!row.resumable) return 'stands';
  return row.refused_reason || row.blocked_by ? null : 'cleared';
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

/** Why the resume button is off, and what there is to do instead. */
export function heldCannotResume(t: FleetT, row: HeldMission): string {
  if (awaitsPayloadId(row)) return t('payloadId.resumesOnceEntered');
  if (hasWrongPayload(row)) return t('held.wrong.cannotResume');
  return t('held.cannotResume', { cause: heldNoResume(t, row) });
}

/** What the order is reported as once its payload is at its own destination: a wrong one still fails it. */
export function heldEndsAtHome(t: FleetT, row: HeldMission): string {
  return hasWrongPayload(row) ? heldEndsAs(t, row) : heldOutcome(t, 'completed');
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
 * still named (an unknown place already says so). Aboard, it is where the robot stands, by the node
 * nearest to it; `node` false leaves that out, for a view that shows the robot itself.
 */
export function heldPlace(t: FleetT, row: HeldMission, { node = true }: { node?: boolean } = {}): string {
  const { kind, target, place, node_id: near } = row.place;
  const at = node && near ? t('held.places.near', { node: near }) : target;
  const where =
    kind === 'named'
      ? (place ?? '')
      : [t(`held.places.${kind}`, { defaultValue: kind }), at].filter(Boolean).join(' · ');
  return row.judgement === 'unknown' && kind !== 'unknown'
    ? `${where} · ${t('held.unconfirmed')}`
    : where;
}

/** What the fleet read or was told of the payload itself, as against what it reasons or trusts. */
const CONFIRMING = ['robot_sensor', 'equipment_sensor', 'handshake', 'person'] as const;
/** The rest this console has words for. */
const UNCONFIRMED = ['progress', 'port_sensor'] as const;

/** How the place of a held payload is known. */
export interface HeldGrounds {
  /** What says it, and how long ago the fleet learned it. */
  text: string;
  /** Nothing says that the payload is there now, so a person has to look before going by the place. */
  check: boolean;
}

/**
 * Whether the place of `row`'s payload was read or told, and still holds. A handshake does not count
 * for a payload aboard: it says that the payload was taken on, not that it stayed, and people do take
 * one off a robot that stands. Nor does the robot's load sensor in a pick or drop: it reads a payload
 * that hangs halfway as well. Nor does anything said of a step taken for done while its robot does not
 * leave the dock on it, nor grounds this console has no words for.
 */
function isConfirmed(row: HeldMission): boolean {
  if (row.evidence === 'handshake' && row.place.kind === 'on_robot') return false;
  if (row.evidence === 'robot_sensor' && stoppedStep(row) !== null) return false;
  if (row.stopped_step_done) return false;
  return CONFIRMING.some((known) => known === row.evidence);
}

/**
 * The places the fleet takes for `row`'s payload as its work resumes. One nobody could identify is not
 * offered as aboard: there it waits for its id. One stuck between the two is offered only where the
 * robot and the port's protocol can finish the transfer from there.
 *
 * None is chosen for the person. The fleet keeps the answer as a person's word, and the load sensor
 * reads a payload that hangs halfway just as it reads one aboard.
 */
export function resumePlaces(row: HeldMission): PayloadFound[] {
  const places: PayloadFound[] = awaitsPayloadId(row) ? ['at_equipment'] : ['on_robot', 'at_equipment'];
  if (row.can_finish_midway) places.push('between');
  return places;
}

/** How long ago `atMs` was, in its largest whole unit; both on the fleet's wall clock. */
function ago(t: FleetT, nowMs: number, atMs: number): string {
  const minutes = Math.floor((nowMs - atMs) / 60_000);
  if (minutes < 1) return t('held.grounds.now');
  if (minutes < 60) return t('held.grounds.minutes', { n: minutes });
  const hours = Math.floor(minutes / 60);
  return hours < 24 ? t('held.grounds.hours', { n: hours }) : t('held.grounds.days', { n: Math.floor(hours / 24) });
}

/**
 * How the place of `row`'s payload is known, or null where the fleet does not say: the place is not
 * known, or the row was kept before the fleet noted it. `wallNowMs` is the fleet's wall clock; without
 * it the time is left out.
 */
export function heldGrounds(t: FleetT, row: HeldMission, wallNowMs: number | null | undefined): HeldGrounds | null {
  const { evidence, known_at_ms: knownAt } = row;
  if (!evidence) return null;
  const by = t(`held.grounds.by.${[...CONFIRMING, ...UNCONFIRMED].find((known) => known === evidence) ?? 'unknown'}`);
  const since = knownAt != null && wallNowMs != null ? ago(t, wallNowMs, knownAt) : null;
  return { text: [by, since].filter(Boolean).join(' · '), check: !isConfirmed(row) };
}

/** A step that hands a payload over: failed, it may have moved the payload or not. */
export type HandoverStep = 'pick' | 'drop';

/** The pick or drop a row stopped in; null where it stopped on a drive or before that step went out. */
export function stoppedStep(row: HeldMission): HandoverStep | null {
  return row.stopped_in === 'pick' || row.stopped_in === 'drop' ? row.stopped_in : null;
}

/**
 * The steps left at `row`, the one it stopped in included, from the `left` its mission has in the live
 * frame; null where neither tells. The frame counts a step taken for done as done, though the robot may
 * do it over; the drive after it is still to come.
 */
export function stepsLeftAt(row: HeldMission, left: number | null): number | null {
  return row.stopped_step_done ? (left ?? 1) + 1 : left;
}

/** Whether a payload `found` there means the step is done, rather than to be run again or finished. */
function stepIsDone(step: HandoverStep, found: PayloadFound): boolean {
  return found === (step === 'pick' ? 'on_robot' : 'at_equipment');
}

/**
 * Whether resuming with the payload `found` there ends the order at once: the step is done and
 * nothing follows it. `stepsLeft` counts that step too; where it is null, a drop is taken for the last.
 */
export function resumeEnds(step: HandoverStep, found: PayloadFound, stepsLeft: number | null): boolean {
  return stepIsDone(step, found) && (stepsLeft === null ? step === 'drop' : stepsLeft <= 1);
}

/** The steps left at the pick of an order for one payload: the pick, the drive and the drop. */
const ONE_DELIVERY = 3;

/**
 * What the robot does once resumed with the payload `found` there. The destination is named only
 * where the robot goes there next: an order may have more to pick first. `endsAs` words how an order
 * withdrawn or overdue ends, which being delivered does not change; null for one still wanted.
 */
export function resumeNext(
  t: FleetT,
  step: HandoverStep,
  found: PayloadFound,
  stepsLeft: number | null,
  destination: string | null,
  endsAs: string | null = null,
): string {
  if (found === 'between') return t('held.next.between');
  if (!stepIsDone(step, found)) return t(`held.next.${step}`);
  if (resumeEnds(step, found, stepsLeft)) {
    return endsAs === null ? t('held.next.completes') : t('held.next.ends', { outcome: endsAs });
  }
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

/** The held missions of each robot. One that works by slots may have several, of a payload each. */
export function heldByRobot(rows: readonly HeldMission[]): Map<string, HeldMission[]> {
  const byRobot = new Map<string, HeldMission[]>();
  for (const row of rows.filter(hasRobot)) byRobot.set(row.robot_id, [...(byRobot.get(row.robot_id) ?? []), row]);
  return byRobot;
}

/**
 * Those of a robot's held missions that a person's word on its `slot` is for them to settle: of that
 * slot, or of one nobody knows, which may be any. Of the whole robot, with no slot named, all are.
 */
export function heldOver(rows: readonly HeldMission[], slot?: string): HeldMission[] {
  return rows.filter((row) => slot === undefined || !row.slot || row.slot === slot);
}

/**
 * The held mission among `rows` that keeps the robot of `row` standing, and is to be dealt with before
 * it; null where none does. The fleet goes on naming the one `row` was held with once that is dealt
 * with, or no longer keeps the robot: then it is off the list, or `row` has nothing left to wait for.
 */
export function heldKeeper(rows: readonly HeldMission[], row: HeldMission): HeldMission | null {
  if (!row.held_with || row.resumable) return null;
  return rows.find((other) => other.mission_id === row.held_with) ?? null;
}

/** A held mission as another row names it: its order, its slot and why it is held. */
export function heldName(t: FleetT, row: HeldMission): string {
  return [row.external_id, heldSlot(t, row), heldBecause(t, row)].filter(Boolean).join(' · ');
}

/** The slot of its robot a held payload is in or goes through; null for a robot of one slot, and where nobody knows. */
export function heldSlot(t: FleetT, row: HeldMission): string | null {
  return row.slot ? t('held.inSlot', { slot: row.slot }) : null;
}
