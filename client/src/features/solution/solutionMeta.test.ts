import { describe, expect, it } from 'vitest';
import { robotCountOf, updateAvailable } from './solutionMeta';

describe('robotCountOf', () => {
  it('counts a draft by quantity and a live solution by instances', () => {
    expect(robotCountOf([{ model_id: 'a', count: 3 }, { model_id: 'b', count: 2 }])).toBe(5);
    expect(robotCountOf([{ model_id: 'a', instances: ['r1', 'r2'] }])).toBe(2);
  });

  it('reads nothing into a shape it does not know', () => {
    expect(robotCountOf(null)).toBe(0);
    expect(robotCountOf([null, 'x', { model_id: 'a' }])).toBe(0);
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
