import { describe, expect, it } from 'vitest';

import { groupAlarmQueues } from './alarmQueues';
import type { AlarmLive } from './fleetTypes';

const stalled = (robot: string, params: Record<string, string> = {}, code = 'robot_drive_stalled'): AlarmLive => ({
  source: `id-${robot}`,
  code,
  grade: 'Warning',
  message: code,
  recovery: 'Auto',
  origin: 'Control',
  raised_at_ms: 0,
  params,
});
const behind = (robot: string, holders: string) => stalled(robot, { holders, variant: 'traffic_node' });
const nameOf = (id: string) => (id.startsWith('id-') ? id.slice(3) : null);
/** Each entry as what it stands for and the robots whose alarms it holds. */
const shape = (alarms: AlarmLive[]) =>
  groupAlarmQueues(alarms, nameOf).map((entry) =>
    entry.queue
      ? [[...entry.queue.fronts, ...entry.queue.ring].join('+'), entry.queue.alarms.map((a) => nameOf(a.source))]
      : nameOf(entry.alarm.source),
  );

describe('groupAlarmQueues', () => {
  it('follows the robot in front to the one at the front, which has no alarm itself', () => {
    const alarms = [behind('R9', 'R10'), behind('R8', 'R9'), behind('R10', 'R11'), behind('C6', 'R11')];
    expect(shape(alarms)).toEqual([['R11', ['R9', 'R8', 'R10', 'C6']]]);
  });

  it('keeps a queue of one, and every other alarm, as its own row in its own place', () => {
    const alarms = [
      stalled('R1', {}, 'motor_overheat'),
      behind('R2', 'R9'),
      behind('R3', 'R7'),
      stalled('R4', { limit_s: '30' }),
      behind('R5', 'R7'),
    ];
    expect(shape(alarms)).toEqual(['R1', 'R2', ['R7', ['R3', 'R5']], 'R4']);
  });

  it('leaves out a robot that moves and gets no nearer, though it names the one it gave way to', () => {
    const moving = (robot: string, holders: string) => stalled(robot, { holders, variant: 'no_nearer' });
    expect(shape([moving('R1', 'R2'), moving('R2', 'R1')])).toEqual(['R1', 'R2']);
    expect(shape([moving('R1', 'R2'), behind('R3', 'R1'), behind('R4', 'R3')])).toEqual(['R1', ['R1', ['R3', 'R4']]]);
  });

  it('leads to a stalled robot that names nobody in front, whose own alarm stays a row', () => {
    const alarms = [stalled('R1'), behind('R2', 'R1'), behind('R3', 'R2')];
    expect(shape(alarms)).toEqual(['R1', ['R1', ['R2', 'R3']]]);
  });

  it('takes a ring as one entry with whoever waits behind it, told by the fleet or found from the names', () => {
    const told = ['R1', 'R2'].map((robot) => stalled(robot, { ring: 'R1, R2', variant: 'traffic_ring' }));
    expect(shape([...told, behind('R3', 'R2')])).toEqual([['R1+R2', ['R1', 'R2', 'R3']]]);
    expect(shape([behind('R1', 'R2'), behind('R2', 'R1'), behind('R3', 'R1')])).toEqual([
      ['R1+R2', ['R1', 'R2', 'R3']],
    ]);
  });

  it('names every robot in the way, not only the one it follows', () => {
    expect(shape([behind('R1', 'R8, R9'), behind('R2', 'R1')])).toEqual([['R8+R9', ['R1', 'R2']]]);
  });

  it('gives the ring in the order of its names, as the fleet does not send the order of waiting', () => {
    // R1 waits for R3, R3 for R2 and R2 for R1.
    const alarms = [behind('R1', 'R3'), behind('R3', 'R2'), behind('R2', 'R1')];
    expect(shape(alarms)).toEqual([['R1+R2+R3', ['R1', 'R3', 'R2']]]);
  });

  it('keeps one alarm of each wording from right behind the front, which say what to do', () => {
    const idle = stalled('R3', { holders: 'R9', variant: 'traffic_no_wait_node' });
    const [entry] = groupAlarmQueues([behind('R1', 'R2'), behind('R2', 'R9'), idle, behind('R4', 'R9')], nameOf);
    expect(entry.queue?.leads.map((a) => nameOf(a.source))).toEqual(['R2', 'R3']);
  });

  it('holds every alarm once, whatever the waits look like', () => {
    const robots = Array.from({ length: 30 }, (_, i) => `R${i}`);
    const alarms = robots.map((robot, i) => behind(robot, `R${(i * 7 + 3) % 40}`));
    const held = groupAlarmQueues(alarms, nameOf).flatMap((e) => (e.queue ? e.queue.alarms : [e.alarm]));
    expect(held.map((a) => a.source).sort()).toEqual(alarms.map((a) => a.source).sort());
  });

  it('follows a robot without a serial by the id the fleet names it by', () => {
    const nameless = { ...behind('R1', 'R9'), source: 'gone' };
    const [entry, ...rest] = groupAlarmQueues([nameless, behind('R2', 'gone')], nameOf);
    expect(rest).toEqual([]);
    expect(entry.queue?.fronts).toEqual(['R9']);
  });
});
