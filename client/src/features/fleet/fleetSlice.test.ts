import { describe, expect, it } from 'vitest';
import reducer, {
  connectionStatusChanged,
  displayPose,
  fleetUpdateReceived,
  poseSource,
  robotsSelectors,
  seedPoseCleared,
  seedPoseSet,
  type FleetState,
} from './fleetSlice';
import type { FleetUpdate } from './fleetTypes';

const ROBOT = 'robot-1';

function initialState(): FleetState {
  return reducer(undefined, { type: '@@INIT' });
}

function robot(state: FleetState, id: string) {
  return robotsSelectors.selectById({ fleet: state }, id);
}

function update(x: number, y: number, theta: number, simTimeMs = 1000): FleetUpdate {
  return { sim_time_ms: simTimeMs, robots: [{ robot_id: ROBOT, x, y, theta }], events: [] };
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
});
