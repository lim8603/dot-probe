import { describe, expect, it } from 'vitest';
import { keepRow, withKeptRows } from './useCrudResource';

const row = (id: string, name = id) => ({ id, name });

describe('withKeptRows', () => {
  it('shows the page as it is with no rows kept', () => {
    const page = [row('a'), row('b')];
    expect(withKeptRows(page, [])).toBe(page);
  });

  it('leads with a kept row the page does not hold, as a row created onto another page', () => {
    const page = [row('a'), row('b')];
    expect(withKeptRows(page, [row('new')]).map((r) => r.id)).toEqual(['new', 'a', 'b']);
  });

  it('shows a kept row the page holds from the page, the newer read, in its place', () => {
    const page = [row('a', 'renamed'), row('b')];
    const shown = withKeptRows(page, [row('a', 'old')]);
    expect(shown).toBe(page);
    expect(shown[0].name).toBe('renamed');
  });
});

describe('keepRow', () => {
  it('puts the latest write first and drops the older copy of the same row', () => {
    const kept = keepRow(keepRow([row('a', 'v1')], row('b')), row('a', 'v2'));
    expect(kept).toEqual([row('a', 'v2'), row('b')]);
  });
});
