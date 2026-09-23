import {
  createEntityAdapter,
  createSlice,
  type PayloadAction,
} from '@reduxjs/toolkit';
import type {
  AlarmLive,
  ChargerLive,
  ConnectionStatus,
  EventCategory,
  FleetEvent,
  FleetUpdate,
  MissionLive,
  OrderLive,
  Pose,
  PoseSource,
  Robot,
  ZoneLive,
} from './fleetTypes';
import { toRobotStatus } from './fleetTypes';
import { frameAt, type RewindFrame, type RewindWindow } from './fleetRewind';
import type { OpsSeverityCounts } from './fleetOpsHistory';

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

/**
 * 타임라인 이벤트 동일성 키 — 시드(녹화 창)와 라이브 프레임의 경계 중복을
 * 거른다(#169). 서버 이벤트엔 안정적 id 가 없어 관측 가능한 필드로 짓는다.
 */
export function timelineKey(e: FleetEvent): string {
  return `${e.sim_time_ms}|${e.kind}|${e.category}|${e.robot_id ?? ''}|${e.detail ?? ''}`;
}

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

/** 되감기 재생 모드 — `live` 는 되감기 아님(팬아웃 그대로). */
export type RewindMode = 'live' | 'paused' | 'playing';

/** 재생 배속. */
export type RewindSpeed = 1 | 2 | 4;

/**
 * Live Rewind 상태 (ADR-042 재생기, TASK-157 ③).
 *
 * **모드는 배타다**: `live` 가 아닌 동안 화면은 `frames` 의 재생 프레임을
 * 읽고, 계속 도착하는 라이브 프레임은 뒤에서 엔티티만 갱신한다(적용 차단이
 * 아니라 **표시 원천 전환** — 라이브 복귀가 즉시 최신으로 재동기되는 이유).
 * `windowStartMs..windowEndMs` 는 **타임라인**(manifest 가 말한 녹화의 범위,
 * 우단 = 진입 시점의 "지금")이고, `frames` 는 그중 재생 헤드 주변의
 * **창 버퍼**다 — 전체 이력은 이제 클라에 실리지 않는다.
 */
export interface RewindState {
  mode: RewindMode;
  speed: RewindSpeed;
  /** 재생 위치 (sim ms). `live` 모드에서는 의미 없음. */
  playheadMs: number;
  windowStartMs: number;
  windowEndMs: number;
  /** 오래된 순 프레임 — 재생 헤드 주변 창 버퍼(표시 원천). */
  frames: RewindFrame[];
  /** 버퍼 프레임들이 실어 온 이벤트(오래된 순) — 타임라인 마커. */
  events: FleetEvent[];
  /**
   * 타임라인 이벤트 마커 표시 여부 (#119 Master 지시 — 로봇 수가 많으면
   * 마커가 타임라인을 뒤덮으므로 끌 수 있어야 한다).
   */
  showEventMarks: boolean;
  loading: boolean;
  /** `unavailable` = 서버에 스트림 미구성(503) / `error` = 그 외 실패. */
  error: 'unavailable' | 'error' | null;
}

const initialRewind: RewindState = {
  mode: 'live',
  speed: 2, // 시안 기본값 — 10분 창을 1× 로 훑기엔 길다.
  playheadMs: 0,
  windowStartMs: 0,
  windowEndMs: 0,
  frames: [],
  events: [],
  showEventMarks: true,
  loading: false,
  error: null,
};

/** 오늘 목록 「더 보기」 상태 (ADR-056 S2b) — 서버 `/timeline/list` 페이지 누적. */
export interface OpsMoreState {
  /** `timeline` 뒤(더 오래된 오늘 이벤트) — 서버 페이지에서 당겨 얹은 것. */
  older: FleetEvent[];
  /** 다음(더 오래된) 페이지 커서. `null` = 아직 첫 페이지 전 또는 소진. */
  nextCursor: number | null;
  /** 첫 페이지를 받았는가(접속 후 1회). */
  initialized: boolean;
  /** 더 당길 게 없다(마지막 페이지 도달). */
  exhausted: boolean;
  loading: boolean;
}

