/**
 * Fleet 도메인 타입 — 관제 실시간 상태 (ui_spec §2.4, §3.2)
 */
import type { components } from '../../api/generatedFleet';

/** 로봇 pose — x,y(미터), theta(라디안). Fleet WS `FleetUpdate.robots[]` 및 수동 시드 공통. */
export interface Pose {
  x: number;
  y: number;
  theta: number;
}

/** 위치 출처 — live(실측, 최우선) / seed(수동 지정) / unknown(둘 다 없음). */
export type PoseSource = 'live' | 'seed' | 'unknown';

/** 로스터 상태 — 판정 주체는 서버(wire.rs `roster_status`). 클라는 표시만 한다. */
export type RobotStatus = components['schemas']['RobotStatus'];

const ROBOT_STATUSES: readonly RobotStatus[] = ['Ready', 'Working', 'Charging', 'Fault', 'Offline'];

/**
 * 프레임의 상태 문자열 → 아는 값만 통과, 나머지는 null(「알 수 없음」).
 * 분리 이전 되감기 세그먼트나 새 서버 값이 색 표를 벗어나면 화면 전체가 넘어진다.
 */
export function toRobotStatus(value: unknown): RobotStatus | null {
  return ROBOT_STATUSES.includes(value as RobotStatus) ? (value as RobotStatus) : null;
}

/** 타임라인 레인 — 운영현황 필터 칩과 1:1 (ui_spec §3.2.2). */
export type EventCategory = components['schemas']['EventCategory'];

/** 서버가 평탄화해 보내는 타임라인 프레임. 문구는 클라가 i18n 으로 만든다. */
export type FleetEvent = components['schemas']['FleetEvent'];

/** 진행 중 임무 요약. */
export type MissionLive = components['schemas']['MissionLive'];

/**
 * 주문 1건의 실시간 상태 (TASK-066 ①).
 *
 * 종료된 주문도 잠시 남아서 온다 — 완료되는 순간 행이 사라지면 운영자가
 * 왜 끝났는지 읽기 전에 없어진다(서버가 개수로 보존, `TERMINAL_ORDER_RETENTION`).
 */
export type OrderLive = components['schemas']['OrderLive'];

/** 로봇 1건의 실시간 상태(서버 계약). */
export type RobotLive = components['schemas']['RobotLive'];

/** 존 점유/예약 상태 — 프레임에 없는 존은 "빈 존"이다 (B11). */
export type ZoneLive = components['schemas']['ZoneLive'];

/** 충전 스테이션 상태 (B11). id 는 오버레이 설비 id 와 조인된다. */
export type ChargerLive = components['schemas']['ChargerLive'];

/**
 * 상시 활성 알람 1건 (B20 · ADR-054). 상시 활성 알람 패널의 원천 —
 * Fleet 이 `AlarmManager` 로 든 현재 활성 집합이고, 타임라인 이벤트 레인의
 * 일시적 알람과 다르다(오더 알람은 이벤트로 남는다, ADR-050). 해소되면
 * 다음 프레임에서 사라진다(운영자가 누르는 ack 가 아니다).
 */
export type AlarmLive = components['schemas']['AlarmLive'];

/**
 * 운영현황 하루 이력 집계 (ADR-056, TASK-172) — `/timeline/summary` 응답.
 * 심각/경고/정보 카운트의 원천: 서버가 **오늘**(달력일) 창을 인덱스에서 집계한
 * 것이라 세션 내내 누적하지 않고 자정에 리셋된다. 클라 200-cap 파생 대체.
 */
export type TimelineSummary = components['schemas']['TimelineSummary'];
export type TimelineCount = components['schemas']['TimelineCount'];
export type TimelineThroughput = components['schemas']['TimelineThroughput'];
/** `/timeline/list` 응답 — 오늘 이벤트 페이지(최신순) + 다음 커서 (S2b). */
export type TimelineList = components['schemas']['TimelineList'];
export type TimelineRow = components['schemas']['TimelineRow'];

/**
 * 보존 설정 (ADR-056 S4) — 두 녹화 축의 보존 기간 + 읽기전용 경계.
 * `GET /config/retention` 응답, `PUT` 이 그대로 되돌려 준다.
 */
export type RetentionSettings = components['schemas']['RetentionSettings'];
/** `PUT /config/retention` 요청 본문 — 두 보존 값(각각 ≥1). */
export type RetentionUpdate = components['schemas']['RetentionUpdate'];

