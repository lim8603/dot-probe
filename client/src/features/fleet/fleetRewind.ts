import type { SessionRequestInit } from '../../api/sessionFetch';
import { color } from '../../theme/tokens';
import type { components } from '../../api/generatedFleet';
import { formatDate } from '../../lib/dateFormat';
import { opsRowToEvent, placedOnFrameWall } from './fleetOpsHistory';
import { FleetRequestError, fleetRequest } from './fleetRest';
import {
  REWIND_FRAME_KIND,
  parseFleetUpdate,
  type FleetEvent,
  type FleetUpdate,
  type RewindEntry,
  type RewindManifest,
} from './fleetTypes';
import { markLevel, type MarkBucket } from './fleetRewindMarks';
import type { RewindError } from './fleetSlice';

type RewindMarks = components['schemas']['RewindMarks'];

/**
 * Live Rewind player queries. See ADR-042.
 *
 * Rewind is a player, not a download: entering it needs only `GET /rewind/manifest` (the shape of
 * the recording, a few KB), and frames arrive as a window around the playhead from
 * `GET /rewind/window`. Seeking, chunk decompression and joining the live tail are the server's job.
 *
 * A window carries two entry kinds: `Frame` (the full `FleetUpdate` of that moment) and domain
 * events (the server's internal `ProbeEvent` JSON). **The client consumes frames only**: a frame's
 * `events` are already in the screen vocabulary (wire `FleetEvent`), so taking timeline markers
 * from frames avoids a second contract.
 */

/** Rewind accent (token `fill-warning`), exported as a raw value for canvas and shadow strings. */
export const REWIND_ACCENT = color['fill-warning'].light;

/**
 * Epoch ms to the operator's local `HH:MM:SS`. "When did this actually happen" is a wall-clock
 * question, not a sim-clock one.
 */
export function localClock(epochMs: number): string {
  const date = new Date(epochMs);
  return [date.getHours(), date.getMinutes(), date.getSeconds()]
    .map((n) => String(n).padStart(2, '0'))
    .join(':');
}

/** Epoch ms to local `HH:MM`, for the track end labels (no seconds). */
export function localShort(epochMs: number): string {
  const date = new Date(epochMs);
  return `${String(date.getHours()).padStart(2, '0')}:${String(date.getMinutes()).padStart(2, '0')}`;
}

/**
 * Epoch ms to local `HH:MM:SS` (`HH:MM` when `short`), led by its `MM-DD` when it is not on the
 * same local date as `nowMs`. A rewind track as long as a day's retention starts on another day at
 * the same clock time, so a clock alone would read as today.
 */
export function localClockFrom(epochMs: number, nowMs: number, short = false): string {
  const clock = short ? localShort(epochMs) : localClock(epochMs);
  const sameDay = new Date(epochMs).toDateString() === new Date(nowMs).toDateString();
  return sameDay ? clock : `${formatDate(epochMs).slice(5)} ${clock}`;
}

/** One frame of a rewind window: the sort key and the screen state of that moment. */
export interface RewindFrame {
  /** Frame sim time in ms; the stream sort key. */
  t: number;
  /** Where the frame sits on the wall-clock track: its recorded wall clock, epoch ms. */
  wall: number;
  /** The same frame the fanout broadcast at that moment. */
  update: FleetUpdate;
}

/**
 * Derives the rewind REST URL from the WS URL (`ws://host/ws` becomes `http://host/rewind`).
 *
 * It is another surface of the same server, so no extra setting is needed.
 */
