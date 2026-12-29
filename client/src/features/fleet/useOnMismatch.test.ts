import { describe, expect, it } from 'vitest';

import { onMismatchOf } from './useOnMismatch';

describe('what the fleet does with a wrong payload', () => {
  const read = (policy: unknown, solution: string | null = 's') =>
    onMismatchOf({ policy, solution } as unknown as Parameters<typeof onMismatchOf>[0]);

  it('is read from the policy the fleet acts on', () => {
    expect(read({ payload_hold: { on_mismatch: 'wait' } })).toBe('wait');
    expect(read({ payload_hold: { on_mismatch: 'carry_on' } })).toBe('carry_on');
  });

  it('is unknown, not the default, where the fleet does not say', () => {
    expect([read({}), read(null), read({ payload_hold: { on_mismatch: 'brand_new' } })]).toEqual([null, null, null]);
    // Before a hand-over the fleet judges no payload.
    expect(read({ payload_hold: { on_mismatch: 'wait' } }, null)).toBeNull();
  });
});
