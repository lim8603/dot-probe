import { describe, expect, it } from 'vitest';
import { servedElsewhere } from './servingGate';

const PICKED = '0b6c1d9e-1f2a-4b3c-8d4e-5f6a7b8c9d0e';
const OTHER = '7a1c3e58-0000-4000-8000-000000000001';
const LIVES = [
  { id: PICKED, name: 'Floor 1' },
  { id: OTHER, name: 'Floor 2' },
];

describe('servedElsewhere', () => {
  it('is nothing while the fleet serves the picked solution, in any case', () => {
    expect(servedElsewhere(PICKED, PICKED, LIVES)).toBeNull();
    expect(servedElsewhere(PICKED, PICKED.toUpperCase(), LIVES)).toBeNull();
  });

  it('is nothing when the fleet serves no solution or its status is unknown', () => {
    expect(servedElsewhere(PICKED, null, LIVES)).toBeNull();
    expect(servedElsewhere(PICKED, undefined, LIVES)).toBeNull();
    expect(servedElsewhere(PICKED, '', LIVES)).toBeNull();
  });

  it('names the other running solution the fleet serves', () => {
    expect(servedElsewhere(PICKED, OTHER, LIVES)).toEqual({ name: 'Floor 2' });
  });

  it('still covers when the other solution is not in the running list', () => {
    expect(servedElsewhere(PICKED, 'ffffffff-ffff-4fff-8fff-ffffffffffff', LIVES)).toEqual({ name: null });
  });
});
