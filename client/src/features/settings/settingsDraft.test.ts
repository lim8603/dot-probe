import { describe, expect, it } from 'vitest';

import type { components } from '../../api/types';
import {
  addNtpServer,
  blockersOf,
  changesOf,
  clockBadge,
  draftOf,
  failuresFirst,
  formatOffset,
  timeFaultCode,
  toleranceOf,
} from './settingsDraft';

type HostClock = components['schemas']['HostClock'];

const values = {
  'batch.default_prefix.robot': 'RBT-',
  'batch.default_prefix.equipment': 'EQ-',
  'batch.default_prefix.payload': 'PL-',
  'gate.charger_ratio': 0.3,
  'auth.max_failed_logins': 5,
  'auth.lock_duration_secs': 900,
  'auth.access_ttl_secs': 1000,
  'auth.refresh_ttl_secs': 604_800,
};
const ranges = {
  'auth.max_failed_logins': { min: 3, max: 20, default: 5 },
  'auth.lock_duration_secs': { min: 60, max: 86_400, default: 900 },
  'auth.access_ttl_secs': { min: 300, max: 3600, default: 900 },
  'auth.refresh_ttl_secs': { min: 7200, max: 2_592_000, default: 604_800 },
};
const clocks = { source: 'ntp', ntp_servers: ['10.0.0.1'], warn_ms: 1000, error_ms: 5000, stale_after_ms: 180_000, hosts: [] };

describe('settings draft', () => {
  it('reads the clock values from the host clocks answer, which fills the server defaults', () => {
    const draft = draftOf(values, clocks);
    expect(draft).toMatchObject({ ratio: '30', source: 'ntp', ntpServers: ['10.0.0.1'], warnMs: '1000', errorMs: '5000', serverName: '' });
    expect(draftOf(values, null)).toMatchObject({ source: 'self', ntpServers: [], warnMs: '1000', errorMs: '5000' });
  });

  it('sends only what changed, the NTP servers before the source and tolerances as numbers', () => {
    const base = draftOf(values, { ...clocks, source: 'self', ntp_servers: [] });
    const draft = { ...base, source: 'ntp' as const, ntpServers: ['10.0.0.9'], warnMs: '500', serverName: ' sol-01 ' };
    expect(changesOf(draft, base)).toEqual([
      { key: 'server.name', value: 'sol-01' },
      { key: 'clock.ntp_servers', value: ['10.0.0.9'] },
      { key: 'clock.source', value: 'ntp' },
      { key: 'clock.warn_ms', value: 500 },
    ]);
    expect(changesOf(base, base)).toEqual([]);
  });

  /** Writes land one by one; a later one failing must not leave `ntp` naming no server. */
  it('turning NTP off writes the source before the list', () => {
    const base = draftOf(values, clocks);
    const draft = { ...base, source: 'self' as const, ntpServers: [] };
    expect(changesOf(draft, base).map((c) => c.key)).toEqual(['clock.source', 'clock.ntp_servers']);
  });

  /** After every single write the stored warning stays under the stored error. */
  it('orders the tolerance writes so warning stays under error at each step', () => {
    const base = draftOf(values, clocks);
    // Raised past the old error: the error goes first, (1000, 10000) then (6000, 10000).
    expect(changesOf({ ...base, warnMs: '6000', errorMs: '10000' }, base)).toEqual([
      { key: 'clock.error_ms', value: 10000 },
      { key: 'clock.warn_ms', value: 6000 },
    ]);
    // Lowered under the old warning: the warning goes first, (500, 5000) then (500, 800).
    expect(changesOf({ ...base, warnMs: '500', errorMs: '800' }, base)).toEqual([
      { key: 'clock.warn_ms', value: 500 },
      { key: 'clock.error_ms', value: 800 },
    ]);
  });

  it('holds the save for a touched value the server would refuse, naming the category it sits in', () => {
    const base = draftOf(values, clocks);
    // A server name never stored does not lock the save while it is left alone.
    expect(blockersOf(base, base)).toEqual([]);
    expect(blockersOf({ ...base, serverName: '   ' }, base)).toEqual([{ category: 'general', reason: 'serverNameEmpty' }]);
    expect(blockersOf({ ...base, serverName: 'n'.repeat(81) }, base)).toEqual([{ category: 'general', reason: 'serverNameLong' }]);
    expect(blockersOf({ ...base, ntpServers: [] }, base)).toEqual([{ category: 'clock', reason: 'ntpEmpty' }]);
    expect(blockersOf({ ...base, warnMs: '1.5' }, base)).toEqual([{ category: 'clock', reason: 'tolerance' }]);
    expect(blockersOf({ ...base, warnMs: '6000' }, base)).toEqual([{ category: 'clock', reason: 'toleranceOrder' }]);
    expect(blockersOf({ ...base, prefixes: { ...base.prefixes, 'batch.default_prefix.robot': ' ' } }, base)).toEqual([
      { category: 'general', reason: 'prefixEmpty' },
    ]);
  });

  it('shows the sign-in times in minutes and hours and sends them in seconds, each alone', () => {
    const base = draftOf(values, clocks);
    expect(Object.values(base.login)).toEqual(['5', '15', '16.67', '168']);
    const typed = { 'auth.max_failed_logins': '3', 'auth.lock_duration_secs': '30', 'auth.access_ttl_secs': '10', 'auth.refresh_ttl_secs': '24' };
    const sent = { 'auth.max_failed_logins': 3, 'auth.lock_duration_secs': 1800, 'auth.access_ttl_secs': 600, 'auth.refresh_ttl_secs': 86_400 };
    for (const [key, text] of Object.entries(typed)) {
      const draft = { ...base, login: { ...base.login, [key]: text } };
      expect(blockersOf(draft, base, ranges), key).toEqual([]);
      expect(changesOf(draft, base)).toEqual([{ key, value: sent[key as keyof typeof sent] }]);
    }
  });

  /** The host may hold a time that is no whole number of minutes; left alone it locks nothing. */
  it('holds the save for a sign-in setting typed outside its range, not for one the host set', () => {
    const base = draftOf(values, clocks);
    expect(blockersOf(base, base, ranges)).toEqual([]);
    const held = [{ category: 'login', reason: 'login' }];
    for (const [key, bad] of [
      ['auth.max_failed_logins', '2'],
      ['auth.lock_duration_secs', '1441'],
      ['auth.access_ttl_secs', '7.5'],
      ['auth.refresh_ttl_secs', ''],
    ]) {
      expect(blockersOf({ ...base, login: { ...base.login, [key]: bad } }, base, ranges), key).toEqual(held);
    }
  });

  it('takes a tolerance as a whole number of milliseconds up to an hour', () => {
    expect(toleranceOf('1000')).toBe(1000);
    expect(toleranceOf('3600000')).toBe(3600000);
    for (const bad of ['', '0', '-1', '1.5', '3600001', 'x']) expect(toleranceOf(bad)).toBeNull();
  });
});

