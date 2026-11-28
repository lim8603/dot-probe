import { describe, expect, it } from 'vitest';
import {
  initialListState,
  inScope,
  keepRow,
  refreshKeptRow,
  rereadKeptRows,
  scopeInEffect,
  withKeptRows,
} from './useCrudResource';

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

describe('initialListState', () => {
  it('lists by the default filters, which are the scope and do not count as narrowing', () => {
    const state = initialListState({ filters: { type_id: 't1' } });
    expect(state.query.filters).toEqual({ type_id: 't1' });
    expect(state.scope).toEqual({ type_id: 't1' });
    expect(state.baseFilters).toBe(JSON.stringify({ type_id: 't1' }));
  });

  it('restores a search as narrowing, never as the scope', () => {
    const state = initialListState({ search: { name: 'Hall' } });
    expect(state.query.filters).toEqual({ name: 'Hall' });
    expect(state.scope).toEqual({});
    expect(JSON.stringify(state.query.filters)).not.toBe(state.baseFilters);
  });

  it('shows a background made onto another page under a restored name search', () => {
    // The server matches the name by part, so `Hall Z` belongs to a `Hall` search.
    const { query, scope } = initialListState({ search: { name: 'Hall' } });
    const page = [row('hall-a', 'Hall A')];
    const shown = withKeptRows(page, [row('hall-z', 'Hall Z')], scopeInEffect(scope, query.filters));
    expect(shown.map((r) => r.id)).toEqual(['hall-z', 'hall-a']);
  });
});

describe('scopeInEffect', () => {
  it('keeps a mount filter the list still has with the same value', () => {
    const scope = { type_id: 't1' };
    expect(scopeInEffect(scope, { type_id: 't1', name: 'Hall' })).toEqual({ type_id: 't1' });
  });

  it('lets go of a mount filter a person changed or cleared, as the user state filter', () => {
    expect(scopeInEffect({ state: 'Active' }, { state: 'Locked' })).toEqual({});
    expect(scopeInEffect({ state: 'Active' }, {})).toEqual({});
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

describe('rereadKeptRows', () => {
  it('swaps in the reread copy of a row left as it was, and drops one the server no longer has', () => {
    const a = row('a', 'v1');
    const gone = row('gone');
    const reread = new Map([
      ['a', row('a', 'v2')],
      ['gone', null],
    ]);
    expect(rereadKeptRows([a, gone], [a, gone], reread)).toEqual([row('a', 'v2')]);
  });

  it('keeps a row kept while the reread was out, as a background the wizard revealed', () => {
    const a = row('a');
    const revealed = row('b');
    const shown = rereadKeptRows(keepRow([a], revealed), [a], new Map([['a', row('a', 'v2')]]));
    expect(shown.map((r) => r.id)).toEqual(['b', 'a']);
  });

  it('keeps an edit made while the reread was out over the older read', () => {
    const before = row('a', 'v1');
    const edited = refreshKeptRow([before], row('a', 'edited'));
    expect(rereadKeptRows(edited, [before], new Map([['a', row('a', 'stale')]]))).toEqual([row('a', 'edited')]);
  });

  it('does not bring back a row deleted while the reread was out', () => {
    const a = row('a');
    expect(rereadKeptRows([], [a], new Map([['a', row('a')]]))).toEqual([]);
  });
});
