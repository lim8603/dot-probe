import {
  createEntityAdapter,
  createSlice,
  type PayloadAction,
} from '@reduxjs/toolkit';
import type {
  ChargerLive,
  ConnectionStatus,
  EventCategory,
  FleetEvent,
  FleetUpdate,
  MissionLive,
  Pose,
  PoseSource,
  Robot,
  ZoneLive,
} from './fleetTypes';

/**
 * fleet slice — 관제 실시간 상태 (ui_spec §2.4, §3.2.2)
 *
 * 핵심 규칙 두 가지.
 * 1. WS 실측(`livePose`)과 수동 시드(`seedPose`)를 분리 보관한다. WS 갱신은 오직
 *    `livePose` 만 건드리고 표시 위치는 `displayPose = livePose ?? seedPose` 로
 *    파생하므로, 실측이 한 번이라도 오면 수동 시드는 자동으로 후순위가 된다.
 *    **여기서 "실측"은 서버가 `localized: true` 로 보낸 것만이다(이월 A4-a).**
 *    측위 전 로봇도 프레임에 x/y/theta 를 담아 오지만 그건 자리표시자이므로
 *    `livePose` 로 승격하지 않는다 — 승격하면 시드가 항상 원점에 지고, 지정
 *    자체가 화면에서 아무 일도 하지 않는 것처럼 보인다.
 * 2. **로봇은 상태, 이벤트는 시간축**(ui_spec §3.2.2). 로봇은 엔티티로 upsert 해
 *    현재값만 남기고, 이벤트는 링 버퍼에 누적한다 — 5 Hz 로 무한히 들어오는
 *    채널이라 상한이 없으면 세션이 길어질수록 메모리가 새고 타임라인 렌더가
 *    느려진다.
 */

/** 타임라인 보존 상한. 초과분은 오래된 쪽부터 버린다(Live Rewind 는 서버 스트림 소관). */
export const TIMELINE_LIMIT = 200;

/** 이동 궤적 보존 상한(점). 5 Hz 스트림이라 상한이 없으면 세션만큼 자란다. */
export const TRAIL_LIMIT = 240;

/** 궤적에 점을 더하는 최소 이동 거리(m) — 정지 중 지터가 궤적을 살찌우지 않게. */
const TRAIL_MIN_STEP_M = 0.15;

