import { describe, expect, it } from 'vitest';

import { sameRecord } from './useStableValue';

describe('sameRecord', () => {
  it('compares keys and values, not identity', () => {
    expect(sameRecord({ a: 'x', b: 'y' }, { b: 'y', a: 'x' })).toBe(true);
    expect(sameRecord({ a: 'x' }, { a: 'z' })).toBe(false);
    expect(sameRecord({ a: 'x' }, { a: 'x', b: 'y' })).toBe(false);
    expect(sameRecord({}, {})).toBe(true);
  });

  it('compares values with the given equality', () => {
    const same = (p: { kind: string }, q: { kind: string }) => p.kind === q.kind;
    expect(sameRecord({ z: { kind: 'occupied' } }, { z: { kind: 'occupied' } }, same)).toBe(true);
    expect(sameRecord({ z: { kind: 'occupied' } }, { z: { kind: 'reserved' } }, same)).toBe(false);
  });
});
