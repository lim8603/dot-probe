import { describe, expect, it } from 'vitest';
import { ApiError } from '../../api/types';
import { livePlacements, placementsRefusing } from './robotPlacements';

const at = (solution_name: string, lifecycle: string) => ({ solution_id: `id of ${solution_name}`, solution_name, lifecycle });
const row = { placements: [at('Floor 1', 'live'), at('Trial, line 2', 'draft'), at('Trial', 'draft'), at('Trial', 'retired')] };
const refused = (reason_code: string, names: string) =>
  new ApiError(409, 'refused', { reason_code, reason_params: { count: '1', names } });

describe('solutions that keep a robot from being deleted', () => {
  it('are the live ones as far as the row says', () => {
    expect(livePlacements(row).map((p) => p.solution_name)).toEqual(['Floor 1']);
    expect(livePlacements({ placements: null })).toEqual([]);
  });

  it('are those a refused delete names, one whose name holds a comma included', () => {
    const named = (names: string) => placementsRefusing(refused('robot_instance.assigned', names), row);
    expect(named('Trial, line 2')?.map((p) => p.solution_name)).toContain('Trial, line 2');
    expect(named('Trial')).toEqual([at('Trial', 'draft')]);
    expect(named('Floor 1, Trial')?.map((p) => p.solution_name)).toEqual(['Floor 1', 'Trial']);
    // Assigned since the row was read: nothing to open yet.
    expect(named('Floor 2')).toEqual([]);
  });

  it('are none when the delete was refused for something else', () => {
    expect(placementsRefusing(refused('robot_instance.updates_unfinished', ''), row)).toBeNull();
    expect(placementsRefusing(new Error('no answer'), row)).toBeNull();
  });
});