const initialOpsMore: OpsMoreState = {
  older: [],
  nextCursor: null,
  initialized: false,
  exhausted: false,
  loading: false,
};

/** 되감기 진입 시 우단에서 물러서는 폭 — "방금 그 장면"이 진입 동기다(시안). */
const REWIND_ENTRY_BACK_MS = 6_000;

/** 우단에서 이 안쪽으로 스크럽하면 라이브로 스냅한다(시안 — 1초 미만 과거는 과거가 아니다). */
const REWIND_LIVE_SNAP_MS = 1_000;

/** 되감기 상태를 라이브로 되돌린다 — 사용자 선택(마커 표시)만 남긴다. */
function resetRewind(state: { rewind: RewindState }) {
  state.rewind = { ...initialRewind, showEventMarks: state.rewind.showEventMarks };
}

export interface FleetState {
  robots: ReturnType<typeof robotsAdapter.getInitialState>;
  connectionStatus: ConnectionStatus;
  /** 마지막 FleetUpdate 의 sim_time_ms. */
  simTimeMs: number | null;
  /** 마지막 FleetUpdate 의 벽시계 시각(epoch ms) — 되감기 로컬시간 앵커. */
  wallTimeMs: number | null;
  /**
   * 마지막 프레임의 수신 지연(ms) — 하단 상태바 `지연` (시안 AppShell, #133 B37).
   * 프레임의 wall_time_ms 대비 수신 시각의 차라 서버·브라우저 시계 스큐를
   * 포함하는 근사치다(같은 호스트면 정확). 음수는 0 으로 접는다.
   */
  latencyMs: number | null;
  /** 통합 타임라인 — 최신이 앞(내림차순). */
  timeline: FleetEvent[];
  /** 진행 중 임무 — 매 프레임 서버가 보내는 전량으로 교체한다(상태이지 이벤트가 아니다). */
  missions: MissionLive[];
  /** 주문 (TASK-066 ①) — 매 프레임 전량 교체. 종료분도 잠시 함께 온다. */
  orders: OrderLive[];
  /** 존 점유/예약 (B11) — 매 프레임 전량 교체. 없는 존 = 빈 존. */
  zones: ZoneLive[];
  /** 충전 스테이션 상태 (B11) — 매 프레임 전량 교체. */
  chargers: ChargerLive[];
  /**
   * 상시 활성 알람 (B20 · ADR-054) — 매 프레임 전량 교체. Fleet 의
   * `AlarmManager` 활성 집합 그대로다. 상시 활성 알람 패널의 원천이고,
   * 타임라인 레인의 일시적 알람과 다르다(해소되면 다음 프레임에서 빠진다).
   */
  alarms: AlarmLive[];
  /** 운영자가 아직 읽지 않은 알람 수(칩 배지). */
  unreadAlarms: number;
  /**
   * 오늘(달력일) 심각/경고/정보 카운트 — 서버 `/timeline/summary` 원천
   * (ADR-056 S2, TASK-172). 클라 200-cap 파생 대체: 창이 시간(하루)이라
   * 세션 내내 누적하지 않고 자정에 리셋된다. `null` = 아직 못 받음/인덱싱
   * 미구성(503) → 패널이 200-cap 파생으로 폴백한다.
   */
  opsCounts: OpsSeverityCounts | null;
  /**
   * 오늘 목록의 서버 페이지드 **더 보기** 누적 (ADR-056 S2b, TASK-172). 라이브
   * `timeline`(최근 200-cap)보다 더 뒤(오늘 자정까지)를 `/timeline/list` 로 당겨
   * 얹은 것 — 패널 피드는 `timeline` + 이 older 를 dedup 병합해 세운다. 다 당기면
   * 카운트=목록이 완전히 일치한다. 라이브·되감기 무관하게 오늘 창 한정.
   */
  opsMore: OpsMoreState;
  /** Live Rewind (ADR-003, B11 슬라이스 2). */
  rewind: RewindState;
  /** 선택된 필터 칩. */
  feedFilter: FeedFilter;
  /**
   * 통계 칸으로 좁힌 2차 필터(로봇=로스터 상태, 알람=심각도, 임무=진행 상태).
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
  wallTimeMs: null,
  latencyMs: null,
  timeline: [],
  missions: [],
  orders: [],
  zones: [],
  chargers: [],
  alarms: [],
  opsCounts: null,
  opsMore: initialOpsMore,
  rewind: initialRewind,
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
    fleetUpdateReceived: {
      // 수신 시각은 리듀서 밖에서 잰다(prepare) — 리듀서는 순수해야 한다.
      prepare(update: FleetUpdate) {
        return { payload: update, meta: { receivedAt: Date.now() } };
      },
      reducer(state, action: PayloadAction<FleetUpdate, string, { receivedAt: number }>) {
        const { sim_time_ms, robots, events, missions } = action.payload;
        if (typeof sim_time_ms === 'number') state.simTimeMs = sim_time_ms;
        // 구 서버 프레임엔 없을 수 있다(#119 신설 필드) — 그럼 sim 시계 폴백.
        if (typeof action.payload.wall_time_ms === 'number' && action.payload.wall_time_ms > 0) {
          state.wallTimeMs = action.payload.wall_time_ms;
          state.latencyMs = Math.max(0, action.meta.receivedAt - action.payload.wall_time_ms);
        }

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
              status: toRobotStatus(r.status),
              battery: r.battery,
              velocity: typeof r.velocity === 'number' ? r.velocity : null,
              mode: r.mode,
              // 세 축은 ③ 에서 프레임에 실렸다. `undefined` 는 **분리 이전에
              // 녹화된 되감기 세그먼트**라는 뜻이라 null 로 눕히지 않고 그대로
              // 둔다 — 그 구분이 모드 표식의 판별자다(`modeMark`).
              runState: r.run_state ?? undefined,
              paused: r.paused ?? undefined,
              fault: r.fault ?? undefined,
              estopRelease: r.estop_release ?? null,
              // 사용 여부도 `undefined` 를 살려 둔다 (ADR-068) — 이 필드가 생기기
              // 전 세그먼트와 "현장이 껐다"를 가르는 것이 그 구분이다.
              enabled: r.enabled ?? undefined,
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
      if (Array.isArray(action.payload.orders)) state.orders = action.payload.orders;
      if (Array.isArray(action.payload.zones)) state.zones = action.payload.zones;
      if (Array.isArray(action.payload.chargers)) state.chargers = action.payload.chargers;
      // 상시 활성 알람 (B20). 분리 이전 되감기 프레임엔 없을 수 있어 방어한다 —
      // 없으면 이전 프레임 값을 유지하지 않고 비운다(상태이지 이벤트가 아니다).
      if (Array.isArray(action.payload.alarms)) state.alarms = action.payload.alarms;

      if (Array.isArray(events) && events.length > 0) {
        // 최신이 앞. 한 틱 안의 이벤트는 서버가 발생 순으로 주므로 뒤집어 얹는다.
        state.timeline.unshift(...[...events].reverse());
        if (state.timeline.length > TIMELINE_LIMIT) {
          state.timeline.length = TIMELINE_LIMIT;
        }
        state.unreadAlarms += events.filter((e) => e.category === 'Alarm').length;
      }
      },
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
        velocity: existing?.velocity ?? null,
        mode: existing?.mode ?? null,
        runState: existing?.runState,
        paused: existing?.paused,
        fault: existing?.fault,
        estopRelease: existing?.estopRelease ?? null,
        enabled: existing?.enabled,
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
      // 끊긴 연결의 지연은 사실이 아니다 — 상태바가 낡은 수를 계속 말하지 않게.
      if (action.payload !== 'connected') state.latencyMs = null;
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

    /**
     * 접속 시 실 녹화 히스토리로 타임라인을 시드한다 (#169 이월). 접속 전에
     * 발생한 이벤트도 심각/경고/정보 카운트와 재생바 마커에 든다 — 둘 다
     * `timeline` 에서 파생하므로 이 한 곳이 레버다. 합성이 아니라 녹화된 실
     * `FleetEvent` 그대로다(monitoring-timeline-axis-raw-data).
     *
     * 라이브 unshift 와 공존한다: 기존 타임라인과 병합하고 **dedup** 후
     * (경계 중복 — 창의 최근 이벤트가 첫 라이브 프레임과 겹칠 수 있다)
     * `sim_time_ms` 내림차순 정렬해 `TIMELINE_LIMIT` 로 자른다. 최신(라이브)이
     * 앞에 남는다. 배지(`unreadAlarms`)는 올리지 않는다 — 접속 전 이력은 새
     * 알림이 아니라 맥락이다.
     */
    timelineSeeded(state, action: PayloadAction<FleetEvent[]>) {
      const incoming = action.payload;
      if (!Array.isArray(incoming) || incoming.length === 0) return;
      const seen = new Set(state.timeline.map(timelineKey));
      const fresh = incoming.filter((e) => !seen.has(timelineKey(e)));
      if (fresh.length === 0) return;
      const merged = state.timeline.concat(fresh);
      merged.sort((a, b) => b.sim_time_ms - a.sim_time_ms);
      state.timeline = merged.slice(0, TIMELINE_LIMIT);
    },

