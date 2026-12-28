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

/**
 * Display name of a robot known only by id. A robot in the frame goes by what the frame says, also
 * when that is no name: the records are read once, and the name they hold may be another robot's by
 * now. Only a robot that is not in the frame goes by its record.
 */
export function robotNameOf(robotId: string, robots: readonly Robot[], entries: Entries): string {
  const live = robots.find((r) => r.robotId === robotId);
  return robotLabel(live ?? { robotId, serialNumber: entries.get(robotId)?.serialNumber ?? null });
}
