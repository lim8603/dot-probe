import type { HeldMission } from './heldApi';
import { stoppedStep, type FleetT } from './heldText';
import { awaitsPayloadId } from './payloadIdentity';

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

/**
 * The refusals over the robot's own transfer device and fork. It looks at them before the payload, so
 * no word on where that is lets it out of the dock.
 */
const OWN_PARTS: readonly RefusalKey[] = ['device_moves', 'lift_between'];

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
 * before its reset: reset first, it refuses to come out as before and stops again. A drop taken for done
 * stays named once the robot is out of the dock, so there only the robot's own words tell.
 */
export function saysPlaceFirst(row: HeldMission): boolean {
  if (row.resumable || !row.refused_reason || stoppedStep(row) === null) return false;
  const key = refusalKey(row.refused_reason);
  if (key !== null && OWN_PARTS.includes(key)) return false;
  return key === 'payload_between' || (row.stopped_step_done && stoppedStep(row) === 'pick');
}

/**
 * Whether the robot stands in the dock with a payload whose id a person has to enter, its pick taken for
 * done on a word. The id has it go on only where the payload is wholly aboard; one that hangs halfway
 * needs its place said instead.
 */
export function awaitsIdInDock(row: HeldMission): boolean {
  return awaitsPayloadId(row) && row.stopped_step_done && stoppedStep(row) === 'pick';
}
