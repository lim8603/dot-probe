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
  /**
   * 카탈로그에 **계열·릴리즈를 올린다** — 사다리 맨 위 한 칸만 닿는다
   * (서버 `require_package_register` = `MIN_DEVELOPER`, ADR-046 §3-1).
   *
   * ⚠ **#147 신설 — 이 표에 developer 칸이 없었다.** #142 가 서버에서 *"패키지
   * 등록이 Administrator 까지 열려 있다"* 를 고쳤는데, 클라에는 그 등급을 말할
   * 어휘 자체가 없어 화면이 `solution:write`(administrator)로 판정하고 있었다 —
   * 즉 **버튼은 보이고 요청은 403** 이었다. 포함관계에서 *"Admin 이 못 하는 것"*
   * 은 두 번째 축이 아니라 **맨 위에만 있는 능력**이다(Master #142).
   */
  | 'solution:package:register'
  /**
   * 호스트의 프로세스를 **강제로 죽인다** — 사다리 맨 위 한 칸 (Master #147).
   *
   * 정상 정지는 아래 축에 안전을 먼저 묻고 **거부를 존중한다**(#143). 강제 종료는
   * 그 질의를 건너뛴다 — 응답이 없어 물을 수가 없기 때문이고, 그래서 *"작업 중인
   * 로봇이었는가"* 를 아무도 판정하지 않은 채 프로세스가 사라진다. 운영자가
   * 급할 때 손이 가는 자리에 그 버튼을 두면 안 된다.
   *
   * **서버 계약이 섰다** (B46-B) — agent `CONTROL_FORCE_STOP`(pid 로 죽이고
   * `QuerySafety` 를 건너뛴다) + Solution `POST /sw-instances/{id}/force-stop`
   * (`require_force_stop` = developer, 개체 결속분은 관제 질의로 거절). 「무응답」
   * (B46-A)에서만 열리고, 화면이 그 상태·등급·결속 셋을 각각 툴팁으로 편다.
   */
  | 'solution:forceStop'
  | 'solution:operate'
  /** 승격(라이브 전환) — administrator 등급 이상 (#092, 서버 `require_administrator` 대응). */
  | 'solution:promote'
  | 'users:manage'
  | 'fleet:read'
  | 'fleet:manualTask'
  /**
   * 관제 맵에서 객체를 **끄고 켠다** — 영역 · 노드 · 링크 · 포트 · 설비 · 로봇의
   * 운영 오버라이드 (ADR-068 결정 5ⓑ). manager 등급 이상이고, 서버
   * `require_override_write` 와 마주 본다.
   *
   * **읽기는 가르지 않는다** — 무엇이 꺼져 있는지는 오퍼레이터도 알아야 하고,
   * 이 권한이 거는 것은 끄고 켜는 **행위**다(규칙 18: 못 쓰면 보이되 비활성).
   */
  | 'fleet:override'
  /**
   * 관제(fleet)의 **보존 설정을 바꾼다** — 운영현황 이력·리와인드 녹화 보존 기간
   * (ADR-056 S4, TASK-172). administrator 등급 이상(포함관계상 developer 포함),
   * 서버 `role_at_least_administrator` 와 마주 본다. 값 조회는 전 역할이 하되
   * (다이얼로그는 열린다) 저장만 이 권한으로 가른다.
   */
  | 'fleet:configRetention'
  /**
   * 솔루션 서버 **전역 설정**을 바꾼다 (TASK-176 ⑨ · Master #190 판정 8) — 일괄 추가
   * 접두어 기본값 등. administrator 등급 이상, 서버는 master-data 쓰기 계층(`require_master_write`)
   * 이 그대로 든다. 조회는 전 역할.
   */
  | 'settings:write'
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
  'fleet:override': 'manager',
  // 정의 변경 · 권한 부여 · 라이브 전환 · 세계를 흔드는 표면.
  'solution:write': 'administrator',
  'users:manage': 'administrator',
  'solution:promote': 'administrator',
  'simulation:read': 'administrator',
  'fleet:configRetention': 'administrator',
  'settings:write': 'administrator',
  // 사다리 맨 위 — Administrator 도 닿지 않는 칸이다 (#142 · #147).
  'solution:package:register': 'developer',
  'solution:forceStop': 'developer',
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
