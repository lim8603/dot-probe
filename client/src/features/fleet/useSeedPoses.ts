import { useCallback, useEffect, useRef, useState } from 'react';
import { apiClient, buildPageQuery } from '../../api/client';
import type { components } from '../../api/generated';
import type { Pose } from './fleetTypes';

type RobotInstance = components['schemas']['RobotInstance'];
type UpsertRobotInstance = components['schemas']['UpsertRobotInstance'];

/** A robot instance's stored seed pose, keyed by serial number. */
export interface SeedPoseEntry {
  instanceId: string;
  serialNumber: string;
  pose: Pose | null;
}

/** Narrows `seed_pose`, which the contract types as `unknown` (utoipa emits only a description). */
function toPose(value: unknown): Pose | null {
  if (typeof value !== 'object' || value === null) return null;
  const { x, y, theta } = value as Record<string, unknown>;
  if (typeof x !== 'number' || typeof y !== 'number' || typeof theta !== 'number') return null;
  return { x, y, theta };
}

export interface SeedPoseStore {
  /** Serial number to stored seed; empty until loaded. */
  entries: Map<string, SeedPoseEntry>;
  /** Serial number being saved or cleared, used to lock its buttons. */
  saving: string | null;
  /** Last save failure; swallowing it would make a seed silently vanish on the next visit. */
  error: string | null;
  save: (serialNumber: string, pose: Pose | null) => Promise<boolean>;
}

/**
 * Persistent store of initial (seed) poses, linking the monitoring view to master data.
 *
 * Robots are matched by **serial number**: `robot_instances.serial_number` in master data and
 * `FleetUpdate.robots[].serial_number` on the live stream. The runtime `robot_id` is issued by
 * Fleet and does not exist in master data.
 *
 * `UpsertRobotInstance` is a full replacement, not a PATCH: an omitted field is erased. Each save
 * therefore re-reads the latest instance, sends every other field back unchanged, and sends the
 * `ETag` it received as `If-Match`.
 */
export function useSeedPoses(enabled: boolean): SeedPoseStore {
  const [entries, setEntries] = useState<Map<string, SeedPoseEntry>>(new Map());
  const [saving, setSaving] = useState<string | null>(null);
  const [error, setError] = useState<string | null>(null);
  // Mirrors the latest entries so `save` stays stable and never re-reads the list.
  const entriesRef = useRef(entries);
  entriesRef.current = entries;

  useEffect(() => {
    if (!enabled) return undefined;
    const controller = new AbortController();
    void (async () => {
      try {
        // The server caps pages at 100 (`MAX_PAGE_SIZE`), so keep reading until a short page.
        const collected = new Map<string, SeedPoseEntry>();
        for (let page = 0; ; page += 1) {
          const query = buildPageQuery({ page, pageSize: 100 });
          const body = await apiClient.get<{ items: RobotInstance[] }>(
            `/robot-instances${query}`,
            { signal: controller.signal },
          );
          const items = body.items ?? [];
          for (const item of items) {
            collected.set(item.serial_number, {
              instanceId: item.id,
              serialNumber: item.serial_number,
              pose: toPose(item.seed_pose),
            });
          }
          if (items.length < 100) break;
        }
        setEntries(collected);
      } catch {
        // A failed load does not block the screen: seeds are just missing while monitoring runs
        // on live data. Unlike a save failure, it is not something the user just did.
      }
    })();
    return () => controller.abort();
  }, [enabled]);

  const save = useCallback(async (serialNumber: string, pose: Pose | null) => {
    const entry = entriesRef.current.get(serialNumber);
    if (!entry) {
      // Live robot without a master data instance (simulator-made or not registered yet):
      // there is nowhere to store the seed, so say so.
      setError(`unregistered:${serialNumber}`);
      return false;
    }
    setSaving(serialNumber);
    setError(null);
    try {
      // Re-read the latest state and ETag: PUT replaces the whole row, so sending back the copy
      // from list time would overwrite changes made since.
      const current = await apiClient.getWithMeta<RobotInstance>(
        `/robot-instances/${entry.instanceId}`,
      );
      const body: UpsertRobotInstance = {
        model_id: current.data.model_id,
        serial_number: current.data.serial_number,
        capabilities_override: current.data.capabilities_override,
        capability_params_override: current.data.capability_params_override,
        organization_id: current.data.organization_id ?? null,
        seed_pose: pose,
      };
      const saved = await apiClient.putWithMeta<RobotInstance>(
        `/robot-instances/${entry.instanceId}`,
        body,
        { ifMatch: current.etag ?? undefined },
      );
      setEntries((prev) => {
        const next = new Map(prev);
        next.set(serialNumber, {
          instanceId: saved.data.id,
          serialNumber: saved.data.serial_number,
          pose: toPose(saved.data.seed_pose),
        });
        return next;
      });
      return true;
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      return false;
    } finally {
      setSaving(null);
    }
  }, []);

  return { entries, saving, error, save };
}
