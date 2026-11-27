import { fetchWithSession } from '../../api/sessionFetch';
import type { CommsSettings, CommsUpdate, DriveStallSettings, DriveStallSettingsUpdate, FleetEvent, LayoutRolloutSettings, LayoutRolloutSettingsUpdate, RetentionSettings, RetentionUpdate, SwUpdateSettings, SwUpdateSettingsUpdate, TimelineList, TimelineRow, TimelineSummary, TimelineThroughput } from './fleetTypes';

/**
 * Operations panel day history, the server source of the critical/warning/info counts and the
 * event list. See ADR-056.
 *
 * Fleet writes every tick's events to a SQLite index (a second sink beside the mcap recording),
 * and these endpoints aggregate and page **today** (the server's local calendar day). The window
 * is time-based, so counts reset at midnight rather than accumulating over the session, and they
 * do not follow the rewind scrub range.
 */

/**
 * Derives the Fleet HTTP base from the WS URL (`ws://host/ws` becomes `http://host`).
 *
 * `/rewind` and `/timeline` are sibling surfaces on the same server, so no extra setting is needed.
 */
export function timelineBaseFrom(wsUrl: string): string {
  return wsUrl.replace(/^ws(s?):\/\//, 'http$1://').replace(/\/ws$/, '');
}

/**
 * `GET /timeline/summary`: counts per category and grade for today (or `day=YYYY-MM-DD`).
 *
 * @throws On a non-2xx status (503 = indexing not configured; the caller picks a fallback).
 */
export async function fetchTimelineSummary(
  base: string,
  token: string,
  day?: string,
): Promise<TimelineSummary> {
  const query = day ? `?day=${encodeURIComponent(day)}` : '';
  const response = await fetchWithSession(`${base}/timeline/summary${query}`, token);
  if (!response.ok) {
    throw new Error(`timeline:${response.status}`);
  }
  return (await response.json()) as TimelineSummary;
}

/**
 * `GET /timeline/throughput`: orders received and orders, missions and tasks completed, over today
 * (or `day`), or over the last `windowMinutes` up to now.
 *
 * A time-window KPI aggregated by the server, unlike per-frame values, so it is live-only and does
 * not follow the rewind scrub.
 *
 * @throws On a non-2xx status (503 = indexing not configured; the caller picks a fallback).
 */
export async function fetchTimelineThroughput(
  base: string,
  token: string,
  scope: { day?: string; windowMinutes?: number } = {},
): Promise<TimelineThroughput> {
  const query =
    scope.windowMinutes !== undefined
      ? `?window_minutes=${scope.windowMinutes}`
      : scope.day
        ? `?day=${encodeURIComponent(scope.day)}`
        : '';
  const response = await fetchWithSession(`${base}/timeline/throughput${query}`, token);
  if (!response.ok) {
    throw new Error(`timeline:${response.status}`);
  }
  return (await response.json()) as TimelineThroughput;
}

/**
 * `GET /timeline/list`: one page of today's events, newest first, plus the next cursor for
 * "show more".
 *
 * @throws On a non-2xx status.
 */
export async function fetchTimelineList(
  base: string,
  token: string,
  opts: { day?: string; cursor?: number; limit?: number } = {},
): Promise<TimelineList> {
  const params = new URLSearchParams();
  if (opts.day) params.set('day', opts.day);
  if (opts.cursor != null) params.set('cursor', String(opts.cursor));
  if (opts.limit != null) params.set('limit', String(opts.limit));
  const suffix = params.toString() ? `?${params}` : '';
  const response = await fetchWithSession(`${base}/timeline/list${suffix}`, token);
  if (!response.ok) {
    throw new Error(`timeline:${response.status}`);
  }
  return (await response.json()) as TimelineList;
}

/**
 * Maps a server list row (`TimelineRow`) to the `FleetEvent` the panel renders, so events pulled
 * by "show more" merge with the live `timeline` in one shape.
 *
 * `sim_ms` is the sort key, which is only meaningful within one run (rows from before a server
 * restart do not order correctly against it). The row keeps its own `wall_ms` for display, since a
 * row from an earlier run cannot be placed on the clock from sim time. List only; markers and
 * replay do not use it.
 */
export function opsRowToEvent(row: TimelineRow): FleetEvent {
  return {
    sim_time_ms: row.sim_ms,
    wall_ms: row.wall_ms,
    kind: row.kind,
    category: row.category as FleetEvent['category'],
    robot_id: row.robot_id,
    mission_id: null,
    order_id: null,
    severity: row.grade,
    detail: row.detail,
    code: row.code ?? null,
    params: row.params ?? null,
  } as FleetEvent;
}

/**
 * The wall clock (epoch ms) an event carries, else null: a list row's recorded one, or for a live
 * event the wall clock of the frame it came in. Sim time restarts with each fleet run, so only this
 * places an earlier run's event on the clock.
 */
export function recordedWallMs(event: FleetEvent): number | null {
  const wall = (event as { wall_ms?: unknown }).wall_ms;
  return typeof wall === 'number' && wall > 0 ? wall : null;
}

/**
 * Stamps a frame's wall clock (epoch ms) on the events it carried that hold none, so an event read
 * from a recording orders and shows by when it happened just as a live one does. A frame without a
 * wall clock (absent or not positive) returns its events untouched, left on sim time.
 */
export function placedOnFrameWall(events: readonly FleetEvent[], frameWallMs: unknown): FleetEvent[] {
  if (typeof frameWallMs !== 'number' || frameWallMs <= 0) return [...events];
  return events.map((e) => (recordedWallMs(e) === null ? ({ ...e, wall_ms: frameWallMs } as FleetEvent) : e));
}

/**
 * Orders events newest first on the wall clock, so a list holding an earlier run's rows keeps this
 * run's events on top: sim time restarts with each fleet run, and an earlier run that went on for
 * hours would otherwise sort above everything since.
 *
 * A row pulled from the list places itself by its recorded `wall_ms`, and a live event by the
 * `wall_ms` its frame stamped on arrival. A live event from a frame without a wall clock falls back
 * to `wallOffsetMs`, the latest frame's wall clock minus its sim time (exact at 1x within one run).
 * When some event cannot be placed, sim time orders them all, which holds within one run.
 */
export function newestFirst(events: readonly FleetEvent[], wallOffsetMs: number | null): FleetEvent[] {
  const keyed = events.map((event) => ({
    event,
    at: recordedWallMs(event) ?? (wallOffsetMs === null ? null : event.sim_time_ms + wallOffsetMs),
  }));
  if (keyed.some((k) => k.at === null)) return [...events].sort((a, b) => b.sim_time_ms - a.sim_time_ms);
  return keyed.sort((a, b) => (b.at ?? 0) - (a.at ?? 0)).map((k) => k.event);
}

/**
 * `GET /config/retention`: both retention windows (history days, recording hours) and their
 * read-only bounds. See ADR-056.
 *
 * @throws On a non-2xx status (503 = recording not configured; the caller closes the dialog).
 */
export async function getRetention(base: string, token: string): Promise<RetentionSettings> {
  const response = await fetchWithSession(`${base}/config/retention`, token);
  if (!response.ok) {
    throw new Error(`retention:${response.status}`);
  }
  return (await response.json()) as RetentionSettings;
}

/**
 * `PUT /config/retention`: saves both retention values (Administrator and above); applied and
 * persisted immediately without a restart. Returns the updated settings.
 *
 * @throws With the status code on failure (403 = not permitted, 400 = below 1,
 *   503 = recording not configured, 500 = save failed).
 */
export async function putRetention(
  base: string,
  token: string,
  body: RetentionUpdate,
): Promise<RetentionSettings> {
  const response = await fetchWithSession(`${base}/config/retention`, token, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    throw new Error(`retention:${response.status}`);
  }
  return (await response.json()) as RetentionSettings;
}

/**
 * `GET /config/comms`: how long a robot may stay silent before it reads as offline, with the
 * accepted range.
 *
 * @throws On a non-2xx status.
 */
export async function getComms(base: string, token: string): Promise<CommsSettings> {
  const response = await fetchWithSession(`${base}/config/comms`, token);
  if (!response.ok) {
    throw new Error(`comms:${response.status}`);
  }
  return (await response.json()) as CommsSettings;
}

/**
 * `PUT /config/comms`: saves the offline threshold (Administrator and above). The fleet saves it
 * to its database first, then applies it without a restart. Returns the updated settings.
 *
 * @throws With the status code on failure (403 = not permitted, 400 = out of range,
 *   503 = the fleet database is not reached, 500 = save failed).
 */
export async function putComms(base: string, token: string, body: CommsUpdate): Promise<CommsSettings> {
  const response = await fetchWithSession(`${base}/config/comms`, token, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    throw new Error(`comms:${response.status}`);
  }
  return (await response.json()) as CommsSettings;
}

/**
 * `GET /config/sw-update`: how long a robot held for a software update may wait for an outcome,
 * with the accepted range. Any signed-in role reads it.
 *
 * @throws With the status code on failure (`sw-update:401`); a refused connection has none.
 */
export async function getSwUpdate(base: string, token: string): Promise<SwUpdateSettings> {
  const response = await fetchWithSession(`${base}/config/sw-update`, token);
  if (!response.ok) {
    throw new Error(`sw-update:${response.status}`);
  }
  return (await response.json()) as SwUpdateSettings;
}

/**
 * `PUT /config/sw-update`: saves the limit (Administrator and above). The fleet saves it to its
 * database first, then judges by it from the next tick. Returns the updated settings.
 *
 * @throws With the status code on failure (403 = not permitted, 400 = out of range,
 *   503 = the fleet database is not reached).
 */
export async function putSwUpdate(
  base: string,
  token: string,
  body: SwUpdateSettingsUpdate,
): Promise<SwUpdateSettings> {
  const response = await fetchWithSession(`${base}/config/sw-update`, token, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    throw new Error(`sw-update:${response.status}`);
  }
  return (await response.json()) as SwUpdateSettings;
}

/**
 * `GET /config/drive-stall`: how long a robot holding a move may make no progress before the fleet
 * raises an alarm, with the accepted range. Any signed-in role reads it.
 *
 * @throws With the status code on failure (`drive-stall:401`); a refused connection has none.
 */
export async function getDriveStall(base: string, token: string): Promise<DriveStallSettings> {
  const response = await fetchWithSession(`${base}/config/drive-stall`, token);
  if (!response.ok) {
    throw new Error(`drive-stall:${response.status}`);
  }
  return (await response.json()) as DriveStallSettings;
}

/**
 * `PUT /config/drive-stall`: saves the limit (Administrator and above). The fleet saves it to its
 * database first, then judges by it from the next tick. Returns the updated settings.
 *
 * @throws With the status code on failure (403 = not permitted, 400 = out of range,
 *   503 = the fleet database is not reached).
 */
export async function putDriveStall(
  base: string,
  token: string,
  body: DriveStallSettingsUpdate,
): Promise<DriveStallSettings> {
  const response = await fetchWithSession(`${base}/config/drive-stall`, token, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    throw new Error(`drive-stall:${response.status}`);
  }
  return (await response.json()) as DriveStallSettings;
}

/**
 * `GET /config/layout-rollout`: how the robots fetch a reserved world's layout (how long a swap waits
 * for them, how many fetch at once), with the accepted ranges. Any signed-in role reads it.
 *
 * @throws With the status code on failure (`layout-rollout:404` from a fleet older than the
 *   setting); a refused connection has none.
 */
export async function getLayoutRollout(base: string, token: string): Promise<LayoutRolloutSettings> {
  const response = await fetchWithSession(`${base}/config/layout-rollout`, token);
  if (!response.ok) {
    throw new Error(`layout-rollout:${response.status}`);
  }
  return (await response.json()) as LayoutRolloutSettings;
}

/**
 * `PUT /config/layout-rollout`: saves both values together (Administrator and above); the next
 * reserved world fetches by them. Returns the updated settings.
 *
 * @throws With the status code on failure (403 = not permitted, 400 = out of range,
 *   503 = the fleet database is not reached).
 */
export async function putLayoutRollout(
  base: string,
  token: string,
  body: LayoutRolloutSettingsUpdate,
): Promise<LayoutRolloutSettings> {
  const response = await fetchWithSession(`${base}/config/layout-rollout`, token, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!response.ok) {
    throw new Error(`layout-rollout:${response.status}`);
  }
  return (await response.json()) as LayoutRolloutSettings;
}

/** Today's alarm counts folded into critical, warning and info, as the chips show them. */
export interface OpsSeverityCounts {
  critical: number;
  warning: number;
  info: number;
}

/**
 * Folds `/timeline/summary` (category, grade) buckets into critical, warning and info.
 *
 * Only the `Alarm` lane counts, and the rule must stay identical to `severityOf`:
 * `Emergency` / `Critical` = critical, `Warning` = warning, anything else (including `Danger`,
 * `Caution` and no grade) = info. The server leaves `AlarmCleared` out of the buckets, matching
 * `isRaisedAlarm`.
 */
export function foldSeverityCounts(summary: TimelineSummary): OpsSeverityCounts {
  const counts: OpsSeverityCounts = { critical: 0, warning: 0, info: 0 };
  for (const bucket of summary.counts) {
    if (bucket.category !== 'Alarm') continue;
    const grade = (bucket.grade ?? '').toLowerCase();
    if (grade === 'danger' || grade === 'emergency' || grade === 'critical') counts.critical += bucket.count;
    else if (grade === 'warning') counts.warning += bucket.count;
    else counts.info += bucket.count;
  }
  return counts;
}
