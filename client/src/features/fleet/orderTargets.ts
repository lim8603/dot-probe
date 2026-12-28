/**
 * The robots an order names, from the pick until it is sent.
 *
 * `POST /orders` names a robot by its serial, but a serial can change while the dialog stands open
 * and another robot can be given the old one. A robot picked from the roster is therefore kept by
 * id and turned into the serial it goes by at the moment of sending. A serial typed in is what the
 * person wrote, so it stays a name and means whichever robot has it.
 */
import type { NamedRobot } from './orderRobotLists';

/** A robot picked from the roster. */
export interface PickedRobot {
  robotId: string;
  /** Its serial when it was picked: how the dialog speaks of it once the roster no longer has it. */
  serial: string;
}

export type OrderTarget = PickedRobot | { typed: string };

/** A target against the roster as it is now. */
export interface ResolvedTarget {
  /** Identity of the target itself, which a rename leaves alone. */
  key: string;
  /** What the dialog calls it. */
  label: string;
  /** The robot it means now, or `null` when there is none to order. */
  robot: NamedRobot | null;
  /** Why there is none: a picked robot is gone or has no serial, or no robot has the typed serial. */
  missing: 'pickGone' | 'unknownRobot' | null;
}

export function pickOf(robot: NamedRobot): PickedRobot {
  return { robotId: robot.robotId, serial: robot.serialNumber };
}

/** Finds the robot a target means in the roster, which holds only robots with a serial. */
export function resolveTarget(target: OrderTarget, roster: readonly NamedRobot[]): ResolvedTarget {
  if ('typed' in target) {
    const robot = roster.find((r) => r.serialNumber === target.typed) ?? null;
    return {
      key: `typed:${target.typed}`,
      label: target.typed,
      robot,
      missing: robot ? null : 'unknownRobot',
    };
  }
  const robot = roster.find((r) => r.robotId === target.robotId) ?? null;
  return {
    key: target.robotId,
    label: robot?.serialNumber ?? target.serial,
    robot,
    missing: robot ? null : 'pickGone',
  };
}

/**
 * Checks a robot, or takes it off when any target already means it: a serial typed in may have come
 * to the same robot, and its row shows checked for that too.
 */
export function toggleTarget(
  targets: readonly OrderTarget[],
  robot: NamedRobot,
  roster: readonly NamedRobot[],
): OrderTarget[] {
  const others = targets.filter((target) => resolveTarget(target, roster).robot?.robotId !== robot.robotId);
  return others.length < targets.length ? others : [...targets, pickOf(robot)];
}

/** The picked id while the list holds it, else `''`: nothing picked. */
export function stillListed(options: readonly { id: string }[], id: string): string {
  return options.some((o) => o.id === id) ? id : '';
}
