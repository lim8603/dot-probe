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

  it('reads letters before case, and case only breaks a tie', () => {
    expect(['beta', 'Alpha', 'alpha2'].sort(compareNames)).toEqual(['Alpha', 'alpha2', 'beta']);
    expect(['A', 'a'].sort(compareNames)).toEqual(['a', 'A']);
  });

  it('keeps names the numbers alone call equal in one fixed order', () => {
    expect(['EL-OVN-1', 'EL-OVN-01'].sort(compareNames)).toEqual(['EL-OVN-01', 'EL-OVN-1']);
    expect(['EL-OVN-01', 'EL-OVN-1'].sort(compareNames)).toEqual(['EL-OVN-01', 'EL-OVN-1']);
    expect(compareNames('same', 'same')).toBe(0);
  });

  it('breaks a tie by code point, as the server breaks it by UTF-8 bytes', () => {
    // The collator holds these equal; UTF-16 code units would put the supplementary one first.
    const bmp = 'RL️';
    const supplementary = 'RL\u{E0100}';
    expect([supplementary, bmp].sort(compareNames)).toEqual([bmp, supplementary]);
    expect([bmp, supplementary].sort(compareNames)).toEqual([bmp, supplementary]);
  });

  // The expected order is what PostgreSQL answered for `ORDER BY name COLLATE probe_natural`.
  it('orders names as the Solution server sorts its list pages', () => {
    const names = 'RL-10 RL-2 rl-3 RL-1 EL-OVN-01 EL-OVN-1 EL-OVN-002 BATT-100 BATT-50 batt-60 충전기 컨베이어 Charger apple Apple Zeta _x 10 9 a10 A9 가-2 가-10 Ápple apple2';
    const server = '_x 9 10 A9 a10 apple Apple Ápple apple2 BATT-50 batt-60 BATT-100 Charger EL-OVN-01 EL-OVN-1 EL-OVN-002 RL-1 RL-2 rl-3 RL-10 Zeta 가-2 가-10 충전기 컨베이어';
    expect(names.split(' ').sort(compareNames).join(' ')).toBe(server);
  });
});
