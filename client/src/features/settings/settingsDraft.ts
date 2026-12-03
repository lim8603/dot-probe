import type { components } from '../../api/types';
import { SETTING_KEYS } from './useSettings';

type HostClocks = components['schemas']['HostClocks'];
type HostClock = components['schemas']['HostClock'];

/** The settings screen's categories, in the order the left list shows them. */
export const SETTINGS_CATEGORIES = ['general', 'clock'] as const;
export type SettingsCategory = (typeof SETTINGS_CATEGORIES)[number];

/** `ntp`: the server's host follows the site NTP servers; `self`: its own clock is the reference. */
export type ClockSource = 'ntp' | 'self';

/** Limits the server checks on save (`entities::settings`). */
export const MAX_NTP_SERVERS = 8;
export const MAX_SERVER_NAME = 80;
export const MAX_TOLERANCE_MS = 3_600_000;

/** What the server applies when a clock row is missing. */
const DEFAULT_WARN_MS = 1_000;
const DEFAULT_ERROR_MS = 5_000;

export const PREFIX_KEYS = [
  SETTING_KEYS.batchPrefixRobot,
  SETTING_KEYS.batchPrefixEquipment,
  SETTING_KEYS.batchPrefixPayload,
] as const;

/**
 * Every value the screen edits, as typed. Both categories share one draft, so moving between them
 * keeps what was typed and one save sends whatever changed in either.
 */
export interface SettingsDraft {
  prefixes: Record<string, string>;
  serverName: string;
  /** Charger ratio in percent, as typed. */
  ratio: string;
  source: ClockSource;
  ntpServers: string[];
  warnMs: string;
  errorMs: string;
}

/** The server holds 0..=1 and the screen shows a percentage. */
export function ratioToDraft(value: unknown): string {
  return typeof value === 'number' ? String(Math.round(value * 100)) : '';
}

export function draftToRatio(draft: string): number | null {
  const percent = Number(draft.trim());
  if (draft.trim() === '' || !Number.isFinite(percent) || percent < 0 || percent > 100) return null;
  return percent / 100;
}

/** A tolerance as the server takes it: a whole number of milliseconds, 1 to an hour. */
export function toleranceOf(draft: string): number | null {
  const ms = Number(draft.trim());
  return draft.trim() !== '' && Number.isInteger(ms) && ms >= 1 && ms <= MAX_TOLERANCE_MS ? ms : null;
}

/**
 * The draft as saved. The clock values come from `GET /host-clocks` when it has answered: it fills
 * the server's defaults for rows never written, which `GET /settings` leaves out.
 */
export function draftOf(values: Record<string, unknown>, clocks: HostClocks | null): SettingsDraft {
  const text = (key: string) => (typeof values[key] === 'string' ? (values[key] as string) : '');
  const listed = values[SETTING_KEYS.clockNtpServers];
  const savedSource = clocks?.source ?? values[SETTING_KEYS.clockSource];
  return {
    prefixes: Object.fromEntries(PREFIX_KEYS.map((key) => [key, text(key)])),
    serverName: text(SETTING_KEYS.serverName),
    ratio: ratioToDraft(values[SETTING_KEYS.gateChargerRatio]),
    source: savedSource === 'ntp' ? 'ntp' : 'self',
    ntpServers:
      clocks?.ntp_servers ?? (Array.isArray(listed) ? listed.filter((s): s is string => typeof s === 'string') : []),
    warnMs: String(clocks?.warn_ms ?? values[SETTING_KEYS.clockWarnMs] ?? DEFAULT_WARN_MS),
    errorMs: String(clocks?.error_ms ?? values[SETTING_KEYS.clockErrorMs] ?? DEFAULT_ERROR_MS),
  };
}

const sameList = (a: readonly string[], b: readonly string[]) => a.length === b.length && a.every((s, i) => s === b[i]);

