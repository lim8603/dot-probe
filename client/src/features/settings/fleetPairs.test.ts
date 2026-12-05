import { describe, expect, it } from 'vitest';
import type { components } from '../../api/types';
import { databaseBody, holderOf, isDatabaseUrl, rebaseDraft, sameHost, showsMask, standbyOf } from './fleetPairs';

type FleetPair = components['schemas']['FleetPair'];

const pair = (over: Partial<FleetPair>): FleetPair => ({
  id: 'p',
  name: 'pair',
  main_host: 'fleet-1a',
  backup_host: 'fleet-1b',
  held: false,
  holder_host: null,
  generation: 0,
  standby_db: 'unknown',
  used_by: [],
  updated_at: '2026-12-04T00:00:00Z',
  ...over,
});

describe('holderOf', () => {
  it('names the side holding the lease, host names compared without case', () => {
    expect(holderOf(pair({ held: true, holder_host: 'FLEET-1B' }))).toEqual({ side: 'backup', host: 'FLEET-1B', lastHost: null });
    expect(holderOf(pair({ held: true, holder_host: 'fleet-1a' })).side).toBe('main');
  });

  it('says nobody holds it, with who held it last', () => {
    expect(holderOf(pair({ held: false, holder_host: 'fleet-1a' }))).toEqual({ side: null, host: null, lastHost: 'fleet-1a' });
    expect(holderOf(pair({ held: false, holder_host: null })).lastHost).toBeNull();
  });

  it('shows a holder that is neither host rather than hiding it', () => {
    expect(holderOf(pair({ held: true, holder_host: 'stray' }))).toEqual({ side: 'other', host: 'stray', lastHost: null });
  });
});

describe('sameHost', () => {
  it('matches as the server does: trimmed and without case', () => {
    expect(sameHost('fleet-1a', ' FLEET-1A ')).toBe(true);
    expect(sameHost('fleet-1a', 'fleet-1b')).toBe(false);
    expect(sameHost('', '')).toBe(false);
  });
});

describe('standbyOf', () => {
  it('passes the three states and reads anything newer as unknown', () => {
    expect(standbyOf('synchronous')).toBe('synchronous');
    expect(standbyOf('behind')).toBe('behind');
    expect(standbyOf('catching_up')).toBe('unknown');
  });
});

describe('isDatabaseUrl and databaseBody', () => {
  it('takes an empty field or a postgres URL', () => {
    expect(isDatabaseUrl('')).toBe(true);
    expect(isDatabaseUrl(' postgres://u@h/db ')).toBe(true);
    expect(isDatabaseUrl('postgresql://u@h/db')).toBe(true);
    expect(isDatabaseUrl('mysql://u@h/db')).toBe(false);
  });

  it('sends only the hosts the edit changed, an emptied one as null', () => {
    const read = { main: 'postgres://fleet:***@h/db', backup: 'postgres://fleet:***@k/db' };
    const body = databaseBody({ main: ' postgres://fleet:new@h2/db ', backup: read.backup }, read);
    expect(body).toEqual({ main: { url: 'postgres://fleet:new@h2/db' } });
    expect('backup' in body).toBe(false);
    expect(databaseBody({ main: read.main, backup: '  ' }, read)).toEqual({ backup: null });
    // A field only padded with spaces is unchanged.
    expect(databaseBody({ main: ` ${read.main} `, backup: read.backup }, read)).toEqual({});
    // A host set where none was.
    expect(databaseBody({ main: '', backup: 'postgres://x@k/db' }, { main: '', backup: '' })).toEqual({
      backup: { url: 'postgres://x@k/db' },
    });
  });
});

describe('showsMask', () => {
  it('tells a masked password from one given, as the server does', () => {
    expect(showsMask('postgres://fleet:***@h/db')).toBe(true);
    expect(showsMask('postgres://h/db?user=fleet&password=***')).toBe(true);
    expect(showsMask('postgres://fleet:secret@h/db')).toBe(false);
    expect(showsMask('postgres://fleet@h/db')).toBe(false);
    expect(showsMask('')).toBe(false);
  });
});

describe('rebaseDraft', () => {
  it('moves an untouched field to the value read again and keeps an edited one', () => {
    const before = { main: 'postgres://fleet:***@h/db', backup: '' };
    const read = { main: 'postgres://fleet:***@h3/db', backup: 'postgres://fleet:***@k/db' };
    const edited = { main: 'postgres://fleet:***@h2/db', backup: '' };
    expect(rebaseDraft(edited, before, read)).toEqual({
      draft: { main: 'postgres://fleet:***@h2/db', backup: 'postgres://fleet:***@k/db' },
      base: read,
    });
    // The untouched backup then reads unchanged, so the next save does not put back the empty one.
    const { draft, base } = rebaseDraft(edited, before, read);
    expect('backup' in databaseBody(draft, base)).toBe(false);
  });
});
