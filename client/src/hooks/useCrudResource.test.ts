import { describe, expect, it } from 'vitest';
import { ApiError } from '../api/types';
import {
  initialListState,
  inScope,
  keepRow,
  refreshKeptRow,
  rereadAnswers,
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
  // Each copy is stamped with the moment it was written, as the hook does.
  const clock = () => {
    const at = new Map<object, number>();
    return {
      write: <R extends object>(r: R, when: number) => (at.set(r, when), r),
      writtenAt: (r: object) => at.get(r) ?? 0,
    };
  };

  it('swaps in the reread copy of a row left as it was, and drops one the server no longer has', () => {
    const { write, writtenAt } = clock();
    const a = write(row('a', 'v1'), 1);
    const gone = write(row('gone'), 1);
    const reread = new Map([
      ['a', row('a', 'v2')],
      ['gone', null],
    ]);
    expect(rereadKeptRows([a, gone], reread, 2, writtenAt)).toEqual([row('a', 'v2')]);
  });

  it('keeps a row kept while the reread was out, as a background the wizard revealed', () => {
    const { write, writtenAt } = clock();
    const a = write(row('a'), 1);
    const revealed = write(row('b'), 3);
    const shown = rereadKeptRows(keepRow([a], revealed), new Map([['a', row('a', 'v2')]]), 2, writtenAt);
    expect(shown.map((r) => r.id)).toEqual(['b', 'a']);
    expect(shown[1].name).toBe('v2');
  });

  it('keeps an edit made while the reread was out over the older read', () => {
    const { write, writtenAt } = clock();
    const before = write(row('a', 'v1'), 1);
    const edited = refreshKeptRow([before], write(row('a', 'edited'), 3));
    expect(rereadKeptRows(edited, new Map([['a', row('a', 'stale')]]), 2, writtenAt)).toEqual([row('a', 'edited')]);
  });

  it('takes the later reread over an earlier one, in whichever order they answer', () => {
    const { write, writtenAt } = clock();
    const v1 = write(row('a', 'v1'), 1);
    // A begins at 2 and B at 3, both from v1; B reads newer data.
    const readA = () => new Map([['a', write(row('a', 'v2'), 2)]]);
    const readB = () => new Map([['a', write(row('a', 'v3'), 3)]]);
    const aFirst = rereadKeptRows(rereadKeptRows([v1], readA(), 2, writtenAt), readB(), 3, writtenAt);
    const bFirst = rereadKeptRows(rereadKeptRows([v1], readB(), 3, writtenAt), readA(), 2, writtenAt);
    expect(aFirst).toEqual([row('a', 'v3')]);
    expect(bFirst).toEqual([row('a', 'v3')]);
  });

  it('leaves a row whose reread failed for a later reread to bring, and drops only one the server says is gone', async () => {
    const { write, writtenAt } = clock();
    const v1 = write(row('a', 'v1'), 1);
    const gone = write(row('gone'), 1);
    // A (begun at 2) fails for a while; B (begun at 3) answers. A answers first.
    const readA = await rereadAnswers([
      ['a', Promise.reject(new ApiError(503, 'unavailable'))],
      ['gone', Promise.reject(new ApiError(404, 'not found'))],
    ]);
    const afterA = rereadKeptRows([v1, gone], readA, 2, writtenAt);
    expect(afterA).toEqual([v1]);
    const readB = await rereadAnswers([['a', Promise.resolve(write(row('a', 'v3'), 3))]]);
    expect(rereadKeptRows(afterA, readB, 3, writtenAt)).toEqual([row('a', 'v3')]);
  });

  it('does not bring back a row deleted while the reread was out', () => {
    expect(rereadKeptRows([], new Map([['a', row('a')]]), 2, () => 0)).toEqual([]);
  });
});
