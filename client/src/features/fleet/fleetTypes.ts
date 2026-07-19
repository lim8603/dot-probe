/**
 * Fleet 도메인 타입 — 관제 실시간 로봇 위치 (ui_spec §2.4, §3.2.1)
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

/**
 * Redux fleet slice 의 로봇 엔티티.
 * livePose(WS 실측)와 seedPose(수동 시드)를 분리 보관하여
 * "실측이 오면 즉시 우선" 규칙을 파생 셀렉터(displayPose)로 자동 보장한다.
 */
export interface Robot {
  robotId: string;
  /** WS 실측 위치. 최우선. */
  livePose: Pose | null;
  /** 운영자 수동 지정(초기 위치 시드). livePose 부재 시에만 표시에 사용. */
  seedPose: Pose | null;
  /** 마지막 실측 갱신 시각 (FleetUpdate.sim_time_ms). */
  lastLiveMs: number | null;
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
 */
function isWireRobot(value: unknown): value is components['schemas']['RobotPosition'] {
  if (typeof value !== 'object' || value === null) return false;
  const robot = value as Record<string, unknown>;
  return (
    typeof robot.robot_id === 'string' &&
    typeof robot.x === 'number' &&
    typeof robot.y === 'number' &&
    typeof robot.theta === 'number'
  );
}

export function parseFleetUpdate(data: unknown): FleetUpdate | null {
  if (typeof data !== 'object' || data === null || Array.isArray(data)) return null;
  const frame = data as Record<string, unknown>;
  if (typeof frame.sim_time_ms !== 'number') return null;
  if (!Array.isArray(frame.events) || !frame.events.every((e) => typeof e === 'string')) {
    return null;
  }
  if (!Array.isArray(frame.robots) || !frame.robots.every(isWireRobot)) return null;
  return data as FleetUpdate;
}

/** WS 연결 상태 (ui_spec §2.4 StatusBar). */
export type ConnectionStatus = 'connecting' | 'connected' | 'disconnected';
