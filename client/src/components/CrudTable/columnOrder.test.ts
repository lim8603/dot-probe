import { describe, expect, it } from 'vitest';

import { nameComparator } from './columnOrder';

const byName = (a: unknown, b: unknown) => nameComparator(a, b, undefined as never, undefined as never);

describe('nameComparator', () => {
  it('orders a text column by name, the numbers inside by value', () => {
    expect(['RL-10', 'RL-2', 'RL-1'].sort(byName)).toEqual(['RL-1', 'RL-2', 'RL-10']);
  });

  it('puts empty cells after the rest', () => {
    expect(['B', null, '', 'A', undefined].sort(byName)).toEqual(['A', 'B', null, '', undefined]);
  });

  it('reads a number held in a text column by its value', () => {
    expect([10, 9, 100].sort(byName)).toEqual([9, 10, 100]);
    expect([1.1, 1.5, -5, 3].sort(byName)).toEqual([-5, 1.1, 1.5, 3]);
  });
});
