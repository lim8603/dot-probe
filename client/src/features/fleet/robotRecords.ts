/**
 * What master data says of the robots on the live stream.
 *
 * A live robot and its record are the same robot when their ids are equal: the frame's `robot_id` is
 * `robot_instances.id`. The serial is only the name and may change while the robot runs, so nothing
 * here looks a robot up by it. See ADR-073.
 */
import { robotLabel } from './fleetSlice';
import type { Pose, Robot } from './fleetTypes';
import type { SeedPoseEntry } from './useSeedPoses';

type Entries = ReadonlyMap<string, SeedPoseEntry>;

/** Stored seeds the live robots do not carry yet. A robot that already has its seed is left out. */
export function seedsToApply(
  robots: readonly Robot[],
  entries: Entries,
): { robotId: string; pose: Pose }[] {
  return robots.flatMap(({ robotId, seedPose }) => {
    const pose = entries.get(robotId)?.pose ?? null;
    if (pose === null) return [];
    if (seedPose && seedPose.x === pose.x && seedPose.y === pose.y && seedPose.theta === pose.theta) {
      return [];
    }
    return [{ robotId, pose }];
  });
}

/** The robot's kind through its model, or `null` for a robot that is not in master data. */
export function robotKind(
  robotId: string,
  entries: Entries,
  kindOfModel: ReadonlyMap<string, string>,
): string | null {
  const entry = entries.get(robotId);
  return entry ? (kindOfModel.get(entry.modelId) ?? null) : null;
}

/** The serials the live frame gives, by robot id: `null` for a robot it reports without one. */
type LiveSerials = ReadonlyMap<string, string | null>;

/**
 * Name of a robot known only by id, or `null` where nothing names it, as for an id that is no
 * robot's. A robot in the frame goes by what the frame says, also when that is no name: the records
 * are read once, and the name they hold may be another robot's by now. Only a robot that is not in
 * the frame, as one taken off the solution, goes by its record.
 */
export function knownRobotName(robotId: string, live: LiveSerials, entries: Entries): string | null {
  const serial = live.get(robotId);
  return serial === undefined ? (entries.get(robotId)?.serialNumber ?? null) : serial;
}

/** The same, with the start of the id for a robot nothing names. */
export function robotNameOf(robotId: string, live: LiveSerials, entries: Entries): string {
  return robotLabel({ robotId, serialNumber: knownRobotName(robotId, live, entries) });
}
