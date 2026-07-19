import { describe, expect, it } from 'vitest';
import { parseFleetUpdate } from './fleetTypes';

const VALID = {
  sim_time_ms: 1200,
  robots: [{ robot_id: 'a4f0c6f2-0000-0000-0000-000000000001', x: 1.5, y: -2, theta: 0.25 }],
  events: ['MissionCompleted'],
};

describe('parseFleetUpdate (ADR-025 런타임 가드)', () => {
  it('올바른 프레임을 통과시킨다', () => {
    expect(parseFleetUpdate(VALID)).toEqual(VALID);
  });

  it('로봇이 없는 프레임도 유효하다', () => {
    expect(parseFleetUpdate({ sim_time_ms: 0, robots: [], events: [] })).not.toBeNull();
  });

  it.each([
    ['null', null],
    ['배열', []],
    ['sim_time_ms 문자열', { ...VALID, sim_time_ms: '1200' }],
    ['robots 비배열', { ...VALID, robots: {} }],
    ['robot 좌표 문자열', { ...VALID, robots: [{ robot_id: 'r', x: '1', y: 2, theta: 3 }] }],
    ['robot_id 누락', { ...VALID, robots: [{ x: 1, y: 2, theta: 3 }] }],
    ['events 비문자열', { ...VALID, events: [42] }],
    ['events 누락', { sim_time_ms: 1, robots: [] }],
  ])('형태가 어긋난 프레임(%s)을 버린다', (_label, frame) => {
    expect(parseFleetUpdate(frame)).toBeNull();
  });
});
