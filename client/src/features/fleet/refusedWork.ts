import type { HeldMission } from './heldApi';
import { stoppedStep, type FleetT } from './heldText';

/**
 * What robots say, word for word, as they refuse work over the payload or the dock they stand in. The
 * words are the contract's and never change; anything else a robot says is shown as it came.
 */
export const REFUSALS = {
  device_moves: 'equipment: the transfer device is not at rest, so the robot stays in the dock',
  lift_between:
    'equipment: the fork is not known to stand at one of its heights at the port, so the robot stays in the dock until a person drives it out',
  payload_between:
    'equipment: the payload may hang between the robot and the port, as their sensors do not both say where it is, so the robot stays in the dock until a person drives it out',
  already_carrying: 'load: the robot already carries a payload',
  nothing_to_hand_over: 'load: the robot carries no payload to hand over',
} as const;
type RefusalKey = keyof typeof REFUSALS;

/** The refusals of a robot that does not come out of its dock. */
const IN_DOCK: readonly RefusalKey[] = ['device_moves', 'lift_between', 'payload_between'];

function refusalKey(reason: string): RefusalKey | null {
  return (Object.keys(REFUSALS) as RefusalKey[]).find((key) => REFUSALS[key] === reason) ?? null;
}

/** Why the robot refused the work `row` is held over, or null where it is held for something else. */
export function refusedWhy(t: FleetT, row: HeldMission): string | null {
  if (!row.refused_reason) return null;
  const key = refusalKey(row.refused_reason);
  return key ? t(`held.refused.why.${key}`) : row.refused_reason;
}

/**
 * Whether the robot stands stopped in the dock until somebody says where its payload is. That comes
 * before its reset: reset first, it refuses to come out as before and stops again.
 */
export function saysPlaceFirst(row: HeldMission): boolean {
  if (row.resumable || !row.refused_reason || stoppedStep(row) === null) return false;
  const key = refusalKey(row.refused_reason);
  return row.stopped_step_done || (key !== null && IN_DOCK.includes(key));
}