    /**
     * 오늘 심각/경고/정보 카운트를 서버 집계로 갱신한다 (ADR-056 S2). `null` 이면
     * 인덱싱 미구성(503)이라 지웠다는 뜻 — 패널이 200-cap 파생으로 폴백한다.
     */
    opsCountsLoaded(state, action: PayloadAction<OpsSeverityCounts | null>) {
      state.opsCounts = action.payload;
    },

    /** 「더 보기」 누적을 비운다 (접속·날짜 전환 시). */
    opsMoreReset(state) {
      state.opsMore = { ...initialOpsMore };
    },

    /** 「더 보기」 요청 시작 — 버튼이 중복 요청을 막는다. */
    opsMoreLoading(state) {
      state.opsMore.loading = true;
    },

    /**
     * 서버 오늘 목록 한 페이지 도착 (ADR-056 S2b). 더 오래된 이벤트를 `older` 에
     * 덧대며 dedup(라이브 `timeline`·기존 `older` 와 겹치는 경계 제거)하고 내림차순
     * 유지. `next_cursor` 가 없으면 오늘 목록을 다 당긴 것(카운트=목록 일치).
     */
    opsMorePageLoaded(
      state,
      action: PayloadAction<{ rows: FleetEvent[]; nextCursor: number | null }>,
    ) {
      const { rows, nextCursor } = action.payload;
      const seen = new Set(state.timeline.map(timelineKey));
      state.opsMore.older.forEach((e) => seen.add(timelineKey(e)));
      const fresh = rows.filter((e) => !seen.has(timelineKey(e)));
      const merged = state.opsMore.older.concat(fresh);
      merged.sort((a, b) => b.sim_time_ms - a.sim_time_ms);
      state.opsMore.older = merged;
      state.opsMore.nextCursor = nextCursor;
      state.opsMore.initialized = true;
      state.opsMore.exhausted = nextCursor === null;
      state.opsMore.loading = false;
    },

