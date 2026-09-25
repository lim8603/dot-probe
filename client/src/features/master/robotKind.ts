import { useEffect, useState } from 'react';
import { apiClient } from '../../api/client';
import { type components } from '../../api/types';

/**
 * The seven robot kinds, mirroring the server's `ROBOT_KINDS`.
 *
 * The kind decides the family (same table as the server's `family_of`), and the family decides the
 * instance fields: every non-fixed family (mobile, humanoid, quadruped) takes an initial position
 * X, Y, theta; the fixed family (cobot, manipulator) takes an installed position X, Y and base
 * heading theta plus the model's reach. The family also decides the allowed drives, which
 * `/robot-catalog` supplies.
 */
export const ROBOT_KINDS = ['agv', 'amr', 'forklift', 'cobot', 'manipulator', 'humanoid', 'quadruped'] as const;
export type RobotKind = (typeof ROBOT_KINDS)[number];
export type RobotFamily = components['schemas']['RobotFamily'];
export type RobotCatalog = components['schemas']['RobotCatalog'];

export function robotKindOf(value: unknown): RobotKind {
  return (ROBOT_KINDS as readonly string[]).includes(String(value)) ? (value as RobotKind) : 'amr';
}

export function familyOf(kind: RobotKind): RobotFamily {
  switch (kind) {
    case 'cobot':
    case 'manipulator':
      return 'fixed';
    case 'humanoid':
      return 'humanoid';
    case 'quadruped':
      return 'quadruped';
    default:
      return 'mobile';
  }
}

/** Fixed family: it does not travel, so it has an installed position instead of an initial one. */
export function isFixedKind(kind: RobotKind): boolean {
  return familyOf(kind) === 'fixed';
}

const EMPTY_CATALOG: RobotCatalog = { kinds: [], batteries: [], comms: [] };

/** Reads `/robot-catalog` (kinds with their drive sets, batteries, comms) once. */
export function useRobotCatalog(): RobotCatalog {
  const [catalog, setCatalog] = useState<RobotCatalog>(EMPTY_CATALOG);
  useEffect(() => {
    let alive = true;
    void apiClient
      .get<RobotCatalog>('/robot-catalog')
      .then((next) => {
        if (alive) setCatalog(next);
      })
      .catch(() => {
        if (alive) setCatalog(EMPTY_CATALOG);
      });
    return () => {
      alive = false;
    };
  }, []);
  return catalog;
}

/** Drives the kind allows; empty locks the field (fixed family). */
export function drivesFor(catalog: RobotCatalog, kind: RobotKind): string[] {
  return catalog.kinds.find((k) => k.id === kind)?.drives ?? [];
}