describe('addNtpServer', () => {
  it('adds a trimmed server once, without spaces, up to eight', () => {
    expect(addNtpServer(['a'], ' b ')).toEqual({ list: ['a', 'b'] });
    expect(addNtpServer(['a'], ' ')).toEqual({ refused: 'empty' });
    expect(addNtpServer(['a'], 'b c')).toEqual({ refused: 'space' });
    expect(addNtpServer(['a'], 'a')).toEqual({ refused: 'duplicate' });
    expect(addNtpServer(['1', '2', '3', '4', '5', '6', '7', '8'], '9')).toEqual({ refused: 'full' });
  });
});

describe('clockBadge', () => {
  const host = (level: string, stale = false) => ({ level, stale }) as HostClock;
  it('counts hosts at warning or error and names the worse one present', () => {
    expect(clockBadge([host('ok'), host('warn')])).toEqual({ count: 1, worst: 'warn' });
    expect(clockBadge([host('warn'), host('error'), host('ok')])).toEqual({ count: 2, worst: 'error' });
    expect(clockBadge([host('ok')])).toEqual({ count: 0, worst: null });
  });

  /** A host that stopped answering keeps its last level; a stalled "ok" must not read as fine. */
  it('counts a stale host as a warning whatever its last level', () => {
    expect(clockBadge([host('ok', true)])).toEqual({ count: 1, worst: 'warn' });
    expect(clockBadge([host('error', true), host('ok')])).toEqual({ count: 1, worst: 'warn' });
    expect(clockBadge([host('error', true), host('error')])).toEqual({ count: 2, worst: 'error' });
  });
});

describe('time fault codes and sync results', () => {
  it('words only the codes it knows; anything else falls back to the server words', () => {
    expect(timeFaultCode('agent_unreachable')).toBe('agent_unreachable');
    expect(timeFaultCode('something_new')).toBeNull();
    expect(timeFaultCode(null)).toBeNull();
  });

  it('lists failures first, then by host name', () => {
    const r = (host_name: string, ok: boolean) => ({ host_name, ok });
    expect(failuresFirst([r('b', true), r('c', false), r('a', true), r('a', false)])).toEqual([
      r('a', false),
      r('c', false),
      r('a', true),
      r('b', true),
    ]);
  });
});

describe('formatOffset', () => {
  it('always shows the sign, ahead as plus, in whole milliseconds', () => {
    expect(formatOffset(12.4)).toBe('+12 ms');
    expect(formatOffset(-1500)).toBe('−1,500 ms');
    expect(formatOffset(0.2)).toBe('±0 ms');
  });
});