/**
 * Redux fleet slice 의 로봇 엔티티.
 * livePose(WS 실측)와 seedPose(수동 시드)를 분리 보관하여
 * "실측이 오면 즉시 우선" 규칙을 파생 셀렉터(displayPose)로 자동 보장한다.
 */
export interface Robot {
  robotId: string;
  /** 기준정보 조인 키(`robot_instances.serial_number`). 서버가 알 때만 채워진다. */
  serialNumber: string | null;
  /**
   * WS 실측 위치. 최우선.
   *
   * 서버가 `localized: false` 로 보낸 로봇은 **여기가 null 이다** (이월 A4-a) —
   * 프레임에 x/y/theta 가 들어 있어도 그건 측위 전의 자리표시자이지 위치가
   * 아니다. 그대로 받으면 아직 자기 위치를 모르는 로봇이 원점에 서 있는 것으로
   * 그려지고, 운영자가 찍어 준 시드가 아무도 재지 않은 (0,0) 에 진다.
   */
  livePose: Pose | null;
  /** 운영자 수동 지정(초기 위치 시드). livePose 부재 시에만 표시에 사용. */
  seedPose: Pose | null;
  /**
   * 마지막으로 이 로봇이 **서버 프레임에 담겨 온** 시각 (FleetUpdate.sim_time_ms).
   *
   * 곧 "서버가 아는 로봇인가"의 판별자다 — 시드만 찍어 둔 항목(클라 소유)은
   * null 로 남는다. `livePose` 로 대신 판별하면 안 된다: 측위 전 로봇도
   * `livePose` 가 null 이라 시드 전용 항목과 구분되지 않는다.
   */
  lastFrameMs: number | null;
  /** 로스터 상태 — 실측 프레임을 한 번도 못 받았으면 null. */
  status: RobotStatus | null;
  /** 배터리 SoC 0.0–1.0. */
  battery: number | null;
  /**
   * 보고 속도 (m/s). 작업 중인데 0 이면 스톨 후보다 — 그 판정이 이 필드의
   * 유일한 소비처이므로(KPI 스트립), 마커·팝업은 이 값을 읽지 않는다.
   */
  velocity: number | null;
  /**
   * 보고된 **운영 모드** — 사람이 물리 열쇠로 정하고 소프트웨어는 읽기만 한다
   * (ISO 3691-4 · IEC 60204-1 §9.2.3.5, TASK-166).
   *
   * ⚠ **이 문자열의 뜻이 한 번 바뀌었다.** 분리 이전 프레임에서는 같은 칸이
   * 활동·이상까지 담은 8값이었다(`Idle` · `Navigating` · `Fault` …). 되감기가
   * 그런 세그먼트를 재생하므로 **값만 보고 모드라고 단정하면 안 된다** —
   * 판별자는 `runState` 의 존재다(아래).
   */
  mode: string | null;
  /**
   * 실행 상태 · 보류 · 이상 — ③ 에서 프레임에 실린 나머지 두 축과 한 불.
   *
   * **`undefined` 는 「값이 없다」가 아니라 「이 프레임은 축 분리 이전에
   * 녹화됐다」는 뜻이다.** 보존 창이 24시간이라 한 릴리즈 동안 두 모양이 섞여
   * 들어온다. `null` 로 눕히면 그 구분이 사라지므로 그대로 둔다.
   */
  runState?: string;
  /** 보류 여부. `undefined` = 분리 이전 세그먼트. */
  paused?: boolean;
  /** 보고된 이상. `undefined` = 분리 이전 세그먼트. */
  fault?: string;
  /**
   * 비상정지 해제 주체 — 현장에서 풀어야 하는가(`Manual`), 원격인가(`Remote`).
   * 비상정지가 아니면 `null`. 운영자의 **다음 행동**이 갈리는 정보다.
   */
  estopRelease?: string | null;
  /**
   * 현장이 이 로봇을 사용 중으로 두었는가 (ADR-068).
   *
   * **상태와 별개의 축이다.** 작업 중에 끈 로봇은 들고 있는 것을 계속 나른다 —
   * 오버라이드는 **새** 작업을 막을 뿐 이미 준 작업을 되부르지 않는다 — 그래서 한
   * 로봇이 `Working` 이면서 동시에 사용 안 함일 수 있다.
   *
   * 로봇은 설계층이 없으므로(결정 3) 값은 오버라이드 아니면 없음이고, 없음은
   * 사용 중을 뜻한다. `undefined` 는 **이 필드가 생기기 전에 녹화된 되감기
   * 세그먼트**라는 뜻이라 `false` 로 눕히지 않는다 — 기능이 없던 때에는 아무것도
   * 끌 수 없었으므로 사용 중으로 읽는 것이 맞다.
   */
  enabled?: boolean;
  /** 실행 중 task id. */
  currentTask: string | null;
  /**
   * 계획 경로 — 서버가 라우팅한 노드 id 체인 (B11). 좌표는 싣지 않는다:
   * 화면은 라이브 솔루션 오버레이의 노드 좌표로 해석해, 경로와 라우트 그래프가
   * 한 기하를 공유한다. 라우팅된 태스크가 없으면 빈 배열.
   */
  route: string[];
  /**
   * 이동 궤적 — 실측(`localized`) 위치의 최근 폴리라인 (B11, 클라 보유).
   * 서버 계약이 아니라 화면 상태다: 서버는 현재를 말하고, "지나온 자리"는
   * 프레임을 받아 온 쪽만 알 수 있다. 상한은 slice 가 관리한다.
   */
  trail: Array<[number, number]>;
}

