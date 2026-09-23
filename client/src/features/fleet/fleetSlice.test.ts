import { describe, expect, it } from 'vitest';
import reducer, {
  alarmGradeRank,
  alarmsAcknowledged,
  connectionStatusChanged,
  displayPose,
  feedFilterChanged,
  filterTimeline,
  fleetUpdateReceived,
  filterRoster,
  matchRobot,
  poseSource,
  robotSelected,
  robotsSelectors,
  selectActiveAlarms,
  rewindAdvanced,
  rewindEntered,
  rewindEventMarksToggled,
  rewindExited,
  rewindFrame,
  rewindLoadStarted,
  rewindModeSet,
  rewindScrubbed,
  rewindSpeedSet,
  rewindWindowLoaded,
  seedPoseCleared,
  seedPoseSet,
  orderIsAssigned,
  orderIsOpen,
  statusFilterToggled,
  timelineCleared,
  timelineSeeded,
  opsCountsLoaded,
  opsMorePageLoaded,
  opsMoreReset,
  TIMELINE_LIMIT,
  TRAIL_LIMIT,
  type FleetState,
} from './fleetSlice';
import type { FleetEvent, FleetUpdate, OrderLive } from './fleetTypes';

const ROBOT = 'robot-1';

function initialState(): FleetState {
  return reducer(undefined, { type: '@@INIT' });
}

function robot(state: FleetState, id: string) {
  return robotsSelectors.selectById({ fleet: state }, id);
}

function update(
  x: number,
  y: number,
  theta: number,
  simTimeMs = 1000,
  localized = true,
): FleetUpdate {
  return {
    sim_time_ms: simTimeMs,
    wall_time_ms: 0,
    robots: [
      {
        robot_id: ROBOT,
        serial_number: 'AMR-001',
        x,
        y,
        theta,
        velocity: 0,
        mode: 'Idle',
        battery: 0.8,
        localized,
        status: 'Ready',
        route: [],
      },
    ],
    events: [],
    missions: [],
    orders: [],
    zones: [],
    chargers: [],
    alarms: [],
  };
}

function event(
  kind: string,
  category: FleetEvent['category'],
  simTimeMs = 1000,
): FleetEvent {
  return {
    sim_time_ms: simTimeMs,
    kind,
    category,
    robot_id: null,
    mission_id: null,
    order_id: null,
    severity: null,
    detail: null,
  };
}