export function rewindUrlFrom(wsUrl: string): string {
  return wsUrl.replace(/^ws(s?):\/\//, 'http$1://').replace(/\/ws$/, '/rewind');
}

/** A `GET /rewind/window` response parsed into frames and events. */
export interface RewindWindow {
  /** Frames, oldest first. */
  frames: RewindFrame[];
  /** Events carried by the frames, oldest first; the source of timeline markers. */
  events: FleetEvent[];
  /** Whether the server's byte budget cut the window short; the next request continues it. */
  truncated: boolean;
}

/**
 * Builds a window from the parseable `Frame` entries of a response.
 *
 * Both arrays are frozen. The store deep-freezes what a reducer is given unless it is frozen
 * already, and a window of a large fleet holds millions of values: walking them stops the screen
 * for longer than parsing the response does. Nothing writes to a window once it is built.
 */
export function windowFromEntries(entries: RewindEntry[], truncated = false): RewindWindow {
  const frames: RewindFrame[] = [];
  const events: FleetEvent[] = [];
  for (const entry of entries) {
    if (entry.kind !== REWIND_FRAME_KIND) continue;
    let parsed: unknown;
    try {
      parsed = JSON.parse(entry.payload);
    } catch {
      continue; // Corrupt entries are skipped silently (best-effort stream).
    }
    const update = parseFleetUpdate(parsed);
    if (!update) continue;
    const wall = update.wall_time_ms;
    frames.push({ t: entry.sim_time_ms, wall, update });
    events.push(...placedOnFrameWall(update.events, wall));
  }
  Object.freeze(frames);
  Object.freeze(events);
  return { frames, events, truncated };
}

/**
 * A stretch of the wall clock one run recorded without a break. The track draws these solid, the
 * time between them as empty, and a line where a run begins. See ADR-042.
 */
export interface RecordedSpan {
  runId: number;
  /** Epoch ms of the first frame. */
  fromMs: number;
  /** Epoch ms of the last frame. */
  toMs: number;
}

/** Two segments of one run closer than this are one stretch; rotation leaves a frame's gap, not a stop. */
const SPAN_JOIN_MS = 5_000;

/**
 * The stretches the recording holds, oldest first: the closed segments joined per run, then the run
 * recording now up to its latest frame.
 */
export function recordedSpans(manifest: RewindManifest): RecordedSpan[] {
  const pieces: RecordedSpan[] = manifest.segments.map((s) => ({ runId: s.run_id, fromMs: s.wall_from_ms, toMs: s.wall_to_ms }));
  const current = manifest.current_run;
  if (current) pieces.push({ runId: current.run_id, fromMs: current.wall_from_ms, toMs: current.wall_reached_ms });
  pieces.sort((a, b) => a.fromMs - b.fromMs);
  const spans: RecordedSpan[] = [];
  for (const piece of pieces) {
    const last = spans[spans.length - 1];
    if (last && last.runId === piece.runId && piece.fromMs <= last.toMs + SPAN_JOIN_MS) {
      last.toMs = Math.max(last.toMs, piece.toMs);
    } else {
      spans.push({ ...piece });
    }
  }
  return spans;
}

/**
 * How long the track is, ms: the retention the server keeps, else what the recording holds now.
 * Null when neither is known.
 */
export function trackLengthMs(manifest: RewindManifest, spans: readonly RecordedSpan[], nowMs: number): number | null {
  if (typeof manifest.retention_secs === 'number' && manifest.retention_secs > 0) return manifest.retention_secs * 1000;
  if (spans.length === 0) return null;
  const held = nowMs - spans[0].fromMs;
  return held > 0 ? held : null;
}

/**
 * Where on the recording a wall-clock moment can be played: itself when a stretch holds it,
 * otherwise the start of the next stretch, or the end of the last one when none follows. Null when
 * nothing is recorded.
 */
export function playableAt(spans: readonly RecordedSpan[], wallMs: number): number | null {
  if (spans.length === 0) return null;
  for (const span of spans) {
    if (wallMs < span.fromMs) return span.fromMs;
    if (wallMs <= span.toMs) return wallMs;
  }
  return spans[spans.length - 1].toMs;
}

/** The stretch that holds a wall-clock moment, if any. */
export function spanAt(spans: readonly RecordedSpan[], wallMs: number): RecordedSpan | null {
  return spans.find((s) => wallMs >= s.fromMs && wallMs <= s.toMs) ?? null;
}

/**
 * Fetches the shape of the recording (`GET /rewind/manifest`), all that entering rewind needs.
 *
 * @throws On a non-2xx status (503 = recording not configured; the caller tells it apart).
 */
export async function fetchRewindManifest(
  url: string,
  token: string,
  init: SessionRequestInit = {},
): Promise<RewindManifest> {
  const response = await fleetRequest('/manifest', token, init, url);
  const body = (await response.json()) as RewindManifest;
  return { ...body, current_run: body.current_run ?? null, retention_secs: body.retention_secs ?? null };
}

/**
 * Whether a rewind read failed because the fleet keeps no recording, not because it failed. A 503
 * with another code (a fleet stopping or not answering) is a failure.
 */
export function isRecordingOff(error: unknown): boolean {
  if (!(error instanceof FleetRequestError) || error.status !== 503) return false;
  const code = error.problem?.reason_code;
  return code === undefined || code === null || code === 'fleet.recording_off';
}

/** What the screen says of a failed rewind read. */
export function rewindErrorOf(error: unknown): RewindError {
  if (isRecordingOff(error)) return 'unavailable';
  return { detail: error instanceof Error ? error.message : String(error) };
}

/**
 * Fetches the window around the playhead (`GET /rewind/window`); the server does the seeking.
 *
 * @returns The window, empty when it holds no frames.
 * @throws On a non-2xx status; the caller shows the error state.
 */
export async function fetchRewindWindow(
  url: string,
  token: string,
  atMs: number,
  spanSecs: number,
): Promise<RewindWindow> {
  const query = `/window?at_ms=${Math.max(0, Math.floor(atMs))}&span_secs=${Math.max(1, Math.floor(spanSecs))}`;
  const response = await fleetRequest(query, token, {}, url);
  const body = (await response.json()) as { entries?: RewindEntry[]; truncated?: boolean };
  return windowFromEntries(
    Array.isArray(body.entries) ? body.entries : [],
    Boolean(body.truncated),
  );
}

/** A wall-clock window: which run answered it, nothing when no run was recording then. */
export interface WallWindow extends RewindWindow {
  runId: number | null;
}

/**
 * Fetches the window that starts at a wall-clock moment (`GET /rewind/window?at_wall_ms`). The
 * server finds the run recording then and reads only that run, so a window never mixes two runs.
 *
 * @returns The window, empty with no run when nothing was recorded then.
 * @throws On a non-2xx status; the caller shows the error state.
 */
export async function fetchRewindWindowAtWall(
  url: string,
  token: string,
  atWallMs: number,
  spanSecs: number,
): Promise<WallWindow> {
  const at = Math.max(0, Math.floor(atWallMs));
  const query = `/window?at_wall_ms=${at}&span_secs=${Math.max(1, Math.floor(spanSecs))}`;
  const response = await fleetRequest(query, token, {}, url);
  const body = (await response.json()) as { entries?: RewindEntry[]; truncated?: boolean; run_id?: number | null };
  const window = windowFromEntries(Array.isArray(body.entries) ? body.entries : [], Boolean(body.truncated));
  return { ...window, runId: typeof body.run_id === 'number' ? body.run_id : null };
}

/**
 * The events along a wall-clock track, folded by the fleet into buckets of `bucketMs` from
 * `fromMs` (`GET /rewind/marks`), in the shape {@link bucketMarks} folds live events into.
 *
 * @throws On a non-2xx status (503 = the operations index is off; the caller folds what it has).
 */
export async function fetchRewindMarks(
  url: string,
  token: string,
  fromMs: number,
  bucketMs: number,
  buckets: number,
  init: SessionRequestInit = {},
): Promise<MarkBucket[]> {
  const from = Math.floor(fromMs);
  const query = `/marks?from_wall_ms=${from}&to_wall_ms=${from + bucketMs * buckets}&buckets=${buckets}`;
  const response = await fleetRequest(query, token, init, url);
  const body = (await response.json()) as Partial<RewindMarks>;
  return (Array.isArray(body.buckets) ? body.buckets : []).map((b) => {
    const event = opsRowToEvent(b.event);
    return { index: b.index, count: b.count, level: b.top_grade ? 'alarm' : markLevel(event), event };
  });
}

/**
 * The frame on screen at a wall-clock playhead: the last one placed at or before it (binary search).
 * Before the window starts it returns the first frame; null when there are no frames.
 */
export function frameAtWall(frames: RewindFrame[], wallMs: number): RewindFrame | null {
  if (frames.length === 0) return null;
  if (frames[0].wall > wallMs) return frames[0];
  let lo = 0;
  let hi = frames.length - 1;
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (frames[mid].wall <= wallMs) lo = mid;
    else hi = mid - 1;
  }
  return frames[lo];
}

