import { describe, expect, it } from 'vitest';
import { messageParams, robotCountOf, stateLabelKey, updateAvailable } from './solutionMeta';

describe('messageParams', () => {
  it('reads a list as a comma-separated run and keeps the rest', () => {
    expect(messageParams({ count: 2, names: ['A', 'B'] })).toEqual({ count: 2, names: 'A, B' });
  });

  it('is empty without params', () => {
    expect(messageParams(null)).toEqual({});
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
