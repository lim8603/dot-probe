import type { SessionRequestInit } from '../../api/sessionFetch';
import type { FleetConfig, FleetConfigPart, FleetConfigUpdate, FleetEvent, TimelineList, TimelineRow, TimelineThroughput } from './fleetTypes';
import { fleetRequest } from './fleetRest';

/**
 * Operations panel day history, the server source of the event list. See ADR-056.
 *
 * Fleet writes every tick's events to a SQLite index (a second sink beside the mcap recording),
 * and these endpoints aggregate and page **today** (the server's local calendar day) or a window
 * up to now. They do not follow the rewind scrub range.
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
  init: SessionRequestInit = {},
): Promise<TimelineThroughput> {
  const query =
    scope.windowMinutes !== undefined
      ? `?window_minutes=${scope.windowMinutes}`
      : scope.day
        ? `?day=${encodeURIComponent(scope.day)}`
        : '';
  const response = await fleetRequest(`/timeline/throughput${query}`, token, init, base);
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
  const response = await fleetRequest(`/timeline/list${suffix}`, token, {}, base);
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
    end_reason: row.end_reason ?? null,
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
 * `GET /config/{part}`: one part of the fleet's settings, with the accepted ranges. Any signed-in
 * role reads it.
 *
 * @throws With the status on failure (503 from `retention` = the fleet records nothing); a refused
 *   connection has none.
 */
export async function getFleetConfig<P extends FleetConfigPart>(
  base: string,
  token: string,
  part: P,
): Promise<FleetConfig[P]> {
  const response = await fleetRequest(`/config/${part}`, token, {}, base);
  return (await response.json()) as FleetConfig[P];
}

/**
 * `PUT /config/{part}`: saves one part (Administrator and above). The fleet saves it to its database
 * and goes by it without a restart. Returns the updated part.
 *
 * @throws With the status code on failure (403 = not permitted, 400 = out of range, 503 = the fleet
 *   database is not reached, 500 = save failed).
 */
export async function putFleetConfig<P extends FleetConfigPart>(
  base: string,
  token: string,
  part: P,
  body: FleetConfigUpdate[P],
): Promise<FleetConfig[P]> {
  const response = await fleetRequest(`/config/${part}`, token, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  }, base);
  return (await response.json()) as FleetConfig[P];
}
