import { ROLE_LADDER, type Role } from './authTypes';

/**
 * RBAC 권한 매트릭스 (ui_spec §7.1).
 *
 * 권한 모델은 **4단계 포함관계**다 (Master #142 — 단순한 권한관계를 유지하려고
 * 그렇게 정했다): developer ⊃ administrator ⊃ manager ⊃ operator. 그래서 규칙
 * 전부가 [`MINIMUM_ROLE`] 한 표로 표현되고, 예외 어휘가 필요 없다.
 *
 * ⚠ **#142 정정** — 이 파일은 역할마다 권한 Set 을 나열하는 형태였고, 그 형태가
 * 사다리를 뒤집어 놓고 있었다: `administrator` 는 `solution:promote` 를 가졌는데
 * `developer` 는 못 가져서 **administrator ⊃ developer** 였다. #092 의
 * *"승격은 Administrator 전용"* 을 「developer 는 못 한다」로 읽은 것이 뿌리이고,
 * 포함관계에서 그 말은 **administrator 등급 이상**을 뜻한다. 서버
 * `require_administrator` 가 같은 오독을 갖고 있었다.
 */
export type Permission =
  | 'solution:read'
  | 'solution:write'
  | 'solution:operate'
  /** 승격(라이브 전환) — administrator 등급 이상 (#092, 서버 `require_administrator` 대응). */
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
   */
  | 'simulation:read';

export type ViewKey = 'solution' | 'fleet' | 'robot' | 'analysis';

/**
 * 권한별 **최소 등급** — 이 표가 RBAC 의 전부다.
 *
 * 서버 `auth.rs` 의 `MIN_*` 상수와 1:1 로 마주 본다 (#101 Master 결정: 서버
 * 등급은 클라 매트릭스를 그대로 비춘다).
 */
const MINIMUM_ROLE: Record<Permission, Role> = {
  // 조회는 인증된 전 역할.
  'solution:read': 'operator',
  'fleet:read': 'operator',
  'robot:read': 'operator',
  'analysis:read': 'operator',
  // 현장 조작 — 운영자가 하는 일이다.
  'fleet:manualTask': 'operator',
  'robot:manualControl': 'operator',
  // 운영은 하되 정의는 못 고친다.
  'solution:operate': 'manager',
  // 정의 변경 · 권한 부여 · 라이브 전환 · 세계를 흔드는 표면.
  'solution:write': 'administrator',
  'users:manage': 'administrator',
  'solution:promote': 'administrator',
  'simulation:read': 'administrator',
};

function rank(role: Role): number {
  return ROLE_LADDER.indexOf(role);
}

/** `role` 이 `permission` 의 최소 등급에 닿는가. */
export function hasPermission(role: Role | undefined, permission: Permission): boolean {
  return role ? rank(role) <= rank(MINIMUM_ROLE[permission]) : false;
}

/** 뷰 접근 가능 여부 — 해당 뷰의 read 권한 보유로 판정. */
export function canAccessView(role: Role | undefined, view: ViewKey): boolean {
  return hasPermission(role, `${view}:read` as Permission);
}

/** 한 역할이 가진 권한 전부 — 화면이 목록으로 보여줄 때 쓴다. */
export function permissionsOf(role: Role): Permission[] {
  return (Object.keys(MINIMUM_ROLE) as Permission[]).filter((p) => hasPermission(role, p));
}