/**
 * The settings to write, in the order they are sent.
 *
 * They land one PUT at a time and a failed one stops the rest, so every prefix of the list must
 * leave settings the server can run on. Turning NTP on writes the servers before the source and
 * turning it off writes the source first, so `ntp` never names an empty or stale list.
 */
export function changesOf(draft: SettingsDraft, base: SettingsDraft): Array<{ key: string; value: unknown }> {
  const out: Array<{ key: string; value: unknown }> = [];
  for (const key of PREFIX_KEYS) {
    const typed = draft.prefixes[key] ?? '';
    if (typed !== (base.prefixes[key] ?? '')) out.push({ key, value: typed.trim() });
  }
  if (draft.serverName !== base.serverName) out.push({ key: SETTING_KEYS.serverName, value: draft.serverName.trim() });
  if (draft.ratio !== base.ratio) {
    const ratio = draftToRatio(draft.ratio);
    if (ratio !== null) out.push({ key: SETTING_KEYS.gateChargerRatio, value: ratio });
  }
  const list = sameList(draft.ntpServers, base.ntpServers)
    ? []
    : [{ key: SETTING_KEYS.clockNtpServers, value: draft.ntpServers }];
  const source = draft.source === base.source ? [] : [{ key: SETTING_KEYS.clockSource, value: draft.source }];
  out.push(...(draft.source === 'ntp' ? [...list, ...source] : [...source, ...list]));
  const warn = toleranceOf(draft.warnMs);
  const error = toleranceOf(draft.errorMs);
  const warnWrite = draft.warnMs !== base.warnMs && warn !== null ? [{ key: SETTING_KEYS.clockWarnMs, value: warn }] : [];
  const errorWrite =
    draft.errorMs !== base.errorMs && error !== null ? [{ key: SETTING_KEYS.clockErrorMs, value: error }] : [];
  // The warning goes first unless it would reach the error still stored; then the error moves up first.
  const storedError = toleranceOf(base.errorMs);
  const errorFirst = warn !== null && storedError !== null && warn >= storedError;
  out.push(...(errorFirst ? [...errorWrite, ...warnWrite] : [...warnWrite, ...errorWrite]));
  return out;
}

/**
 * The base once one write of `changesOf` went through: that setting takes the draft's value and the
 * rest stay. A save cut halfway leaves its earlier writes on the server, so the next save must
 * start from them; a field turned back to its old value is then a change to write again.
 */
export function withSaved(base: SettingsDraft, draft: SettingsDraft, key: string): SettingsDraft {
  if ((PREFIX_KEYS as readonly string[]).includes(key)) {
    return { ...base, prefixes: { ...base.prefixes, [key]: draft.prefixes[key] ?? '' } };
  }
  switch (key) {
    case SETTING_KEYS.serverName:
      return { ...base, serverName: draft.serverName };
    case SETTING_KEYS.gateChargerRatio:
      return { ...base, ratio: draft.ratio };
    case SETTING_KEYS.clockNtpServers:
      return { ...base, ntpServers: draft.ntpServers };
    case SETTING_KEYS.clockSource:
      return { ...base, source: draft.source };
    case SETTING_KEYS.clockWarnMs:
      return { ...base, warnMs: draft.warnMs };
    case SETTING_KEYS.clockErrorMs:
      return { ...base, errorMs: draft.errorMs };
    default:
      return base;
  }
}

/** Why save is held, named by the category the field sits in so a person on the other one finds it. */
export interface SaveBlocker {
  category: SettingsCategory;
  reason: 'prefixEmpty' | 'serverNameEmpty' | 'serverNameLong' | 'ratio' | 'ntpEmpty' | 'tolerance' | 'toleranceOrder';
}

/**
 * What holds the save. A value the person did not touch never blocks it, so a row the server has
 * never stored (an empty server name) does not lock the other categories.
 */