describe('fleet slice — 초기 위치 시드 vs 실측 우선순위', () => {
  it('seedPoseSet 은 위치 미상 로봇을 생성하고 출처를 seed 로 둔다', () => {
    const state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0.5 } }));
    const r = robot(state, ROBOT)!;
    expect(r.seedPose).toEqual({ x: 3, y: 4, theta: 0.5 });
    expect(r.livePose).toBeNull();
    expect(poseSource(r)).toBe('seed');
    expect(displayPose(r)).toEqual({ x: 3, y: 4, theta: 0.5 });
  });

  it('실측(fleetUpdateReceived)이 오면 표시 위치가 즉시 실측으로 전환되고 시드는 보존된다', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0.5 } }));
    state = reducer(state, fleetUpdateReceived(update(10, 20, 1.2)));
    const r = robot(state, ROBOT)!;
    // 우선순위 규칙: live 가 있으면 무조건 live.
    expect(poseSource(r)).toBe('live');
    expect(displayPose(r)).toEqual({ x: 10, y: 20, theta: 1.2 });
    // 시드는 사라지지 않는다.
    expect(r.seedPose).toEqual({ x: 3, y: 4, theta: 0.5 });
    expect(r.lastFrameMs).toBe(1000);
  });

  it('연속 실측은 livePose 를 갱신하고 seedPose 를 훼손하지 않는다', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0 } }));
    state = reducer(state, fleetUpdateReceived(update(1, 1, 0, 1000)));
    state = reducer(state, fleetUpdateReceived(update(2, 2, 0, 1200)));
    const r = robot(state, ROBOT)!;
    expect(displayPose(r)).toEqual({ x: 2, y: 2, theta: 0 });
    expect(r.seedPose).toEqual({ x: 3, y: 4, theta: 0 });
    expect(state.simTimeMs).toBe(1200);
  });

  it('seedPoseCleared 는 시드만 지운다 (실측은 유지)', () => {
    let state = reducer(initialState(), fleetUpdateReceived(update(5, 5, 0)));
    state = reducer(state, seedPoseSet({ robotId: ROBOT, pose: { x: 9, y: 9, theta: 0 } }));
    state = reducer(state, seedPoseCleared({ robotId: ROBOT }));
    const r = robot(state, ROBOT)!;
    expect(r.seedPose).toBeNull();
    expect(poseSource(r)).toBe('live');
    expect(displayPose(r)).toEqual({ x: 5, y: 5, theta: 0 });
  });

  it('측위 전(localized:false) 프레임은 livePose 로 승격되지 않고 시드가 계속 보인다 (A4-a)', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0.5 } }));
    // 측위 전 로봇은 원점을 보고한다. 그대로 받으면 시드가 (0,0) 에 진다.
    state = reducer(state, fleetUpdateReceived(update(0, 0, 0, 1000, false)));
    const r = robot(state, ROBOT)!;
    expect(r.livePose).toBeNull();
    expect(poseSource(r)).toBe('seed');
    expect(displayPose(r)).toEqual({ x: 3, y: 4, theta: 0.5 });
    // 서버가 아는 로봇이라는 사실 자체는 기록된다(로스터·상태는 살아 있다).
    expect(r.lastFrameMs).toBe(1000);
    expect(r.status).toBe('Ready');
  });

  it('측위가 잡히면 그 순간부터 실측이 시드를 이긴다 (A4-a)', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 3, y: 4, theta: 0 } }));
    state = reducer(state, fleetUpdateReceived(update(0, 0, 0, 1000, false)));
    state = reducer(state, fleetUpdateReceived(update(7, 8, 0.2, 1200, true)));
    const r = robot(state, ROBOT)!;
    expect(poseSource(r)).toBe('live');
    expect(displayPose(r)).toEqual({ x: 7, y: 8, theta: 0.2 });
    expect(r.seedPose).toEqual({ x: 3, y: 4, theta: 0 });
  });

  it('측위 전 로봇이 프레임에서 사라지면 유령으로 남지 않는다 (lastFrameMs 판별)', () => {
    // livePose 로 판별하면 이 로봇은 seed-only 와 구분되지 않아 영원히 남는다.
    let state = reducer(initialState(), fleetUpdateReceived(update(0, 0, 0, 1000, false)));
    expect(robot(state, ROBOT)).toBeDefined();
    state = reducer(state, fleetUpdateReceived({ sim_time_ms: 1200, wall_time_ms: 0, robots: [], events: [], missions: [], orders: [], zones: [], chargers: [], alarms: [] }));
    expect(robot(state, ROBOT)).toBeUndefined();
  });

  it('측위 전 로봇의 시드를 지워도 엔티티는 남는다 (서버가 아는 로봇)', () => {
    let state = reducer(initialState(), fleetUpdateReceived(update(0, 0, 0, 1000, false)));
    state = reducer(state, seedPoseSet({ robotId: ROBOT, pose: { x: 2, y: 2, theta: 0 } }));
    state = reducer(state, seedPoseCleared({ robotId: ROBOT }));
    const r = robot(state, ROBOT)!;
    expect(r).toBeDefined();
    expect(r.seedPose).toBeNull();
    expect(poseSource(r)).toBe('unknown');
  });

  it('poseSource 는 아무 위치도 없으면 unknown', () => {
    const state = reducer(initialState(), seedPoseCleared({ robotId: 'ghost' }));
    expect(robot(state, 'ghost')).toBeUndefined();
  });

  it('seed-only 로봇의 시드를 지우면 엔티티째 제거된다 (좀비 방지)', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: ROBOT, pose: { x: 1, y: 1, theta: 0 } }));
    expect(robot(state, ROBOT)).toBeDefined();
    state = reducer(state, seedPoseCleared({ robotId: ROBOT }));
    expect(robot(state, ROBOT)).toBeUndefined();
  });

  it('robots 누락 프레임은 크래시 없이 무시된다', () => {
    const state = reducer(initialState(), fleetUpdateReceived({ sim_time_ms: 5 } as unknown as FleetUpdate));
    expect(state.simTimeMs).toBe(5);
    expect(robotsSelectors.selectAll({ fleet: state })).toHaveLength(0);
  });

  it('connectionStatusChanged 반영', () => {
    const state = reducer(initialState(), connectionStatusChanged('connected'));
    expect(state.connectionStatus).toBe('connected');
  });

  it('실측 프레임은 로스터 상태·serial 도 함께 싣는다', () => {
    const state = reducer(initialState(), fleetUpdateReceived(update(1, 1, 0)));
    const r = robot(state, ROBOT)!;
    expect(r.status).toBe('Ready');
    expect(r.serialNumber).toBe('AMR-001');
    expect(r.battery).toBe(0.8);
  });

  it('모르는 상태 값은 알 수 없음(null)으로 내린다 — 색 표를 벗어나 화면이 넘어지지 않게', () => {
    const frame = update(1, 1, 0);
    const strange = { ...frame, robots: [{ ...frame.robots[0], status: 'Navigating' as never }] };
    const state = reducer(initialState(), fleetUpdateReceived(strange));
    expect(robot(state, ROBOT)!.status).toBeNull();
  });
});