    /** 「더 보기」 실패/미구성 — 로딩만 내리고 버튼은 그대로(재시도 가능). */
    opsMoreFailed(state) {
      state.opsMore.loading = false;
    },

    robotSelected(state, action: PayloadAction<string | null>) {
      state.selectedRobotId = action.payload;
    },

    // ── Live Rewind (ADR-003, B11 슬라이스 2) ────────────────────────────

    rewindLoadStarted(state) {
      state.rewind.loading = true;
      state.rewind.error = null;
    },

    /**
     * manifest 도착 = 진입 (ADR-042 ③ — 진입의 재료는 녹화의 **모양**이지
     * 프레임이 아니다). 타임라인이 서고, **일시정지 상태로 우단에서 6초
     * 물러선 자리**(또는 트랙 클릭 지점)에 선다. 프레임 창은 뒤따라 온다 —
     * `loading` 이 그 사이를 말한다.
     */
    rewindEntered(state, action: PayloadAction<{ fromMs: number; toMs: number; atMs?: number }>) {
      const { fromMs, toMs, atMs } = action.payload;
      state.rewind.windowStartMs = fromMs;
      state.rewind.windowEndMs = toMs;
      state.rewind.playheadMs = Math.min(
        toMs,
        Math.max(fromMs, atMs ?? toMs - REWIND_ENTRY_BACK_MS),
      );
      state.rewind.frames = [];
      state.rewind.events = [];
      state.rewind.mode = 'paused';
    },

