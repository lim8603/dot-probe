import { describe, expect, it } from 'vitest';

import i18n from '../../i18n';
import { messageParams, removedRobots, robotCountOf, stateLabelKey, updateAvailable } from './solutionMeta';

const tOf = (lng: string) => i18n.getFixedT(lng, 'solution');

describe('messageParams', () => {
  it('reads a list as a comma-separated run and keeps the rest', () => {
    expect(messageParams(tOf('ko'), { count: 2, names: ['A', 'B'] })).toEqual({
      count: 2,
      names: 'A, B',
    });
  });

  it('is empty without params', () => {
    expect(messageParams(tOf('ko'), null)).toEqual({});
  });

  it('words a message among the values, in a list and inside another message', () => {
    const rest = { code: 'gate.and_more', params: { count: 2 }, text: 'and 2 more' };
    const dock = {
      code: 'gate.dock_wrong',
      params: {
        ports: 'R-1',
        contact: 'c',
        why: [{ code: 'gate.dock_not_marked', params: {}, text: 'not marked dock' }],
      },
      text: 'R-1 @ c (not marked dock)',
    };
    const params = { ports: [dock, rest] };
    expect(messageParams(tOf('ko'), params)).toEqual({ ports: 'R-1 @ c (「도크」 표시 없음), 외 2개' });
    expect(messageParams(tOf('en'), params)).toEqual({
      ports: 'R-1 @ c (not marked "dock"), and 2 more',
    });
    expect(messageParams(tOf('zh'), params)).toEqual({ ports: 'R-1 @ c（未标记“停靠位”）, 另有 2 项' });
  });

  it('words why no robot carries a payload, its name in each', () => {
    const why = (code: string, params: object) => ({ code, params: { name: 'roll', ...params }, text: 'server words' });
    const payloads = [why('gate.payload_no_slot_takes', {}), why('gate.payload_too_heavy', { weight: 800 })];
    for (const lng of ['ko', 'en', 'zh']) {
      const said = tOf(lng)('server.gate.payloads_uncarried', messageParams(tOf(lng), { count: 2, payloads }));
      expect(said.match(/roll/g), lng).toHaveLength(2);
      expect(said, lng).toContain('800 kg');
      expect(said, lng).not.toMatch(/server words|\{\{/);
    }
  });

  it('keeps the English text of a code it does not know', () => {
    const later = { code: 'gate.not_yet_known', params: {}, text: 'as the server said it' };
    expect(messageParams(tOf('ko'), { names: ['A', later] })).toEqual({
      names: 'A, as the server said it',
    });
  });
});

describe('stateLabelKey', () => {
  it('maps both axes a history entry can carry', () => {
    expect(stateLabelKey('Running(Live)')).toBe('solutions.state.runningLive');
    expect(stateLabelKey('Stopped')).toBe('solutions.state.stopped');
    expect(stateLabelKey('draft')).toBe('solutions.lifecycle.draft');
  });

  it('leaves an unknown value to the caller', () => {
    expect(stateLabelKey('SHADOW')).toBeNull();
  });
});

describe('robotCountOf', () => {
  it('counts the robots a solution names', () => {
    expect(
      robotCountOf([
        { model_id: 'a', instances: ['r1', 'r2'] },
        { model_id: 'b', instances: ['r3'] },
      ]),
    ).toBe(3);
  });

  it('reads nothing into a shape it does not know', () => {
    expect(robotCountOf(null)).toBe(0);
    expect(robotCountOf([null, 'x', { model_id: 'a' }])).toBe(0);
    // Retired quantity rows (ADR-073) point at no robot.
    expect(robotCountOf([{ model_id: 'a', count: 3 }])).toBe(0);
  });
});

describe('updateAvailable', () => {
  it('is true only when a newer number than the pin exists', () => {
    expect(updateAvailable({ map_version_no: 1, map_latest_version_no: 2 })).toBe(true);
    expect(updateAvailable({ map_version_no: 2, map_latest_version_no: 2 })).toBe(false);
  });

  it('says nothing for an unpinned solution', () => {
    expect(updateAvailable({ map_version_no: null, map_latest_version_no: 3 })).toBe(false);
  });
});

describe('removedRobots', () => {
  const row = (model: string, ...instances: string[]) => ({ model_id: model, instances });

  it('names the robots no row holds any more, in the order they were assigned', () => {
    const before = [row('m1', 'a', 'b'), row('m2', 'c')];
    expect(removedRobots(before, [row('m1', 'b')])).toEqual(['a', 'c']);
    expect(removedRobots(before, [])).toEqual(['a', 'b', 'c']);
  });

  it('is empty when robots are only added, or stand under another model', () => {
    const before = [row('m1', 'a')];
    expect(removedRobots(before, [row('m1', 'a', 'd')])).toEqual([]);
    expect(removedRobots(before, [row('m2', 'a')])).toEqual([]);
  });
});