/** 실측 pose 를 궤적에 누적한다 — 움직였을 때만, 상한까지. */
function extendTrail(
  trail: Array<[number, number]>,
  pose: Pose | null,
): Array<[number, number]> {
  if (!pose) return trail;
  const last = trail[trail.length - 1];
  if (last) {
    const dx = pose.x - last[0];
    const dy = pose.y - last[1];
    if (dx * dx + dy * dy < TRAIL_MIN_STEP_M * TRAIL_MIN_STEP_M) return trail;
  }
  const next: Array<[number, number]> = [...trail, [pose.x, pose.y]];
  return next.length > TRAIL_LIMIT ? next.slice(next.length - TRAIL_LIMIT) : next;
}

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
  /** 존 점유/예약 (B11) — 매 프레임 전량 교체. 없는 존 = 빈 존. */
  zones: ZoneLive[];
  /** 충전 스테이션 상태 (B11) — 매 프레임 전량 교체. */
  chargers: ChargerLive[];
  /** 운영자가 아직 읽지 않은 알람 수(칩 배지). */
  unreadAlarms: number;
  /** 선택된 필터 칩. */
  feedFilter: FeedFilter;
  /**
   * 통계 칸으로 좁힌 2차 필터(로봇=로스터 상태, 알람=심각도, 미션=진행 상태).
   * 칩을 바꾸면 의미가 달라지므로 함께 풀린다.
   */
  statusFilter: string | null;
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
  zones: [],
  chargers: [],
  unreadAlarms: 0,
  feedFilter: 'all',
  statusFilter: null,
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
        // 프레임은 등록된 로봇 **전량**이다. 빠진 로봇은 더 이상 존재하지 않으니
        // 걷어낸다 — 남겨두면 관제 서버가 재시작해 id 가 새로 발급될 때마다
        // 유령이 쌓여 "로봇 4대"처럼 실제와 어긋난 수를 보여준다.
        // 수동 시드만 있는 항목은 클라 소유라 남긴다(실측이 온 적 없다).
        const present = new Set(robots.map((r) => r.robot_id));
        const stale = state.robots.ids.filter((id) => {
          const robot = state.robots.entities[id];
          return robot?.lastFrameMs != null && !present.has(String(id));
        });
        if (stale.length > 0) robotsAdapter.removeMany(state.robots, stale);
        // 선택은 **실제로 사라진 로봇**일 때만 푼다. "프레임에 없다"를 기준으로
        // 삼으면 시드 전용 로봇(프레임에 없는 게 정상)을 고른 순간 다음 틱에
        // 선택이 풀려 버린다.
        if (state.selectedRobotId !== null && stale.includes(state.selectedRobotId)) {
          state.selectedRobotId = null;
        }

        robotsAdapter.upsertMany(
          state.robots,
          robots.map((r) => {
            const existing = state.robots.entities[r.robot_id];
            // 측위 전 로봇의 x/y/theta 는 자리표시자다 (이월 A4-a) — 위치로
            // 받으면 원점에 마커가 서고 시드가 그것에 진다.
            const livePose = r.localized ? { x: r.x, y: r.y, theta: r.theta } : null;
            return {
              robotId: r.robot_id,
              serialNumber: r.serial_number ?? null,
              livePose,
              seedPose: existing?.seedPose ?? null,
              lastFrameMs: sim_time_ms,
              status: r.status,
              battery: r.battery,
              mode: r.mode,
              currentTask: r.current_task ?? null,
              route: Array.isArray(r.route) ? r.route : [],
              // 궤적도 실측만 잇는다 — 자리표시자 좌표를 이으면 원점발 가짜
              // 꼬리가 생긴다.
              trail: extendTrail(existing?.trail ?? [], livePose),
            } satisfies Robot;
          }),
        );
      }

      if (Array.isArray(missions)) state.missions = missions;
      if (Array.isArray(action.payload.zones)) state.zones = action.payload.zones;
      if (Array.isArray(action.payload.chargers)) state.chargers = action.payload.chargers;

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
        lastFrameMs: existing?.lastFrameMs ?? null,
        status: existing?.status ?? null,
        battery: existing?.battery ?? null,
        mode: existing?.mode ?? null,
        currentTask: existing?.currentTask ?? null,
        route: existing?.route ?? [],
        trail: existing?.trail ?? [],
      });
    },

    /**
     * 수동 시드 제거. 서버가 모르는 seed-only 로봇은 남길 근거가 없으므로
     * 엔티티째 제거한다(좀비 방지).
     *
     * 판별은 `livePose` 가 아니라 `lastFrameMs` 다 — 측위 전 로봇도 `livePose`
     * 가 null 이라, 그걸로 가르면 서버가 아는 로봇을 지웠다가 다음 틱에 되살려
     * 선택이 풀린다.
     */
    seedPoseCleared(state, action: PayloadAction<{ robotId: string }>) {
      const { robotId } = action.payload;
      const existing = state.robots.entities[robotId];
      if (!existing) return;
      if (existing.lastFrameMs != null) {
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
      // 2차 필터는 칩마다 어휘가 다르다(로봇=상태, 알람=심각도) — 칩이 바뀌면
      // 이전 값은 의미를 잃으므로 함께 푼다.
      state.statusFilter = null;
      // 알람 레인을 열었다는 것은 곧 읽었다는 뜻 — 배지는 여기서 닫힌다.
      if (action.payload === 'alarm') state.unreadAlarms = 0;
    },

    /** 통계 칸 클릭 — 같은 값을 다시 누르면 해제(토글). */
    statusFilterToggled(state, action: PayloadAction<string>) {
      state.statusFilter = state.statusFilter === action.payload ? null : action.payload;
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
  statusFilterToggled,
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

/**
 * 알람 심각도 묶음 — 서버는 발원지 어휘 그대로(`Emergency`/`Critical`/
 * `Warning`/…)를 보내고, 운영자가 고르는 것은 세 단계다.
 */
export type Severity = 'critical' | 'warning' | 'info';

export function severityOf(event: FleetEvent): Severity {
  const raw = (event.severity ?? '').toLowerCase();
  if (raw === 'emergency' || raw === 'critical') return 'critical';
  if (raw === 'warning') return 'warning';
  return 'info';
}

/** 미션 진행 상태 묶음 — 서버 `state` 이름을 두 갈래로 접는다. */
export function missionIsActive(mission: MissionLive): boolean {
  return mission.state.toLowerCase().startsWith('running');
}

/**
 * 선택된 칩(+ 통계 칸으로 좁힌 2차 필터)이 통과시키는 이벤트만.
 * `all` 은 System 까지 포함한다.
 */
export function filterTimeline(
  timeline: FleetEvent[],
  filter: FeedFilter,
  statusFilter: string | null = null,
): FleetEvent[] {
  const lane = filter === 'all' ? timeline : timeline.filter((e) => e.category === FILTER_CATEGORY[filter]);
  if (!statusFilter) return lane;
  if (filter === 'alarm') return lane.filter((e) => severityOf(e) === statusFilter);
  return lane;
}

/** 로스터에 남길 로봇 — 통계 칸으로 상태를 좁혔으면 그 상태만. */
export function filterRoster(robots: Robot[], statusFilter: string | null): Robot[] {
  if (!statusFilter) return robots;
  return robots.filter((robot) => robot.status === statusFilter);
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
