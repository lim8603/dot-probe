import { describe, expect, it } from 'vitest';

import { compareNames } from './nameOrder';

describe('compareNames', () => {
  it('orders the numbers inside names by value', () => {
    expect(['BATT-1000', 'BATT-100', 'BATT-50', 'BATT-300-1LINE'].sort(compareNames)).toEqual([
      'BATT-50',
      'BATT-100',
      'BATT-300-1LINE',
      'BATT-1000',
    ]);
    expect(['RL-10', 'RL-2', 'RL-1'].sort(compareNames)).toEqual(['RL-1', 'RL-2', 'RL-10']);
  });

  it('reads letters without regard to case', () => {
    expect(['beta', 'Alpha', 'alpha2'].sort(compareNames)).toEqual(['Alpha', 'alpha2', 'beta']);
  });

  it('keeps names the numbers alone call equal in one fixed order', () => {
    expect(['EL-OVN-1', 'EL-OVN-01'].sort(compareNames)).toEqual(['EL-OVN-01', 'EL-OVN-1']);
    expect(['EL-OVN-01', 'EL-OVN-1'].sort(compareNames)).toEqual(['EL-OVN-01', 'EL-OVN-1']);
    expect(['a', 'A'].sort(compareNames)).toEqual(['A', 'a']);
    expect(compareNames('same', 'same')).toBe(0);
  });
});
