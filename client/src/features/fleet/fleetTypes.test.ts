import { describe, expect, it } from 'vitest';
import { parseFleetUpdate, robotFromLive, toRobotStatus } from './fleetTypes';

const ROBOT = {
  robot_id: 'a4f0c6f2-0000-0000-0000-000000000001',
  serial_number: 'AMR-001',
  x: 1.5,
  y: -2,
  theta: 0.25,
  velocity: 0.4,
  mode: 'Navigating',
  health: 'Nominal',
  battery: 0.72,
  current_task: null,
  status: 'Working',
};

const EVENT = {
  sim_time_ms: 1180,
  kind: 'MissionCompleted',
  category: 'Mission',
  robot_id: null,
  mission_id: 'm-1',
  order_id: null,
  severity: null,
  detail: null,
};

const VALID = {
  sim_time_ms: 1200,
  robots: [ROBOT],
  events: [EVENT],
  missions: [{ mission_id: 'm-2', state: 'Running', total_tasks: 3, completed_tasks: 1 }],
};

describe('parseFleetUpdate (runtime guard, ADR-025)', () => {
  it('accepts a well-formed frame', () => {
    expect(parseFleetUpdate(VALID)).toEqual(VALID);
  });

  it('accepts a frame with no robots, events or missions', () => {
    expect(parseFleetUpdate({ sim_time_ms: 0, robots: [], events: [], missions: [] })).not.toBeNull();
  });

  // A guard stricter than the required fields would drop the whole frame whenever the server
  // omits one optional field.
  it('accepts a frame without the optional fields (serial_number, current_task)', () => {
    const lean = { ...ROBOT } as Record<string, unknown>;
    delete lean.serial_number;
    delete lean.current_task;
    expect(parseFleetUpdate({ ...VALID, robots: [lean] })).not.toBeNull();
  });

  it.each([
    ['null', null],
    ['array', []],
    ['sim_time_ms as string', { ...VALID, sim_time_ms: '1200' }],
    ['robots not an array', { ...VALID, robots: {} }],
    ['robot coordinate as string', { ...VALID, robots: [{ ...ROBOT, x: '1' }] }],
    ['robot_id missing', { ...VALID, robots: [{ ...ROBOT, robot_id: undefined }] }],
    ['robot status missing', { ...VALID, robots: [{ ...ROBOT, status: undefined }] }],
    ['event kind missing', { ...VALID, events: [{ ...EVENT, kind: undefined }] }],
    ['event as a bare string (old contract)', { ...VALID, events: ['MissionCompleted'] }],
    ['events missing', { sim_time_ms: 1, robots: [], missions: [] }],
    ['missions missing', { sim_time_ms: 1, robots: [], events: [] }],
  ])('drops a malformed frame (%s)', (_label, frame) => {
    expect(parseFleetUpdate(frame)).toBeNull();
  });
});

describe('toRobotStatus', () => {
  it('passes known values and maps the rest to null', () => {
    expect(toRobotStatus('Working')).toBe('Working');
    expect(toRobotStatus('Offline')).toBe('Offline');
    expect(toRobotStatus('Starting')).toBe('Starting');
    expect(toRobotStatus('Navigating')).toBeNull();
    expect(toRobotStatus(undefined)).toBeNull();
  });
});

describe('robotFromLive', () => {
  const held = { seedPose: null, lastFrameMs: 1200, trail: [] };

  it('carries every state a frame holds, so a recorded frame shows what the live one did', () => {
    const recorded = {
      ...ROBOT,
      localized: true,
      run_state: 'Running',
      paused: true,
      fault: 'Bumper',
      estop_release: 'Manual',
      enabled: false,
      payload_aboard: true,
      carrying: 'present',
      load: true,
      redirect: { place: 'P-4', by: 'u-1' },
      link: { kind: 'wifi', rssi_dbm: -61 },
      route: ['N1', 'N2'],
    } as unknown as Parameters<typeof robotFromLive>[0];
    expect(robotFromLive(recorded, held)).toMatchObject({
      livePose: { x: 1.5, y: -2, theta: 0.25 },
      runState: 'Running',
      paused: true,
      fault: 'Bumper',
      estopRelease: 'Manual',
      enabled: false,
      payloadAboard: true,
      carrying: 'present',
      load: true,
      redirect: { place: 'P-4', by: 'u-1' },
      link: { kind: 'wifi', rssi_dbm: -61 },
      route: ['N1', 'N2'],
      lastFrameMs: 1200,
    });
  });

  it('leaves a field a frame recorded before it existed unknown, apart from none', () => {
    const old = ROBOT as unknown as Parameters<typeof robotFromLive>[0];
    const robot = robotFromLive(old, held);
    expect(robot.livePose).toBeNull();
    expect(robot.runState).toBeUndefined();
    expect(robot.enabled).toBeUndefined();
    expect(robot.redirect).toBeUndefined();
    expect(robot.link).toBeNull();
    expect('redirect' in robot).toBe(true);
  });

  it('keeps a flow cap of zero, which stands the robot, apart from no cap', () => {
    const at = (speed_cap_mps: number | null) =>
      robotFromLive({ ...ROBOT, speed_cap_mps } as unknown as Parameters<typeof robotFromLive>[0], held).speedCapMps;
    expect(at(0.6)).toBe(0.6);
    expect(at(0)).toBe(0);
    expect(at(null)).toBeNull();
  });

  it('keeps an intake with nothing held apart from a frame that carries no intake', () => {
    const at = (intake: unknown) =>
      robotFromLive({ ...ROBOT, intake } as unknown as Parameters<typeof robotFromLive>[0], held).intake;
    const clear = { refused: [], missing_capabilities: [], contract_version: 7 };
    expect(at(clear)).toEqual(clear);
    expect(at(null)).toBeNull();
    expect(at(undefined)).toBeNull();
  });
});
