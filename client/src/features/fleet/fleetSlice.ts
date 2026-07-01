import {
  createEntityAdapter,
  createSlice,
  type PayloadAction,
} from '@reduxjs/toolkit';
import type {
  ConnectionStatus,
  FleetUpdate,
  Pose,
  PoseSource,
  Robot,
} from './fleetTypes';

/**
 * fleet slice — 관제 실시간 로봇 상태 (ui_spec §2.4)
 *
 * 핵심 규칙: WS 실측(`livePose`)과 수동 시드(`seedPose`)를 분리 보관한다.
 * WS 갱신은 오직 `livePose` 만 건드리고 표시 위치는 `displayPose = livePose ?? seedPose`
 * 로 파생하므로, 실측이 한 번이라도 오면 수동 시드는 자동으로 후순위가 된다.
 */

const robotsAdapter = createEntityAdapter<Robot, string>({
  selectId: (robot) => robot.robotId,
});

export interface FleetState {
  robots: ReturnType<typeof robotsAdapter.getInitialState>;
  connectionStatus: ConnectionStatus;
  /** 마지막 FleetUpdate 의 sim_time_ms. */
  simTimeMs: number | null;
}

const initialState: FleetState = {
  robots: robotsAdapter.getInitialState(),
  connectionStatus: 'disconnected',
  simTimeMs: null,
};

const fleetSlice = createSlice({
  name: 'fleet',
  initialState,
  reducers: {
    /** WS FleetUpdate 수신 — livePose 만 갱신하고 seedPose 는 보존한다. */
    fleetUpdateReceived(state, action: PayloadAction<FleetUpdate>) {
      const { sim_time_ms, robots } = action.payload;
      if (typeof sim_time_ms === 'number') state.simTimeMs = sim_time_ms;
      // 형태가 어긋난 프레임(robots 누락 등) 방어 — best-effort fanout 이므로 조용히 무시.
      if (!Array.isArray(robots)) return;
      robotsAdapter.upsertMany(
        state.robots,
        robots.map((r) => {
          const existing = state.robots.entities[r.robot_id];
          return {
            robotId: r.robot_id,
            livePose: { x: r.x, y: r.y, theta: r.theta },
            seedPose: existing?.seedPose ?? null,
            lastLiveMs: sim_time_ms,
          } satisfies Robot;
        }),
      );
    },

    /** 초기 위치 지정(수동 시드) — seedPose 설정. 엔티티가 없으면 생성하며 livePose 는 건드리지 않는다. */
    seedPoseSet(state, action: PayloadAction<{ robotId: string; pose: Pose }>) {
      const { robotId, pose } = action.payload;
      const existing = state.robots.entities[robotId];
      robotsAdapter.upsertOne(state.robots, {
        robotId,
        seedPose: pose,
        livePose: existing?.livePose ?? null,
        lastLiveMs: existing?.lastLiveMs ?? null,
      });
    },

    /** 수동 시드 제거. 실측이 없는 seed-only 로봇은 표시할 것이 없으므로 엔티티째 제거(좀비 방지). */
    seedPoseCleared(state, action: PayloadAction<{ robotId: string }>) {
      const { robotId } = action.payload;
      const existing = state.robots.entities[robotId];
      if (!existing) return;
      if (existing.livePose) {
        robotsAdapter.updateOne(state.robots, { id: robotId, changes: { seedPose: null } });
      } else {
        robotsAdapter.removeOne(state.robots, robotId);
      }
    },

    connectionStatusChanged(state, action: PayloadAction<ConnectionStatus>) {
      state.connectionStatus = action.payload;
    },
  },
});

export const {
  fleetUpdateReceived,
  seedPoseSet,
  seedPoseCleared,
  connectionStatusChanged,
} = fleetSlice.actions;

export default fleetSlice.reducer;

// --- 셀렉터 ---------------------------------------------------------------
// RootState 순환 참조를 피하려 fleet 슬라이스만 아는 최소 형태로 정의한다.

type FleetSliceRoot = { fleet: FleetState };

export const robotsSelectors = robotsAdapter.getSelectors(
  (state: FleetSliceRoot) => state.fleet.robots,
);

/** 표시 위치 — 실측 우선, 없으면 수동 시드. (핵심 우선순위 규칙) */
export function displayPose(robot: Robot): Pose | null {
  return robot.livePose ?? robot.seedPose;
}

/** 표시 위치의 출처. */
export function poseSource(robot: Robot): PoseSource {
  if (robot.livePose) return 'live';
  if (robot.seedPose) return 'seed';
  return 'unknown';
}