export function blockersOf(draft: SettingsDraft, base: SettingsDraft): SaveBlocker[] {
  const out: SaveBlocker[] = [];
  if (PREFIX_KEYS.some((key) => !(draft.prefixes[key] ?? '').trim())) out.push({ category: 'general', reason: 'prefixEmpty' });
  if (draft.serverName !== base.serverName) {
    if (!draft.serverName.trim()) out.push({ category: 'general', reason: 'serverNameEmpty' });
    else if (draft.serverName.trim().length > MAX_SERVER_NAME) out.push({ category: 'general', reason: 'serverNameLong' });
  }
  if (draft.ratio !== base.ratio && draftToRatio(draft.ratio) === null) out.push({ category: 'general', reason: 'ratio' });
  const sourceTouched = draft.source !== base.source || !sameList(draft.ntpServers, base.ntpServers);
  // The server takes an empty list with `ntp`, which leaves the host with no outside reference.
  if (sourceTouched && draft.source === 'ntp' && draft.ntpServers.length === 0) {
    out.push({ category: 'clock', reason: 'ntpEmpty' });
  }
  if (draft.warnMs !== base.warnMs || draft.errorMs !== base.errorMs) {
    const warn = toleranceOf(draft.warnMs);
    const error = toleranceOf(draft.errorMs);
    if (warn === null || error === null) out.push({ category: 'clock', reason: 'tolerance' });
    else if (warn >= error) out.push({ category: 'clock', reason: 'toleranceOrder' });
  }
  return out;
}

/** Why a typed NTP server was not added; the list as it would be otherwise. */
export type NtpAdd = { list: string[] } | { refused: 'empty' | 'space' | 'duplicate' | 'full' };

/** Adds one NTP server as typed, by the rules the server checks on save. */
export function addNtpServer(list: readonly string[], raw: string): NtpAdd {
  const server = raw.trim();
  if (!server) return { refused: 'empty' };
  if (/\s/.test(server)) return { refused: 'space' };
  if (list.includes(server)) return { refused: 'duplicate' };
  if (list.length >= MAX_NTP_SERVERS) return { refused: 'full' };
  return { list: [...list, server] };
}

/**
 * The count on the clock category: hosts at warning or error, and the worse of the two present.
 *
 * A stale host counts as a warning whatever its last level: it has stopped answering, and its last
 * "ok" would otherwise read as fine while nothing is measured. Its last "error" is not current
 * either, so only a fresh error makes the badge an error.
 */
export function clockBadge(hosts: readonly HostClock[]): { count: number; worst: 'error' | 'warn' | null } {
  const off = hosts.filter((h) => h.stale || h.level === 'error' || h.level === 'warn');
  const worst = off.some((h) => !h.stale && h.level === 'error') ? 'error' : off.length > 0 ? 'warn' : null;
  return { count: off.length, worst };
}

/** The server's codes for a host that has no time role or failed a sync (ADR-080). */
export const TIME_FAULT_CODES = [
  'server_host_unknown',
  'server_host_loopback',
  'agent_unreachable',
  'agent_owned_elsewhere',
  'agent_call_failed',
  'agent_refused',
] as const;
export type TimeFaultCode = (typeof TIME_FAULT_CODES)[number];

/** A code the screen words; an unknown or missing one falls back to the server's own words. */
export function timeFaultCode(code: string | null | undefined): TimeFaultCode | null {
  return TIME_FAULT_CODES.find((known) => known === code) ?? null;
}

/** A clock offset with its sign always shown (host ahead = +), whole milliseconds. */
export function formatOffset(ms: number): string {
  const whole = Math.round(ms);
  const sign = whole > 0 ? '+' : whole < 0 ? '−' : '±';
  return `${sign}${Math.abs(whole).toLocaleString('en-US')} ms`;
}

/** Sync results with the failures first, as those are what a person reads the list for. */
export function failuresFirst<T extends { ok: boolean; host_name: string }>(results: readonly T[]): T[] {
  return [...results].sort((a, b) => Number(a.ok) - Number(b.ok) || a.host_name.localeCompare(b.host_name));
}