    /**
     * 창 적재 완료 — 재생 헤드 주변 버퍼를 통째로 교체한다. 빈 창은 오류가
     * 아니다: 그 구간에 녹화가 없다는 사실이고(일시정지된 sim 은 프레임을
     * 남기지 않는다), 화면은 가장 가까운 프레임으로 산다.
     */
    rewindWindowLoaded(state, action: PayloadAction<RewindWindow>) {
      const { frames, events } = action.payload;
      state.rewind.loading = false;
      state.rewind.frames = frames;
      state.rewind.events = events;
    },

    rewindLoadFailed(state, action: PayloadAction<'unavailable' | 'error'>) {
      state.rewind.loading = false;
      state.rewind.error = action.payload;
    },

    /**
     * 스크러빙/이벤트 마커 클릭 — 타임라인 안으로 클램프. 재생 중이었으면
     * 계속 재생. **우단 1초 이내는 라이브로 스냅**한다(시안) — 1초 미만
     * 과거를 "되감기 중" 상태로 두면 모드 신호만 요란하고 화면은 라이브와
     * 같다. 버퍼 밖으로 나가는 스크럽은 여기서 막지 않는다 — 창을 채우는
     * 것은 재생기(FleetView 프리페치 효과)의 몫이다.
     */
    rewindScrubbed(state, action: PayloadAction<number>) {
      if (state.rewind.windowEndMs === 0) return;
      const { windowStartMs, windowEndMs } = state.rewind;
      if (action.payload >= windowEndMs - REWIND_LIVE_SNAP_MS) {
        resetRewind(state);
        return;
      }
      state.rewind.playheadMs = Math.min(windowEndMs, Math.max(windowStartMs, action.payload));
      if (state.rewind.mode === 'live') state.rewind.mode = 'paused';
    },

    /** 재생/일시정지. 우단에서 재생을 누르면 처음부터가 아니라 그 자리다. */
    rewindModeSet(state, action: PayloadAction<'paused' | 'playing'>) {
      if (state.rewind.windowEndMs === 0) return;
      state.rewind.mode = action.payload;
    },

    rewindSpeedSet(state, action: PayloadAction<RewindSpeed>) {
      state.rewind.speed = action.payload;
    },

    /**
     * 재생 틱 — 경과한 실시간(ms)에 배속을 곱해 전진. **우단 도달 = 자동
     * 라이브 복귀**(시안): 재생이 "지금"을 따라잡았다는 뜻이고, 그 순간의
     * 최신 프레임은 라이브가 이미 들고 있다.
     */
    rewindAdvanced(state, action: PayloadAction<number>) {
      if (state.rewind.mode !== 'playing') return;
      const next = state.rewind.playheadMs + action.payload * state.rewind.speed;
      if (next >= state.rewind.windowEndMs) {
        resetRewind(state);
      } else {
        state.rewind.playheadMs = next;
      }
    },

    /** 라이브 복귀 — 창을 버리고 표시 원천을 팬아웃으로 되돌린다. */
    rewindExited(state) {
      resetRewind(state);
    },