describe('fleet slice — 통합 타임라인', () => {
  function frameWith(events: FleetEvent[], simTimeMs = 1000): FleetUpdate {
    return { ...update(0, 0, 0, simTimeMs), events };
  }

  it('이벤트는 최신이 앞에 쌓이고 한 틱 안의 순서는 발생 역순이 된다', () => {
    const state = reducer(
      initialState(),
      fleetUpdateReceived(
        frameWith([event('MissionStarted', 'Mission'), event('TaskStarted', 'Robot')]),
      ),
    );
    expect(state.timeline.map((e) => e.kind)).toEqual(['TaskStarted', 'MissionStarted']);
  });

  it('타임라인은 상한을 넘지 않는다 — 5 Hz 채널이라 무한 누적은 곧 누수다', () => {
    let state = initialState();
    for (let tick = 0; tick < 40; tick += 1) {
      const batch = Array.from({ length: 10 }, (_, i) => event(`E${tick}-${i}`, 'Robot', tick));
      state = reducer(state, fleetUpdateReceived(frameWith(batch, tick)));
    }
    expect(state.timeline).toHaveLength(TIMELINE_LIMIT);
    // 남는 쪽은 최신이다.
    expect(state.timeline[0].kind).toBe('E39-9');
  });

  it('알람 배지는 알람 레인만 세고, 알람 칩을 열면 닫힌다', () => {
    let state = reducer(
      initialState(),
      fleetUpdateReceived(
        frameWith([event('AlarmRaised', 'Alarm'), event('TaskStarted', 'Robot')]),
      ),
    );
    expect(state.unreadAlarms).toBe(1);
    state = reducer(state, feedFilterChanged('alarm'));
    expect(state.unreadAlarms).toBe(0);
  });

  it('모두 읽음은 배지만 닫고 타임라인은 남긴다', () => {
    let state = reducer(initialState(), fleetUpdateReceived(frameWith([event('AlarmRaised', 'Alarm')])));
    state = reducer(state, alarmsAcknowledged());
    expect(state.unreadAlarms).toBe(0);
    expect(state.timeline).toHaveLength(1);
    state = reducer(state, timelineCleared());
    expect(state.timeline).toHaveLength(0);
  });

  it('필터는 레인별로 거르고 all 은 System 까지 통과시킨다', () => {
    const timeline = [
      event('OrderReceived', 'Order'),
      event('MissionStarted', 'Mission'),
      event('SimulationStarted', 'System'),
    ];
    expect(filterTimeline(timeline, 'all')).toHaveLength(3);
    expect(filterTimeline(timeline, 'order').map((e) => e.kind)).toEqual(['OrderReceived']);
    expect(filterTimeline(timeline, 'alarm')).toHaveLength(0);
  });

  // #169 이월 — 접속 시 녹화 히스토리 시드.
  it('시드는 녹화 이벤트를 병합해 최신순으로 놓고 라이브가 앞에 남는다', () => {
    // 라이브 프레임 하나(t=2000)가 이미 왔고, 접속 전 녹화(t=500,1000)를 시드한다.
    let state = reducer(initialState(), fleetUpdateReceived(frameWith([event('Live', 'Robot', 2000)], 2000)));
    state = reducer(
      state,
      timelineSeeded([event('Old', 'Alarm', 500), event('Mid', 'Alarm', 1000)]),
    );
    expect(state.timeline.map((e) => e.kind)).toEqual(['Live', 'Mid', 'Old']);
  });

  it('시드는 경계 중복을 dedup 한다 — 창의 최근 이벤트가 첫 라이브 프레임과 겹칠 수 있다', () => {
    let state = reducer(initialState(), fleetUpdateReceived(frameWith([event('Dup', 'Alarm', 1000)], 1000)));
    state = reducer(state, timelineSeeded([event('Dup', 'Alarm', 1000), event('Older', 'Robot', 900)]));
    expect(state.timeline.map((e) => e.kind)).toEqual(['Dup', 'Older']);
  });

  it('시드는 배지를 올리지 않는다 — 접속 전 이력은 새 알림이 아니라 맥락이다', () => {
    const state = reducer(initialState(), timelineSeeded([event('AlarmRaised', 'Alarm', 500)]));
    expect(state.timeline).toHaveLength(1);
    expect(state.unreadAlarms).toBe(0);
  });

  // #169 S2 — 오늘 카운트는 서버 집계에서.
  it('opsCountsLoaded 는 오늘 카운트를 싣고, null 이면 폴백으로 지운다', () => {
    let state = reducer(initialState(), opsCountsLoaded({ critical: 2, warning: 1, info: 0 }));
    expect(state.opsCounts).toEqual({ critical: 2, warning: 1, info: 0 });
    state = reducer(state, opsCountsLoaded(null));
    expect(state.opsCounts).toBeNull();
  });

  // #169 S2b — 「더 보기」 서버 페이지 누적.
  it('opsMorePageLoaded 는 older 를 최신순으로 덧대고 커서·소진을 싣는다', () => {
    let state = reducer(
      initialState(),
      opsMorePageLoaded({
        rows: [event('A', 'Alarm', 3000), event('B', 'Alarm', 1000)],
        nextCursor: 42,
      }),
    );
    expect(state.opsMore.older.map((e) => e.kind)).toEqual(['A', 'B']);
    expect(state.opsMore.nextCursor).toBe(42);
    expect(state.opsMore.exhausted).toBe(false);
    // 다음 페이지(더 오래된) + 마지막이면 소진.
    state = reducer(state, opsMorePageLoaded({ rows: [event('C', 'Alarm', 500)], nextCursor: null }));
    expect(state.opsMore.older.map((e) => e.kind)).toEqual(['A', 'B', 'C']);
    expect(state.opsMore.exhausted).toBe(true);
  });

  it('opsMorePageLoaded 는 라이브 timeline 과 겹치는 경계 이벤트를 dedup 한다', () => {
    // timeline 에 이미 있는 이벤트(2000)는 서버 페이지에서 빠진다.
    let state = reducer(initialState(), fleetUpdateReceived(update(1, 1, 0, 2000)));
    state = reducer(state, timelineSeeded([event('Dup', 'Alarm', 2000)]));
    state = reducer(
      state,
      opsMorePageLoaded({ rows: [event('Dup', 'Alarm', 2000), event('Older', 'Robot', 1000)], nextCursor: null }),
    );
    expect(state.opsMore.older.map((e) => e.kind)).toEqual(['Older']);
  });

  it('opsMoreReset 는 누적을 비운다', () => {
    let state = reducer(initialState(), opsMorePageLoaded({ rows: [event('A', 'Alarm', 1)], nextCursor: 5 }));
    state = reducer(state, opsMoreReset());
    expect(state.opsMore.older).toEqual([]);
    expect(state.opsMore.nextCursor).toBeNull();
  });

  it('시드도 상한을 넘지 않는다', () => {
    const many = Array.from({ length: TIMELINE_LIMIT + 50 }, (_, i) => event(`S${i}`, 'Robot', i));
    const state = reducer(initialState(), timelineSeeded(many));
    expect(state.timeline).toHaveLength(TIMELINE_LIMIT);
    expect(state.timeline[0].kind).toBe(`S${TIMELINE_LIMIT + 49}`); // 최신이 앞
  });
});