/**
 * Fleet 서버 WS `/ws` 가 매 틱 push 하는 메시지 — 계약 SSOT 는 서버 스키마
 * (`servers/fleet/openapi.json` → `npm run gen:api:fleet`, ADR-025). 수동
 * 미러링 금지: 서버 필드 변경은 codegen 드리프트 가드가 잡는다.
 */
export type FleetUpdate = components['schemas']['FleetUpdate'];

/**
 * WS 프레임 런타임 가드 — `JSON.parse` 무검증 캐스트 대체(ADR-025).
 * 형태가 어긋난 유효 JSON 프레임을 store 앞에서 걸러낸다(best-effort 채널이라
 * drop, throw 아님).
 *
 * 필수 필드만 본다. 낙관적으로 넓히면 가드가 아니고, 선택 필드까지 요구하면
 * 서버가 필드를 하나 늘릴 때마다 프레임이 통째로 버려진다.
 */
function isWireRobot(value: unknown): value is RobotLive {
  if (typeof value !== 'object' || value === null) return false;
  const robot = value as Record<string, unknown>;
  return (
    typeof robot.robot_id === 'string' &&
    typeof robot.x === 'number' &&
    typeof robot.y === 'number' &&
    typeof robot.theta === 'number' &&
    typeof robot.status === 'string'
  );
}

function isWireEvent(value: unknown): value is FleetEvent {
  if (typeof value !== 'object' || value === null) return false;
  const event = value as Record<string, unknown>;
  return (
    typeof event.sim_time_ms === 'number' &&
    typeof event.kind === 'string' &&
    typeof event.category === 'string'
  );
}

function isWireMission(value: unknown): value is MissionLive {
  if (typeof value !== 'object' || value === null) return false;
  const mission = value as Record<string, unknown>;
  return typeof mission.mission_id === 'string' && typeof mission.state === 'string';
}

export function parseFleetUpdate(data: unknown): FleetUpdate | null {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) return null;
  const frame = data as Record<string, unknown>;
  if (typeof frame.sim_time_ms !== 'number') return null;
  if (!Array.isArray(frame.events) || !frame.events.every(isWireEvent)) return null;
  if (!Array.isArray(frame.robots) || !frame.robots.every(isWireRobot)) return null;
  if (!Array.isArray(frame.missions) || !frame.missions.every(isWireMission)) return null;
  return data as FleetUpdate;
}

/** WS 연결 상태 (ui_spec §2.4 StatusBar). */
export type ConnectionStatus = 'connecting' | 'connected' | 'disconnected';

/** Live Rewind 스트림 항목 (`GET /rewind`, ADR-003). */
export type RewindEntry = components['schemas']['RewindEntry'];
export type RewindManifest = components['schemas']['RewindManifest'];
export type RewindSegment = components['schemas']['RewindSegment'];

/**
 * 프레임 항목의 `kind` 판별자 — payload 가 그 순간의 `FleetUpdate` JSON 이다
 * (서버 `wire::REWIND_FRAME_KIND` 와 같은 철자, 계약은 openapi 문서).
 */
export const REWIND_FRAME_KIND = 'Frame';
