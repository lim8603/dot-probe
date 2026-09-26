import type { TFunction } from 'i18next';

import { NIL_ROBOT, type HeldMission } from './heldApi';

/** Words and times for held missions (TASK-169), shared by the panel list, its dialogs and the KPI strip. */

export type FleetT = TFunction<'fleet'>;

export function heldCause(t: FleetT, code: string): string {
  return t(`held.causes.${code}`, { defaultValue: code });
}

export function heldOutcome(t: FleetT, code: string): string {
  return t(`held.outcomes.${code}`, { defaultValue: code });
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