describe('fleet slice — 프레임에 없는 로봇 정리', () => {
  function frameWithRobot(id: string, serial: string): FleetUpdate {
    const base = update(1, 1, 0);
    return { ...base, robots: [{ ...base.robots[0], robot_id: id, serial_number: serial }] };
  }

  it('사라진 로봇은 걷어낸다 — 관제 서버가 재시작하면 id 가 새로 발급된다', () => {
    let state = reducer(initialState(), fleetUpdateReceived(frameWithRobot('old-1', 'A')));
    expect(robotsSelectors.selectAll({ fleet: state })).toHaveLength(1);
    // 재시작: 같은 로봇이 새 id 로 온다. 옛 항목이 남으면 "2대"가 된다.
    state = reducer(state, fleetUpdateReceived(frameWithRobot('new-1', 'A')));
    const ids = robotsSelectors.selectAll({ fleet: state }).map((r) => r.robotId);
    expect(ids).toEqual(['new-1']);
  });

  /** 시드 전용 로봇은 클라 소유다 — 프레임에 없는 게 정상이라 지우면 안 된다. */
  it('수동 시드만 있는 로봇은 프레임에 없어도 남는다', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: 'seed-only', pose: { x: 5, y: 3, theta: 0 } }));
    state = reducer(state, fleetUpdateReceived(frameWithRobot('live-1', 'A')));
    const ids = robotsSelectors.selectAll({ fleet: state }).map((r) => r.robotId).sort();
    expect(ids).toEqual(['live-1', 'seed-only']);
  });

  /** 선택 해제 기준은 "프레임에 없다"가 아니라 "실제로 사라졌다"다. */
  it('시드 전용 로봇을 선택해 두면 다음 틱에도 선택이 유지된다', () => {
    let state = reducer(initialState(), seedPoseSet({ robotId: 'seed-only', pose: { x: 5, y: 3, theta: 0 } }));
    state = reducer(state, robotSelected('seed-only'));
    state = reducer(state, fleetUpdateReceived(frameWithRobot('live-1', 'A')));
    expect(state.selectedRobotId).toBe('seed-only');
  });

  it('선택한 로봇이 실제로 사라지면 선택도 풀린다', () => {
    let state = reducer(initialState(), fleetUpdateReceived(frameWithRobot('old-1', 'A')));
    state = reducer(state, robotSelected('old-1'));
    state = reducer(state, fleetUpdateReceived(frameWithRobot('new-1', 'A')));
    expect(state.selectedRobotId).toBeNull();
  });
});

