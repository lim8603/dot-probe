import { useCallback, useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import { fetchAllPages } from '../../api/pages';
import { ApiError } from '../../api/types';
import type { components } from '../../api/generated';
import type { EveryField } from '../../api/everyField';
import type { Pose } from './fleetTypes';

type RobotInstance = components['schemas']['RobotInstance'];
type UpsertRobotInstance = components['schemas']['UpsertRobotInstance'];

/** What monitoring takes from a robot instance: its stored seed pose, model and name. */
export interface SeedPoseEntry {
  /** The instance's robot model, which gives the robot's kind on the map. */
  modelId: string;
  /** Name of the instance when it was read; a robot on the stream may have been renamed since. */
  serialNumber: string;
  pose: Pose | null;
}

/**
 * How a save ended. `unregistered` = the robot has no instance (simulator-made or not registered
 * yet), so there is nowhere to store the seed. Any other failure carries its reason.
 */
export type SeedSaveResult = 'saved' | 'unregistered' | { failed: string };

/** Narrows `seed_pose`, which the contract types as `unknown` (utoipa emits only a description). */
function toPose(value: unknown): Pose | null {
  if (typeof value !== 'object' || value === null) return null;
  const { x, y, theta } = value as Record<string, unknown>;
  if (typeof x !== 'number' || typeof y !== 'number' || typeof theta !== 'number') return null;
  return { x, y, theta };
}

type RobotRecord = Pick<RobotInstance, 'id' | 'model_id' | 'serial_number' | 'seed_pose'>;

function toEntry(item: RobotRecord): SeedPoseEntry {
  return {
    modelId: item.model_id,
    serialNumber: item.serial_number,
    pose: toPose(item.seed_pose),
  };
}

/** Indexes robot instances by id. */
export function robotEntries(items: readonly RobotRecord[]): Map<string, SeedPoseEntry> {
  return new Map(items.map((item) => [item.id, toEntry(item)]));
}

export interface SeedPoseStore {
  /** Robot instance id to its entry; empty until loaded. */
  entries: Map<string, SeedPoseEntry>;
  /** Id of the robot being saved or cleared, used to lock its buttons. */
  saving: string | null;
  /** The result must reach the user: a seed that was not stored vanishes on the next visit. */
  save: (robotId: string, pose: Pose | null) => Promise<SeedSaveResult>;
}

/**
 * Persistent store of initial (seed) poses, linking the monitoring view to master data.
 *
 * Robots are matched by **id**: the frame's `robot_id` is `robot_instances.id`. The serial is a name
 * that can change while the robot runs. See ADR-073.
 *
 * `UpsertRobotInstance` is a full replacement, not a PATCH: an omitted field is erased. Each save
 * therefore re-reads the latest instance, sends every other field back unchanged, and sends the
 * `ETag` it received as `If-Match`.
 */
export function useSeedPoses(enabled: boolean): SeedPoseStore {
  const [entries, setEntries] = useState<Map<string, SeedPoseEntry>>(new Map());
  const [saving, setSaving] = useState<string | null>(null);

  useEffect(() => {
    if (!enabled) return undefined;
    const controller = new AbortController();
    void (async () => {
      try {
        const items = await fetchAllPages<RobotInstance>(
          '/robot-instances',
          {},
          controller.signal,
        );
        setEntries(robotEntries(items));
      } catch {
        // A failed load does not block the screen: seeds are just missing while monitoring runs
        // on live data. Unlike a save failure, it is not something the user just did.
      }
    })();
    return () => controller.abort();
  }, [enabled]);

  const save = useCallback(async (robotId: string, pose: Pose | null): Promise<SeedSaveResult> => {
    setSaving(robotId);
    try {
      // Re-read the latest state and ETag: PUT replaces the whole row, so sending back the copy
      // from list time would overwrite changes made since.
      const current = await apiClient.getWithMeta<RobotInstance>(
        `/robot-instances/${robotId}`,
      );
      const body: EveryField<UpsertRobotInstance> = {
        model_id: current.data.model_id,
        serial_number: current.data.serial_number,
        capabilities_override: current.data.capabilities_override,
        capability_params_override: current.data.capability_params_override,
        organization_id: current.data.organization_id ?? null,
        seed_pose: pose,
      };
      const saved = await apiClient.putWithMeta<RobotInstance>(
        `/robot-instances/${robotId}`,
        body,
        { ifMatch: current.etag ?? undefined },
      );
      setEntries((prev) => {
        const next = new Map(prev);
        next.set(robotId, toEntry(saved.data));
        return next;
      });
      return 'saved';
    } catch (err) {
      if (err instanceof ApiError && err.status === 404) return 'unregistered';
      return { failed: err instanceof Error ? err.message : String(err) };
    } finally {
      setSaving(null);
    }
  }, []);

  return { entries, saving, save };
}
