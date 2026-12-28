import { describe, expect, it } from 'vitest';
import { booleanStateChip, normalizeChips } from './chips';

describe('normalizeChips', () => {
  it('trims, drops empty values and duplicates, keeping order', () => {
    expect(normalizeChips([' lift ', 'tow', 'lift', '', '  '])).toEqual(['lift', 'tow']);
  });
});

describe('booleanStateChip', () => {
  it('on = filled + success, off = outlined + default', () => {
    expect(booleanStateChip(true)).toEqual({ color: 'success', variant: 'filled' });
    expect(booleanStateChip(false)).toEqual({ color: 'default', variant: 'outlined' });
  });
});
