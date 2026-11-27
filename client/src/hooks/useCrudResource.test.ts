import { describe, expect, it } from 'vitest';
import { inScope, keepRow, refreshKeptRow, withKeptRows } from './useCrudResource';

const row = (id: string, name = id, type_id = 't1') => ({ id, name, type_id });

describe('withKeptRows', () => {
  it('shows the page as it is with no rows kept', () => {
    const page = [row('a'), row('b')];
    expect(withKeptRows(page, [], {})).toBe(page);
  });

  it('leads with a kept row the page does not hold, as a row created onto another page', () => {
    const page = [row('a'), row('b')];
    expect(withKeptRows(page, [row('new')], {}).map((r) => r.id)).toEqual(['new', 'a', 'b']);
  });

  it('shows a kept row the page holds from the page, the newer read, in its place', () => {
    const page = [row('a', 'renamed'), row('b')];
    const shown = withKeptRows(page, [row('a', 'old')], {});
    expect(shown).toBe(page);
    expect(shown[0].name).toBe('renamed');
  });

  it("drops a kept row that left the list's scope, as an instance moved to another type", () => {
    const page = [row('a')];
    expect(withKeptRows(page, [row('moved', 'moved', 't2')], { type_id: 't1' })).toBe(page);
  });
});

describe('inScope', () => {
  it('judges only the fields the row carries, by exact value', () => {
    expect(inScope(row('a'), { type_id: 't1' })).toBe(true);
    expect(inScope(row('a'), { type_id: 't2' })).toBe(false);
    expect(inScope(row('a'), { model_id: 'm1' })).toBe(true);
  });
});

describe('keepRow', () => {
  it('puts the latest write first and drops the older copy of the same row', () => {
    const kept = keepRow(keepRow([row('a', 'v1')], row('b')), row('a', 'v2'));
    expect(kept).toEqual([row('a', 'v2'), row('b')]);
  });
});

describe('refreshKeptRow', () => {
  it('swaps in the newer copy of a kept row in its place', () => {
    expect(refreshKeptRow([row('a', 'v1'), row('b')], row('a', 'v2'))).toEqual([row('a', 'v2'), row('b')]);
  });

  it('does not start keeping an edited row it does not hold', () => {
    const kept = [row('a')];
    expect(refreshKeptRow(kept, row('c'))).toBe(kept);
  });
});