describe('fleet slice — 2차 필터(통계 칸)', () => {
  it('같은 값을 다시 누르면 해제된다', () => {
    let state = reducer(initialState(), statusFilterToggled('Fault'));
    expect(state.statusFilter).toBe('Fault');
    state = reducer(state, statusFilterToggled('Fault'));
    expect(state.statusFilter).toBeNull();
  });

  /** 칩마다 어휘가 다르다(로봇=상태, 알람=심각도) — 칩을 바꾸면 함께 풀려야 한다. */
  it('칩을 바꾸면 2차 필터가 풀린다', () => {
    let state = reducer(initialState(), statusFilterToggled('Fault'));
    state = reducer(state, feedFilterChanged('alarm'));
    expect(state.statusFilter).toBeNull();
  });

  it('filterRoster 는 선택한 상태만 남긴다', () => {
    const state = reducer(initialState(), fleetUpdateReceived(update(1, 1, 0)));
    const robots = robotsSelectors.selectAll({ fleet: state });
    expect(filterRoster(robots, null)).toHaveLength(1);
    expect(filterRoster(robots, 'Ready')).toHaveLength(1);
    expect(filterRoster(robots, 'Fault')).toHaveLength(0);
  });

  it('알람 레인은 심각도로 좁혀진다', () => {
    const alarms: FleetEvent[] = [
      { ...event('AlarmRaised', 'Alarm'), severity: 'Critical' },
      { ...event('AlarmRaised', 'Alarm'), severity: 'Warning' },
      { ...event('AlarmRaised', 'Alarm'), severity: null },
    ];
    expect(filterTimeline(alarms, 'alarm', 'critical')).toHaveLength(1);
    expect(filterTimeline(alarms, 'alarm', 'warning')).toHaveLength(1);
    // 심각도가 없는 알람은 정보로 접힌다 — 어디에도 안 잡히면 사라진 것처럼 보인다.
    expect(filterTimeline(alarms, 'alarm', 'info')).toHaveLength(1);
  });
});

