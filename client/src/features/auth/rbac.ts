import type { Role } from './authTypes';

/**
 * RBAC 권한 매트릭스 (ui_spec §7.1).
 *
 * 뷰 접근은 `<view>:read` 권한으로 판정한다.
 * - Developer/Administrator: 전체 접근
 * - Manager: 조회 + 솔루션 운영, 관제/주행/분석 전체
 * - Operator: 솔루션 조회만, 관제 조회+수동Task, 주행 조회+수동제어, 분석 조회만
 */
export type Permission =
  | 'solution:read'
  | 'solution:write'
  | 'solution:operate'
  | 'fleet:read'
  | 'fleet:manualTask'
  | 'robot:read'
  | 'robot:manualControl'
  | 'analysis:read';

export type ViewKey = 'solution' | 'fleet' | 'robot' | 'analysis';

const ALL_PERMISSIONS: Permission[] = [
  'solution:read',
  'solution:write',
  'solution:operate',
  'fleet:read',
  'fleet:manualTask',
  'robot:read',
  'robot:manualControl',
  'analysis:read',
];

export const ROLE_PERMISSIONS: Record<Role, ReadonlySet<Permission>> = {
  developer: new Set(ALL_PERMISSIONS),
  administrator: new Set(ALL_PERMISSIONS),
  manager: new Set([
    'solution:read',
    'solution:operate',
    'fleet:read',
    'fleet:manualTask',
    'robot:read',
    'robot:manualControl',
    'analysis:read',
  ]),
  operator: new Set([
    'solution:read',
    'fleet:read',
    'fleet:manualTask',
    'robot:read',
    'robot:manualControl',
    'analysis:read',
  ]),
};

export function hasPermission(role: Role | undefined, permission: Permission): boolean {
  return role ? ROLE_PERMISSIONS[role].has(permission) : false;
}

/** 뷰 접근 가능 여부 — 해당 뷰의 read 권한 보유로 판정. */
export function canAccessView(role: Role | undefined, view: ViewKey): boolean {
  return hasPermission(role, `${view}:read` as Permission);
}
