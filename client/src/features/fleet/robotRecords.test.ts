import { describe, expect, it } from 'vitest';

import reducer, { fleetUpdateReceived, robotSelected, robotsSelectors, seedPoseSet } from './fleetSlice';
import type { FleetUpdate } from './fleetTypes';
import { knownRobotName, robotKind, robotNameOf, seedsToApply } from './robotRecords';
import { robotEntries } from './useSeedPoses';

const ID = '11111111-1111-1111-1111-111111111111';
const OTHER = '22222222-2222-2222-2222-222222222222';
const POSE = { x: 1, y: 2, theta: 0.5 };
const KINDS = new Map([['model-1', 'forklift']]);

function frame(seq: number, robotId: string, serial: string | null): FleetUpdate {
  return {
    seq,
    sim_time_ms: seq * 200,
    wall_time_ms: seq * 200,
    robots: [
      {
        robot_id: robotId,
        serial_number: serial,
        x: 4,
        y: 5,
        theta: 0,
        velocity: 0,
        mode: 'Idle',
        health: 'Nominal',
        battery: 0.8,
        localized: true,
        current_task: null,
        status: 'Ready',
        route: [],
      },
    ],
    missions: [],
    zones: [],
    chargers: [],
    alarms: [],
    events: [],
  } as unknown as FleetUpdate;
}

/** The records as they were read while the robot still went by `AMR-001`. */
const RECORDS = robotEntries([
  { id: ID, model_id: 'model-1', serial_number: 'AMR-001', seed_pose: POSE },
  { id: OTHER, model_id: 'model-2', serial_number: 'AMR-002', seed_pose: null },
]);

function stateAfter(update: FleetUpdate) {
  return reducer(reducer(undefined, { type: '@@INIT' }), fleetUpdateReceived(update));
}

const robotsOf = (state: ReturnType<typeof stateAfter>) => robotsSelectors.selectAll({ fleet: state });
const serialsOf = (state: ReturnType<typeof stateAfter>) => new Map(robotsOf(state).map((r) => [r.robotId, r.serialNumber]));

describe('a robot renamed while it runs', () => {
  it('stays selected and keeps its seed under the new name', () => {
    let state = stateAfter(frame(1, ID, 'AMR-001'));
    state = reducer(state, robotSelected(ID));
    state = reducer(state, seedPoseSet({ robotId: ID, pose: POSE }));
    state = reducer(state, fleetUpdateReceived(frame(2, ID, 'AMR-900')));

    expect(state.selectedRobotId).toBe(ID);
    expect(robotsOf(state)).toHaveLength(1);
    expect(robotsOf(state)[0]).toMatchObject({ robotId: ID, serialNumber: 'AMR-900', seedPose: POSE });
  });

  it('is still given its stored seed and its kind', () => {
    const robots = robotsOf(stateAfter(frame(1, ID, 'AMR-900')));
    expect(seedsToApply(robots, RECORDS)).toEqual([{ robotId: ID, pose: POSE }]);
    expect(robotKind(ID, RECORDS, KINDS)).toBe('forklift');
  });

  it('does not hand its seed to the robot that takes its old name', () => {
    const robots = robotsOf(stateAfter(frame(1, OTHER, 'AMR-001')));
    expect(seedsToApply(robots, RECORDS)).toEqual([]);
    expect(robotKind(OTHER, RECORDS, KINDS)).toBeNull();
  });
});

describe('seedsToApply', () => {
  it('finds the seed of a robot connected without a serial', () => {
    const robots = robotsOf(stateAfter(frame(1, ID, null)));
    expect(seedsToApply(robots, RECORDS)).toEqual([{ robotId: ID, pose: POSE }]);
  });

  it('leaves out a seed the robot already has', () => {
    const [robot] = robotsOf(stateAfter(frame(1, ID, 'AMR-001')));
    expect(seedsToApply([{ ...robot, seedPose: { ...POSE } }], RECORDS)).toEqual([]);
  });
});

describe('robotNameOf', () => {
  it('names a robot as the live frame does, and one not in the frame as its record does', () => {
    const live = serialsOf(stateAfter(frame(1, ID, 'AMR-900')));
    expect(robotNameOf(ID, live, RECORDS)).toBe('AMR-900');
    expect(robotNameOf(OTHER, live, RECORDS)).toBe('AMR-002');
  });

  it('does not bring back the record name of a robot the fleet reports without one', () => {
    const live = serialsOf(stateAfter(frame(1, ID, null)));
    expect(robotNameOf(ID, live, RECORDS)).toBe('11111111');
  });

  it('gives a robot known to neither a short id', () => {
    const live = serialsOf(stateAfter(frame(1, ID, null)));
    expect(robotNameOf('33333333-3333-3333-3333-333333333333', live, RECORDS)).toBe('33333333');
  });

  it('leaves an id nothing names to the caller', () => {
    const live = serialsOf(stateAfter(frame(1, ID, null)));
    expect(knownRobotName(OTHER, live, RECORDS)).toBe('AMR-002');
    expect(knownRobotName(ID, live, RECORDS)).toBeNull();
    expect(knownRobotName('33333333-3333-3333-3333-333333333333', live, RECORDS)).toBeNull();
  });
});