describe('fleet slice — 딥링크 대상 해석 (B3)', () => {
  it('runtime id 와 serial 둘 다로 찾는다', () => {
    const state = reducer(initialState(), fleetUpdateReceived(update(1, 1, 0)));
    const robots = robotsSelectors.selectAll({ fleet: state });
    expect(matchRobot(robots, ROBOT)?.robotId).toBe(ROBOT);
    expect(matchRobot(robots, 'AMR-001')?.robotId).toBe(ROBOT);
    expect(matchRobot(robots, 'nope')).toBeNull();
    expect(matchRobot(robots, null)).toBeNull();
  });
});

describe('fleet slice — 계획 경로·이동 궤적·존·충전기 (B11)', () => {
  function updateWith(
    x: number,
    y: number,
    extra: Partial<FleetUpdate> = {},
    route: string[] = [],
    localized = true,
  ): FleetUpdate {
    const base = update(x, y, 0, 1000, localized);
    base.robots[0].route = route;
    return { ...base, ...extra };
  }

  it('route 는 매 프레임 서버 값으로 교체된다', () => {
    let state = reducer(initialState(), fleetUpdateReceived(updateWith(1, 1, {}, ['N-A', 'N-B'])));
    expect(robot(state, ROBOT)!.route).toEqual(['N-A', 'N-B']);
    state = reducer(state, fleetUpdateReceived(updateWith(2, 1, {}, [])));
    expect(robot(state, ROBOT)!.route).toEqual([]);
  });

  it('궤적은 실측 위치를 누적하고, 정지 중 지터는 잇지 않는다', () => {
    let state = reducer(initialState(), fleetUpdateReceived(updateWith(0, 0, {})));
    state = reducer(state, fleetUpdateReceived(updateWith(1, 0, {})));
    // 0.05 m 이동 — 최소 이동 거리(0.15 m) 미만이라 점이 늘지 않는다.
    state = reducer(state, fleetUpdateReceived(updateWith(1.05, 0, {})));
    state = reducer(state, fleetUpdateReceived(updateWith(2, 0, {})));
    expect(robot(state, ROBOT)!.trail).toEqual([[0, 0], [1, 0], [2, 0]]);
  });

  it('측위 전 프레임은 궤적을 늘리지 않는다 (자리표시자 좌표, A4-a)', () => {
    let state = reducer(initialState(), fleetUpdateReceived(updateWith(3, 3, {})));
    state = reducer(state, fleetUpdateReceived(updateWith(0, 0, {}, [], false)));
    expect(robot(state, ROBOT)!.trail).toEqual([[3, 3]]);
  });

  it('궤적은 상한을 넘으면 오래된 점부터 버린다', () => {
    let state = initialState();
    for (let i = 0; i <= TRAIL_LIMIT + 10; i += 1) {
      state = reducer(state, fleetUpdateReceived(updateWith(i, 0, {})));
    }
    const trail = robot(state, ROBOT)!.trail;
    expect(trail.length).toBe(TRAIL_LIMIT);
    expect(trail[trail.length - 1]).toEqual([TRAIL_LIMIT + 10, 0]);
  });

  it('zones·chargers 는 상태라 매 프레임 전량 교체된다', () => {
    const zones = [{ zone_id: 'Z-1', occupants: [ROBOT], reserved: [] }];
    const chargers = [{ charger_id: 'EQ-CH1', status: 'Charging', robot_id: ROBOT }];
    let state = reducer(initialState(), fleetUpdateReceived(updateWith(1, 1, { zones, chargers })));
    expect(state.zones).toEqual(zones);
    expect(state.chargers).toEqual(chargers);
    state = reducer(state, fleetUpdateReceived(updateWith(2, 2, { zones: [], chargers: [] })));
    expect(state.zones).toEqual([]);
    expect(state.chargers).toEqual([]);
  });
});

