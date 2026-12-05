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

/** Both hosts' database URLs as the edit holds them; empty = none. */
export interface PairDatabases {
  main: string;
  backup: string;
}

/**
 * The databases body: only the hosts whose field differs from `read`, the values the edit started
 * from. The server keeps a host left out, so a save does not put back what another has set since
 * the pair was read. An emptied field is `null`, which clears its host. A masked URL is sent as it
 * is: the server keeps the stored password when the URL is the stored one masked, and refuses it
 * (422) otherwise.
 */
export function databaseBody(draft: PairDatabases, read: PairDatabases): SetPairDatabases {
  const body: SetPairDatabases = {};
  for (const side of ['main', 'backup'] as const) {
    const value = draft[side].trim();
    if (value !== read[side].trim()) body[side] = value ? { url: value } : null;
  }
  return body;
}

/**
 * Whether a URL shows a password the way the server masks one when it reads a pair back
 * (`user:***@` or `password=***`): sent unchanged, the server keeps the stored password.
 */
export function showsMask(url: string): boolean {
  const q = url.indexOf('?');
  const beforeQuery = q < 0 ? url : url.slice(0, q);
  const query = q < 0 ? '' : url.slice(q + 1);
  const at = beforeQuery.lastIndexOf('@');
  if (at >= 0 && beforeQuery.slice(0, at).endsWith(':***')) return true;
  return query.split('&').some((part) => {
    const eq = part.indexOf('=');
    return eq >= 0 && part.slice(0, eq).toLowerCase() === 'password' && part.slice(eq + 1) === '***';
  });
}

/**
 * The edit after the pair was read again mid-edit: a field the person left as it was moves to the
 * value read now, and an edited one keeps what they typed. Both are then compared with what was
 * read now, so the next save sends the edits and none of the old values.
 */
export function rebaseDraft(
  draft: PairDatabases,
  before: PairDatabases,
  read: PairDatabases,
): { draft: PairDatabases; base: PairDatabases } {
  const keep = (side: PairSide) => (draft[side].trim() === before[side].trim() ? read[side] : draft[side]);
  return { draft: { main: keep('main'), backup: keep('backup') }, base: read };
}