/**
 * The frame at the playhead: the last one with `t <= playheadMs` (binary search).
 *
 * Before the window starts it returns the first frame, which beats an empty screen; null when
 * there are no frames.
 */
export function frameAt(frames: RewindFrame[], playheadMs: number): RewindFrame | null {
  if (frames.length === 0) return null;
  let lo = 0;
  let hi = frames.length - 1;
  if (frames[0].t > playheadMs) return frames[0];
  while (lo < hi) {
    const mid = Math.ceil((lo + hi) / 2);
    if (frames[mid].t <= playheadMs) lo = mid;
    else hi = mid - 1;
  }
  return frames[lo];
}

/** Minimum movement in meters between rewind trail points, so jitter while standing adds none. */
const REWIND_TRAIL_STEP_M = 0.15;

/** One point of a robot's rewind trail: a measured pose and where its frame sits on the wall-clock track. */
export interface RewindTrailPoint {
  t: number;
  x: number;
  y: number;
}

/**
 * The measured positions of `robotId` across the window's frames, keeping a point only once the
 * robot moved the minimum step from the last kept one.
 *
 * Built once per window and robot, so the 250 ms playback tick only cuts it with {@link trailAt}
 * instead of searching every frame's robots again. Keeping a point depends only on the points
 * before it, so cutting the whole window's trail at the playhead equals building it up to there.
 */
export function rewindTrailPoints(frames: RewindFrame[], robotId: string): RewindTrailPoint[] {
  const points: RewindTrailPoint[] = [];
  for (const frame of frames) {
    const robot = frame.update.robots.find((r) => r.robot_id === robotId);
    if (!robot?.localized) continue;
    const last = points[points.length - 1];
    if (last && (robot.x - last.x) ** 2 + (robot.y - last.y) ** 2 < REWIND_TRAIL_STEP_M ** 2) continue;
    points.push({ t: frame.wall, x: robot.x, y: robot.y });
  }
  return points;
}

/** The trail up to the playhead as map coordinates; empty when fewer than two points are drawn. */
export function trailAt(points: RewindTrailPoint[], playheadMs: number): Array<[number, number]> {
  const drawn: Array<[number, number]> = [];
  for (const point of points) {
    if (point.t > playheadMs) break;
    drawn.push([point.x, point.y]);
  }
  return drawn.length > 1 ? drawn : [];
}
