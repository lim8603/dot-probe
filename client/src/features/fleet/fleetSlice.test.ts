import { describe, expect, it } from 'vitest';
import reducer, {
  alarmsAcknowledged,
  connectionStatusChanged,
  displayPose,
  feedFilterChanged,
  filterTimeline,
  fleetUpdateReceived,
  matchRobot,
  poseSource,
  robotsSelectors,
  seedPoseCleared,
  seedPoseSet,
  timelineCleared,
  TIMELINE_LIMIT,
  type FleetState,
} from './fleetSlice';
import type { FleetEvent, FleetUpdate } from './fleetTypes';

const ROBOT = 'robot-1';

function initialState(): FleetState {
  return reducer(undefined, { type: '@@INIT' });
}

function robot(state: FleetState, id: string) {
  return robotsSelectors.selectById({ fleet: state }, id);
}

function update(x: number, y: number, theta: number, simTimeMs = 1000): FleetUpdate {
  return {
    sim_time_ms: simTimeMs,
    robots: [
      {
        robot_id: ROBOT,
        serial_number: 'AMR-001',
        x,
        y,
        theta,
        velocity: 0,
        mode: 'Idle',
        health: 'Nominal',
        battery: 0.8,
        status: 'Ready',
      },
    ],
    events: [],
    missions: [],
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
    expect(r.lastLiveMs).toBe(1000);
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