describe('fleet slice — 상시 활성 알람 (B20 · ADR-054)', () => {
  const alarm = (source: string, grade: string, code: string) => ({
    code,
    grade,
    message: `${code} on ${source}`,
    raised_at_ms: 1000,
    recovery: 'Manual',
    origin: 'Robot',
    source,
  });

  it('FleetUpdate.alarms 는 상태라 매 프레임 전량 교체된다', () => {
    const base = update(1, 1, 0);
    let state = reducer(
      initialState(),
      fleetUpdateReceived({ ...base, alarms: [alarm(ROBOT, 'Emergency', 'estop_activated')] }),
    );
    expect(selectActiveAlarms({ fleet: state })).toHaveLength(1);
    expect(selectActiveAlarms({ fleet: state })[0].grade).toBe('Emergency');
    // 해소되면 다음 프레임에서 빠진다 — 누르는 ack 가 아니다.
    state = reducer(state, fleetUpdateReceived({ ...base, alarms: [] }));
    expect(selectActiveAlarms({ fleet: state })).toEqual([]);
  });

  it('alarmGradeRank 는 Critical 이 Emergency 보다 위다', () => {
    expect(alarmGradeRank('Critical')).toBeGreaterThan(alarmGradeRank('Emergency'));
    expect(alarmGradeRank('Emergency')).toBeGreaterThan(alarmGradeRank('Warning'));
    expect(alarmGradeRank('None')).toBe(0);
    expect(alarmGradeRank(undefined)).toBe(0);
  });
});

describe('fleet slice — Live Rewind (ADR-042 재생기)', () => {
  // 타임라인 = 0s..20s. 시안 규칙의 수치(진입 −6s, 스냅 1s)가 드러나는 크기.
  function loadedState(times: number[] = [0, 5_000, 10_000, 20_000]): FleetState {
    const frames = times.map((t) => ({ t, update: update(0, 0, 0, t) }));
    let state = reducer(initialState(), rewindLoadStarted());
    state = reducer(state, rewindEntered({ fromMs: 0, toMs: 20_000 }));
    return reducer(state, rewindWindowLoaded({ frames, events: [], truncated: false }));
  }

  it('진입은 manifest 타임라인으로 서고(우단−6초·일시정지), 창은 버퍼만 채운다', () => {
    // 진입 = 프레임 없이 선다 (ADR-042 — 진입의 재료는 녹화의 모양이다).
    let state = reducer(initialState(), rewindLoadStarted());
    state = reducer(state, rewindEntered({ fromMs: 0, toMs: 20_000 }));
    expect(state.rewind.mode).toBe('paused');
    expect(state.rewind.windowStartMs).toBe(0);
    expect(state.rewind.windowEndMs).toBe(20_000);
    expect(state.rewind.playheadMs).toBe(14_000);
    expect(state.rewind.loading).toBe(true);

    // 트랙 클릭 진입은 그 시점에 선다.
    let clicked = reducer(initialState(), rewindEntered({ fromMs: 0, toMs: 20_000, atMs: 3_000 }));
    expect(clicked.rewind.playheadMs).toBe(3_000);
    clicked = reducer(clicked, rewindWindowLoaded({ frames: [], events: [], truncated: false }));
    // 빈 창은 오류가 아니다 — 그 구간에 녹화가 없다는 사실이다.
    expect(clicked.rewind.mode).toBe('paused');
    expect(clicked.rewind.error).toBeNull();
    expect(clicked.rewind.loading).toBe(false);

    // 창 적재는 재생 위치를 건드리지 않는다 (스크럽 중 버퍼 교체가 헤드를 끌면 안 된다).
    const loaded = loadedState();
    expect(loaded.rewind.playheadMs).toBe(14_000);
    expect(loaded.rewind.frames).toHaveLength(4);
  });

  it('스크러빙은 창 안으로 클램프되고, 우단 1초 이내는 라이브로 스냅된다 (시안)', () => {
    let state = loadedState();
    state = reducer(state, rewindScrubbed(7_000));
    expect(state.rewind.playheadMs).toBe(7_000);
    state = reducer(state, rewindScrubbed(-50));
    expect(state.rewind.playheadMs).toBe(0);
    state = reducer(state, rewindScrubbed(19_500)); // 우단 1초 이내
    expect(state.rewind.mode).toBe('live');
    expect(state.rewind.frames).toHaveLength(0);
  });

  it('재생 틱은 배속을 곱해 전진하고 우단 도달 시 자동 라이브 복귀한다 (시안)', () => {
    let state = loadedState();
    state = reducer(state, rewindScrubbed(5_000));
    state = reducer(state, rewindModeSet('playing'));
    state = reducer(state, rewindSpeedSet(2));
    state = reducer(state, rewindAdvanced(500)); // +1000ms
    expect(state.rewind.playheadMs).toBe(6_000);
    expect(state.rewind.mode).toBe('playing');
    state = reducer(state, rewindAdvanced(60_000)); // 우단 초과
    expect(state.rewind.mode).toBe('live');
  });

  it('되감기 중 표시 원천은 재생 프레임이고, 라이브 복귀가 되돌린다', () => {
    let state = loadedState();
    state = reducer(state, rewindScrubbed(7_000));
    expect(rewindFrame({ fleet: state })?.t).toBe(5_000);
    // 라이브 프레임은 계속 도착해도 재생 프레임이 흔들리지 않는다.
    state = reducer(state, fleetUpdateReceived(update(9, 9, 0, 999_000)));
    expect(rewindFrame({ fleet: state })?.t).toBe(5_000);
    state = reducer(state, rewindExited());
    expect(state.rewind.mode).toBe('live');
    expect(rewindFrame({ fleet: state })).toBeNull();
    expect(state.rewind.frames).toHaveLength(0);
  });

  it('이벤트 마커 토글은 복귀 후에도 유지된다 (#119 Master 지시)', () => {
    let state = loadedState();
    expect(state.rewind.showEventMarks).toBe(true);
    state = reducer(state, rewindEventMarksToggled());
    expect(state.rewind.showEventMarks).toBe(false);
    state = reducer(state, rewindExited());
    expect(state.rewind.showEventMarks).toBe(false);
  });
});

