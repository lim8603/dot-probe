/**
 * Fleet 도메인 타입 — 관제 실시간 로봇 위치 (ui_spec §2.4, §3.2.1)
 */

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

/** Fleet 서버 WS `/ws` 가 200ms 마다 push 하는 메시지 (servers/fleet/src/serve.rs `FleetUpdate`). */
export interface FleetUpdate {
  sim_time_ms: number;
  robots: Array<{
    robot_id: string;
    x: number;
    y: number;
    theta: number;
  }>;
  events: string[];
}

/** WS 연결 상태 (ui_spec §2.4 StatusBar). */
export type ConnectionStatus = 'connecting' | 'connected' | 'disconnected';
