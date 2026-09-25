import { describe, expect, it } from 'vitest';
import { asStringArray, mergeCapabilities } from './capabilityList';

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

describe('mergeCapabilities', () => {
  it('preserves non-string entries the form cannot see', () => {
    const original = ['lift', { name: 'tow', max_kg: 500 }];
    // The user only saw and edited the string 'lift'; the object entry must survive.
    expect(mergeCapabilities(original, ['lift'])).toEqual(['lift', { name: 'tow', max_kg: 500 }]);
  });

  it('applies the edited strings and keeps non-string entries', () => {
    const original = ['lift', { name: 'tow' }];
    expect(mergeCapabilities(original, ['lift', 'push'])).toEqual([
      'lift',
      'push',
      { name: 'tow' },
    ]);
  });

  it('keeps non-string entries when every string is removed', () => {
    expect(mergeCapabilities(['lift', { name: 'tow' }], [])).toEqual([{ name: 'tow' }]);
  });

  it('normalizes the edited list (duplicates and whitespace)', () => {
    expect(mergeCapabilities(null, [' lift ', 'lift'])).toEqual(['lift']);
  });

  it('uses only the edited list when the original is not an array', () => {
    expect(mergeCapabilities(null, ['lift'])).toEqual(['lift']);
    expect(mergeCapabilities({ lift: true }, ['lift'])).toEqual(['lift']);
  });
});