    /** 타임라인 이벤트 마커 표시/숨김 (#119 Master 지시). */
    rewindEventMarksToggled(state) {
      state.rewind.showEventMarks = !state.rewind.showEventMarks;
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
  timelineSeeded,
  opsCountsLoaded,
  opsMoreReset,
  opsMoreLoading,
  opsMorePageLoaded,
  opsMoreFailed,
  robotSelected,
  rewindLoadStarted,
  rewindEntered,
  rewindWindowLoaded,
  rewindLoadFailed,
  rewindScrubbed,
  rewindModeSet,
  rewindSpeedSet,
  rewindAdvanced,
  rewindExited,
  rewindEventMarksToggled,
} = fleetSlice.actions;

export default fleetSlice.reducer;

// --- 셀렉터 ---------------------------------------------------------------
// RootState 순환 참조를 피하려 fleet 슬라이스만 아는 최소 형태로 정의한다.

type FleetSliceRoot = { fleet: FleetState };

export const robotsSelectors = robotsAdapter.getSelectors(
  (state: FleetSliceRoot) => state.fleet.robots,
);

/**
 * 되감기 중 화면이 읽을 프레임 — `live` 모드면 null (표시 원천 = 팬아웃).
 * 셀렉터로 파생하므로 재생 틱마다 프레임을 store 에 복사하지 않는다.
 */
export function rewindFrame(state: FleetSliceRoot): RewindFrame | null {
  const { rewind } = state.fleet;
  if (rewind.mode === 'live') return null;
  return frameAt(rewind.frames, rewind.playheadMs);
}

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

/** 화면에 쓰는 로봇 이름 — serial 우선, 없으면 runtime id 앞 8자. */
export function robotLabel(robot: Pick<Robot, 'robotId' | 'serialNumber'>): string {
  return robot.serialNumber ?? robot.robotId.slice(0, 8);
}

/** 배터리 잔량(%) → 색 등급. 모르면 정상으로 둔다(없는 위험을 만들지 않는다). */
export function batteryTone(percent: number | null): 'success' | 'warning' | 'error' {
  if (percent === null || percent >= 40) return 'success';
  return percent >= 20 ? 'warning' : 'error';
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

/**
 * 상시 활성 알람 (B20 · ADR-054) — 상시 활성 알람 패널의 원천. 타임라인
 * 레인의 일시적 알람과 다른 축이다(해소되면 다음 프레임에서 빠진다).
 */
export function selectActiveAlarms(state: FleetSliceRoot): AlarmLive[] {
  return state.fleet.alarms;
}

/**
 * 알람 등급 서열 (`AlarmGrade`) — 높을수록 급하다. 패널·로스터가 높은 순으로
 * 세울 때 쓴다. 서버 발원 어휘 그대로이고, 모르는 값은 최하(0)로 둔다.
 * `Critical` 이 `Emergency` 보다 위다(정비 필요 · 자동복구 불가, ADR-054).
 */
export function alarmGradeRank(grade: string | null | undefined): number {
  switch (grade) {
    case 'Critical':
      return 5;
    case 'Emergency':
      return 4;
    case 'Danger':
      return 3;
    case 'Warning':
      return 2;
    case 'Caution':
      return 1;
    default:
      return 0; // None · undefined · 미지 값
  }
}

/** 임무 진행 상태 묶음 — 서버 `state` 이름을 두 갈래로 접는다. */
export function missionIsActive(mission: MissionLive): boolean {
  return mission.state.toLowerCase().startsWith('running');
}

/** 아직 끝나지 않은 주문 — 운영현황이 세는 대상. */
export function orderIsOpen(order: OrderLive): boolean {
  const state = order.state.toLowerCase();
  return state === 'received' || state === 'processing';
}

/**
 * 임무가 붙었는가 = "배정됨". `Received` 는 접수됐지만 아직 임무가 없는 상태라
 * "미배정"이다 — 두 칸의 뜻이 서버 상태와 1:1 이므로 클라가 따로 추론하지 않는다.
 */
export function orderIsAssigned(order: OrderLive): boolean {
  return order.state.toLowerCase() === 'processing';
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
