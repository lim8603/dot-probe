import { describe, expect, it } from 'vitest';
import { parseFleetUpdate, toRobotStatus } from './fleetTypes';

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

describe('parseFleetUpdate (ADR-025 런타임 가드)', () => {
  it('올바른 프레임을 통과시킨다', () => {
    expect(parseFleetUpdate(VALID)).toEqual(VALID);
  });

  it('로봇·이벤트·임무가 모두 빈 프레임도 유효하다', () => {
    expect(parseFleetUpdate({ sim_time_ms: 0, robots: [], events: [], missions: [] })).not.toBeNull();
  });

  /** 선택 필드가 없어도 통과해야 한다 — 가드가 필수 필드보다 넓으면 서버가
   *  필드를 하나 비울 때마다 프레임이 통째로 버려진다. */
  it('선택 필드(serial_number·current_task)가 없어도 통과한다', () => {
    const lean = { ...ROBOT } as Record<string, unknown>;
    delete lean.serial_number;
    delete lean.current_task;
    expect(parseFleetUpdate({ ...VALID, robots: [lean] })).not.toBeNull();
  });

  it.each([
    ['null', null],
    ['배열', []],
    ['sim_time_ms 문자열', { ...VALID, sim_time_ms: '1200' }],
    ['robots 비배열', { ...VALID, robots: {} }],
    ['robot 좌표 문자열', { ...VALID, robots: [{ ...ROBOT, x: '1' }] }],
    ['robot_id 누락', { ...VALID, robots: [{ ...ROBOT, robot_id: undefined }] }],
    ['robot status 누락', { ...VALID, robots: [{ ...ROBOT, status: undefined }] }],
    ['event kind 누락', { ...VALID, events: [{ ...EVENT, kind: undefined }] }],
    ['event 가 문자열(구 계약)', { ...VALID, events: ['MissionCompleted'] }],
    ['events 누락', { sim_time_ms: 1, robots: [], missions: [] }],
    ['missions 누락', { sim_time_ms: 1, robots: [], events: [] }],
  ])('형태가 어긋난 프레임(%s)을 버린다', (_label, frame) => {
    expect(parseFleetUpdate(frame)).toBeNull();
  });
});

describe('toRobotStatus', () => {
  it('아는 값만 통과시키고 나머지는 null 로 내린다', () => {
    expect(toRobotStatus('Working')).toBe('Working');
    expect(toRobotStatus('Offline')).toBe('Offline');
    expect(toRobotStatus('Navigating')).toBeNull();
    expect(toRobotStatus(undefined)).toBeNull();
  });
});
