import { describe, expect, it } from 'vitest';
import { asStringArray } from './capabilityList';

describe('asStringArray', () => {
  it('keeps only string entries', () => {
    expect(asStringArray(['lift', 'tow'])).toEqual(['lift', 'tow']);
    expect(asStringArray(['lift', { name: 'tow' }, 3, null])).toEqual(['lift']);
  });

  it('returns an empty array for a non-array', () => {
    expect(asStringArray(null)).toEqual([]);
    expect(asStringArray(undefined)).toEqual([]);
    expect(asStringArray({ lift: true })).toEqual([]);
  });
});
