import { describe, expect, it } from 'vitest';

import { onMismatchOf, onMismatchOfType } from './useOnMismatch';

describe('what the fleet does with a wrong payload', () => {
  const read = (policy: unknown, solution: string | null = 's') =>
    onMismatchOf({ policy, solution } as unknown as Parameters<typeof onMismatchOf>[0]);

  it('is read from the policy the fleet acts on', () => {
    expect(read({ payload_hold: { on_mismatch: 'wait' } })).toBe('wait');
    expect(read({ payload_hold: { on_mismatch: 'carry_on' } })).toBe('carry_on');
    expect(read({ payload_hold: { on_mismatch: 'put_away' } })).toBe('put_away');
  });

  it('is unknown, not the default, where the fleet does not say', () => {
    expect([read({}), read(null), read({ payload_hold: { on_mismatch: 'brand_new' } })]).toEqual([null, null, null]);
    // Before a hand-over the fleet judges no payload.
    expect(read({ payload_hold: { on_mismatch: 'wait' } }, null)).toBeNull();
  });

  it('is what the payload type says itself, where it says', () => {
    const types = [{ name: 'tote', on_mismatch: 'put_away' as const }, { name: 'foil', on_mismatch: null }];
    expect(['tote', 'foil', 'gone', ''].map((name) => onMismatchOfType(types, name))).toEqual(['put_away', null, null, null]);
  });
});
