import type { components } from '../../api/types';

type FleetPair = components['schemas']['FleetPair'];
type SetPairDatabases = components['schemas']['SetPairDatabases'];

/** One host of a pair. */
export type PairSide = 'main' | 'backup';

/** Where a pair's lease stands, as the screen names it. */
export interface PairHolder {
  /**
   * The side holding the lease; `other` = a host that is neither of the two, which the witness
   * should never grant and is shown by its name rather than hidden; `null` = nobody holds it.
   */
  side: PairSide | 'other' | null;
  /** The host holding it now. */
  host: string | null;
  /** When nobody holds it, the host that held it last. */
  lastHost: string | null;
}

/** Host names compare as the server compares them: trimmed and without case. */
const hostKey = (host: string) => host.trim().toLowerCase();

/** Which side holds the pair's lease. */
export function holderOf(pair: FleetPair): PairHolder {
  const host = pair.holder_host ?? null;
  if (!pair.held || host === null) return { side: null, host: null, lastHost: host };
  const side = hostKey(host) === hostKey(pair.main_host) ? 'main' : hostKey(host) === hostKey(pair.backup_host) ? 'backup' : 'other';
  return { side, host, lastHost: null };
}

/** Whether two host names would be the same host to the server; an empty one never is. */
export function sameHost(a: string, b: string): boolean {
  return !!a.trim() && !!b.trim() && hostKey(a) === hostKey(b);
}

/** The standby database states the screen words; anything newer reads as unknown. */
export function standbyOf(state: string): 'unknown' | 'synchronous' | 'behind' {
  return state === 'synchronous' || state === 'behind' ? state : 'unknown';
}

/** A database URL the server takes: empty (clears it) or a `postgres://` / `postgresql://` URL. */
export function isDatabaseUrl(value: string): boolean {
  const url = value.trim();
  return url === '' || url.startsWith('postgres://') || url.startsWith('postgresql://');
}

/**
 * The databases body. Both are sent, as the server clears an omitted host; an empty field clears
 * its host. A masked URL read back is sent as it is: the server keeps the stored password for it.
 */
export function databaseBody(draft: { main: string; backup: string }): SetPairDatabases {
  const one = (value: string) => (value.trim() ? { url: value.trim() } : null);
  return { main: one(draft.main), backup: one(draft.backup) };
}
