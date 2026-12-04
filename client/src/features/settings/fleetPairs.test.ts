import { describe, expect, it } from 'vitest';
import type { components } from '../../api/types';
import { databaseBody, holderOf, isDatabaseUrl, sameHost, standbyOf } from './fleetPairs';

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

  it('sends both hosts, an empty one cleared and a masked one as read', () => {
    expect(databaseBody({ main: ' postgres://fleet:***@h/db ', backup: '  ' })).toEqual({
      main: { url: 'postgres://fleet:***@h/db' },
      backup: null,
    });
  });
});
