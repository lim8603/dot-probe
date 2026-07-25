import {
  createEntityAdapter,
  createSlice,
  type PayloadAction,
} from '@reduxjs/toolkit';
import type {
  ConnectionStatus,
  EventCategory,
  FleetEvent,
  FleetUpdate,
  MissionLive,
  Pose,
  PoseSource,
  Robot,
} from './fleetTypes';

/**
 * fleet slice — 관제 실시간 상태 (ui_spec §2.4, §3.2.2)
 *
 * 핵심 규칙 두 가지.
 * 1. WS 실측(`livePose`)과 수동 시드(`seedPose`)를 분리 보관한다. WS 갱신은 오직
 *    `livePose` 만 건드리고 표시 위치는 `displayPose = livePose ?? seedPose` 로
 *    파생하므로, 실측이 한 번이라도 오면 수동 시드는 자동으로 후순위가 된다.
 * 2. **로봇은 상태, 이벤트는 시간축**(ui_spec §3.2.2). 로봇은 엔티티로 upsert 해
 *    현재값만 남기고, 이벤트는 링 버퍼에 누적한다 — 5 Hz 로 무한히 들어오는
 *    채널이라 상한이 없으면 세션이 길어질수록 메모리가 새고 타임라인 렌더가
 *    느려진다.
 */

/** 타임라인 보존 상한. 초과분은 오래된 쪽부터 버린다(Live Rewind 는 서버 스트림 소관). */
export const TIMELINE_LIMIT = 200;

const robotsAdapter = createEntityAdapter<Robot, string>({
  selectId: (robot) => robot.robotId,
});

export interface FleetState {
  robots: ReturnType<typeof robotsAdapter.getInitialState>;
  connectionStatus: ConnectionStatus;
  /** 마지막 FleetUpdate 의 sim_time_ms. */
  simTimeMs: number | null;
  /** 통합 타임라인 — 최신이 앞(내림차순). */
  timeline: FleetEvent[];
  /** 진행 중 미션 — 매 프레임 서버가 보내는 전량으로 교체한다(상태이지 이벤트가 아니다). */
  missions: MissionLive[];
  /** 운영자가 아직 읽지 않은 알람 수(칩 배지). */
  unreadAlarms: number;
  /** 선택된 필터 칩. */
  feedFilter: FeedFilter;
  /** 맵에서 선택한 로봇. */
  selectedRobotId: string | null;
}

/** 운영현황 필터 칩 — `all` + 서버 레인 4종(System 은 all 에서만 보인다). */
export type FeedFilter = 'all' | 'order' | 'mission' | 'robot' | 'alarm';

const FILTER_CATEGORY: Record<Exclude<FeedFilter, 'all'>, EventCategory> = {
  order: 'Order',
  mission: 'Mission',
  robot: 'Robot',
  alarm: 'Alarm',
};

const initialState: FleetState = {
  robots: robotsAdapter.getInitialState(),
  connectionStatus: 'disconnected',
  simTimeMs: null,
  timeline: [],
  missions: [],
  unreadAlarms: 0,
  feedFilter: 'all',
  selectedRobotId: null,
};

const fleetSlice = createSlice({
  name: 'fleet',
  initialState,
  reducers: {
    /** WS FleetUpdate 수신 — livePose·상태는 갱신하고 seedPose 는 보존한다. */
    fleetUpdateReceived(state, action: PayloadAction<FleetUpdate>) {
      const { sim_time_ms, robots, events, missions } = action.payload;
      if (typeof sim_time_ms === 'number') state.simTimeMs = sim_time_ms;

      // 형태가 어긋난 프레임(robots 누락 등) 방어 — best-effort fanout 이므로 조용히 무시.
      if (Array.isArray(robots)) {
        robotsAdapter.upsertMany(
          state.robots,
          robots.map((r) => {
            const existing = state.robots.entities[r.robot_id];
            return {
              robotId: r.robot_id,
              serialNumber: r.serial_number ?? null,
              livePose: { x: r.x, y: r.y, theta: r.theta },
              seedPose: existing?.seedPose ?? null,
              lastLiveMs: sim_time_ms,
              status: r.status,
              battery: r.battery,
              mode: r.mode,
              currentTask: r.current_task ?? null,
            } satisfies Robot;
          }),
        );
      }

      if (Array.isArray(missions)) state.missions = missions;

      if (Array.isArray(events) && events.length > 0) {
        // 최신이 앞. 한 틱 안의 이벤트는 서버가 발생 순으로 주므로 뒤집어 얹는다.
        state.timeline.unshift(...[...events].reverse());
        if (state.timeline.length > TIMELINE_LIMIT) {
          state.timeline.length = TIMELINE_LIMIT;
        }
        state.unreadAlarms += events.filter((e) => e.category === 'Alarm').length;
      }
    },

    /** 초기 위치 지정(수동 시드) — seedPose 설정. 엔티티가 없으면 생성하며 livePose 는 건드리지 않는다. */
    seedPoseSet(state, action: PayloadAction<{ robotId: string; pose: Pose }>) {
      const { robotId, pose } = action.payload;
      const existing = state.robots.entities[robotId];
      robotsAdapter.upsertOne(state.robots, {
        robotId,
        serialNumber: existing?.serialNumber ?? null,
        seedPose: pose,
        livePose: existing?.livePose ?? null,
        lastLiveMs: existing?.lastLiveMs ?? null,
        status: existing?.status ?? null,
        battery: existing?.battery ?? null,
        mode: existing?.mode ?? null,
        currentTask: existing?.currentTask ?? null,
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

    feedFilterChanged(state, action: PayloadAction<FeedFilter>) {
      state.feedFilter = action.payload;
      // 알람 레인을 열었다는 것은 곧 읽었다는 뜻 — 배지는 여기서 닫힌다.
      if (action.payload === 'alarm') state.unreadAlarms = 0;
    },

    /** 컨트롤 바 "모두 읽음" — 배지만 닫고 타임라인은 남긴다. */
    alarmsAcknowledged(state) {
      state.unreadAlarms = 0;
    },

    /** 컨트롤 바 "삭제" — 타임라인 비우기(서버 스트림은 그대로). */
    timelineCleared(state) {
      state.timeline = [];
      state.unreadAlarms = 0;
    },

    robotSelected(state, action: PayloadAction<string | null>) {
      state.selectedRobotId = action.payload;
    },
  },
});

export const {
  fleetUpdateReceived,
  seedPoseSet,
  seedPoseCleared,
  connectionStatusChanged,
  feedFilterChanged,
  alarmsAcknowledged,
  timelineCleared,
  robotSelected,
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

/** 선택된 칩이 통과시키는 이벤트만. `all` 은 System 까지 포함한다. */
export function filterTimeline(timeline: FleetEvent[], filter: FeedFilter): FleetEvent[] {
  if (filter === 'all') return timeline;
  const category = FILTER_CATEGORY[filter];
  return timeline.filter((event) => event.category === category);
}

/**
 * 딥링크(`/fleet?robot=<값>`) 대상 찾기 — 기준정보에서 넘어오면 serial,
 * 관제 내부 링크면 runtime id 라서 **둘 다** 받는다(B3).
 */
export function matchRobot(robots: Robot[], key: string | null): Robot | null {
  if (!key) return null;
  return (
    robots.find((r) => r.robotId === key) ??
    robots.find((r) => r.serialNumber !== null && r.serialNumber === key) ??
    null
  );
}
