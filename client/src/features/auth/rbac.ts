import type { Role } from './authTypes';

/**
 * RBAC 권한 매트릭스 (ui_spec §7.1).
 *
 * 뷰 접근은 `<view>:read` 권한으로 판정한다.
 * - Administrator: 전체 접근 (승격 포함)
 * - Developer: 전체 접근 — 단 `solution:promote` 제외 (#092 Master 확정:
 *   라이브 전환은 Administrator 전용, 서버 `require_administrator` 대응).
 *   ALL_PERMISSIONS 는 "promote 를 제외한 공통 전체"다 — promote 를 여기
 *   추가하면 이 결정이 무너진다.
 * - Manager: 조회 + 솔루션 운영, 관제/주행/분석 전체
 * - Operator: 솔루션 조회만, 관제 조회+수동Task, 주행 조회+수동제어, 분석 조회만
 *
 * `users:manage`는 사용자 관리(생성/수정/삭제) 전용 키로, 서버의
 * `require_user_admin`(Developer/Administrator)과 1:1 대응한다 (IA-Q1, #088).
 */
export type Permission =
  | 'solution:read'
  | 'solution:write'
  | 'solution:operate'
  /** 승격(라이브 전환) — Administrator 전용 (#092 Master 확정, 서버 `require_administrator` 대응). */
  | 'solution:promote'
  | 'users:manage'
  | 'fleet:read'
  | 'fleet:manualTask'
  | 'robot:read'
  | 'robot:manualControl'
  | 'analysis:read'
  /**
   * 시뮬레이션 섹션 (ia_map §1, TASK-066 ②-a). 이 섹션만 **조회가 전 역할이
   * 아니다** — 여기 있는 조작은 세계를 흔들고, 현장 운영자가 볼 이유가 없다.
   *
   * 시안(`AppShell.dc.html`)은 축을 `Engineer · Developer` 로 적었지만 **Engineer 는
   * 우리 역할이 아니다** — 개념설계서가 처음부터 `SOL-USR-007` 로 넷을 고정했고
   * (`Developer > Administrator > Manager > Operator`) Engineer 는 어디에도 없다.
   * 시안이 모르고 그린 것이므로 **고칠 곳은 시안이다**(#139 Master 확정,
   * `design-context.md`). 여기서는 Developer/Administrator 로 연다.
   */
  | 'simulation:read';

export type ViewKey = 'solution' | 'fleet' | 'robot' | 'analysis';

const ALL_PERMISSIONS: Permission[] = [
  'solution:read',
  'solution:write',
  'solution:operate',
  'users:manage',
  'fleet:read',
  'fleet:manualTask',
  'robot:read',
  'robot:manualControl',
  'analysis:read',
  'simulation:read',
];

export const ROLE_PERMISSIONS: Record<Role, ReadonlySet<Permission>> = {
  developer: new Set(ALL_PERMISSIONS),
  administrator: new Set([...ALL_PERMISSIONS, 'solution:promote']),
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
