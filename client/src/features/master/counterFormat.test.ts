import { describe, expect, it } from 'vitest';
import { counterAmount, groupCounters } from './counterFormat';

const value = (item: string, unit: string, n: number) => ({ item, unit, value: n, source: 'robot_server' });

describe('groupCounters', () => {
  it('orders counters by group and leaves out the ones not sent', () => {
    const grouped = groupCounters([value('charges', 'count', 2), value('task_s', 's', 5), value('pc_on_s', 's', 9)]);
    expect(grouped.map((g) => [g.group, g.rows.map((r) => r.item)])).toEqual([
      ['running', ['pc_on_s', 'task_s']],
      ['charge', ['charges']],
    ]);
  });

  it('keeps a counter it does not know and drops the robot bookkeeping', () => {
    const grouped = groupCounters([value('lidar_scans', 'count', 3), value('pc_on_boot_base_s', 's', 1)]);
    expect(grouped.map((g) => [g.group, g.rows.map((r) => r.item)])).toEqual([['other', ['lidar_scans']]]);
  });
});

describe('counterAmount', () => {
  const amount = (item: string, unit: string, n: number) => counterAmount(value(item, unit, n), 'en');

  it('words a time by its size and never reads more than was counted', () => {
    expect(amount('task_s', 's', 59.9)).toEqual({ key: 'seconds', values: { s: '59' } });
    expect(amount('task_s', 's', 3599)).toEqual({ key: 'minutes', values: { m: '59' } });
    expect(amount('pc_on_s', 's', 3_600_061)).toEqual({ key: 'hoursMinutes', values: { h: '1,000', m: '1' } });
  });

  it('words a distance in metres, then kilometres', () => {
    expect(amount('odometer_m', 'm', 999.9)).toEqual({ key: 'm', values: { n: '999' } });
    expect(amount('odometer_m', 'm', 12_399)).toEqual({ key: 'km', values: { n: '12.3' } });
  });

  it('counts tasks apart from other times, and keeps an unknown unit as sent', () => {
    expect(amount('tasks_done', 'count', 4).key).toBe('tasks');
    expect(amount('charges', 'count', 4).key).toBe('times');
    expect(amount('heat', 'K', 2.5)).toEqual({ key: 'raw', values: { n: '2.5', unit: 'K' } });
  });
});