describe('주문 (TASK-066 ①)', () => {
  function order(state: string): OrderLive {
    return {
      order_id: '11111111-1111-4111-8111-111111111111',
      external_id: 'OSIM-000001',
      source: 'OrderSimulator',
      state,
      origin: 'N-WH-N',
      destination: 'N-SHIP',
      payload_type: 'pallet',
      priority: 0,
      mission_ids: [],
    };
  }

  it('프레임의 주문은 매 틱 전량 교체된다 (상태이지 이벤트가 아니다)', () => {
    let state = reducer(undefined, connectionStatusChanged('connected'));
    state = reducer(state, fleetUpdateReceived({ ...update(1, 0, 0), orders: [order('Received')] }));
    expect(state.orders).toHaveLength(1);
    state = reducer(state, fleetUpdateReceived({ ...update(2, 0, 0), orders: [] }));
    expect(state.orders).toHaveLength(0);
  });

  it('열린 주문만 센다 — 종결분은 화면에 잠시 남아도 집계에서 빠진다', () => {
    const open = [order('Received'), order('Processing')];
    const closed = [order('Completed'), order('PartiallyCompleted'), order('Failed')];
    expect([...open, ...closed].filter(orderIsOpen)).toHaveLength(2);
  });

  /**
   * ②-b1(ADR-034)이 상태 두 종을 더했다. 판정은 **허용 목록**이라 새 상태가
   * 자동으로 "종결"에 들어간다 — 거부 목록이었다면 새 상태가 조용히 열린 것으로
   * 세어져 운영현황이 영원히 안 끝나는 주문을 보여 줬을 것이다.
   */
  it('거부·취소도 종결이다', () => {
    expect([order('Rejected'), order('Cancelled')].filter(orderIsOpen)).toHaveLength(0);
    expect(orderIsAssigned(order('Cancelled'))).toBe(false);
  });

  it('배정됨 = 임무가 붙은 것(Processing), 미배정 = 접수만 된 것(Received)', () => {
    expect(orderIsAssigned(order('Processing'))).toBe(true);
    expect(orderIsAssigned(order('Received'))).toBe(false);
    // 종결분은 배정 여부를 묻는 대상이 아니다 — orderIsOpen 이 먼저 걸러 낸다.
    expect(orderIsAssigned(order('Completed'))).toBe(false);
  });
});
