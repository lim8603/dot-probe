import { fetchWithSession } from '../../api/sessionFetch';
import { color } from '../../theme/tokens';
import { placedOnFrameWall } from './fleetOpsHistory';
import {
  REWIND_FRAME_KIND,
  parseFleetUpdate,
  type FleetEvent,
  type FleetUpdate,
  type RewindEntry,
  type RewindManifest,
} from './fleetTypes';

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

/** Sim ms to `h:mm:ss` (hours unpadded); the fallback when no wall clock is known. */
export function rewindClock(ms: number): string {
  const total = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  return `${h}:${String(m).padStart(2, '0')}:${String(s).padStart(2, '0')}`;
}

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

/** One frame of a rewind window: the sort key and the screen state of that moment. */
export interface RewindFrame {
  /** Frame sim time in ms; the stream sort key. */
  t: number;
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

/** Builds a window from the parseable `Frame` entries of a response. */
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
    frames.push({ t: entry.sim_time_ms, update });
    if (Array.isArray(update.events)) events.push(...placedOnFrameWall(update.events, update.wall_time_ms));
  }
  return { frames, events, truncated };
}

/**
 * Time axis of the recording, the range the timeline bar draws.
 *
 * Covers only the manifest's **latest run**: the sim clock restarts with every server start, so
 * earlier runs cannot be drawn on the same axis.
 */
export interface RewindTimeline {
  /** Earliest scrubbable sim ms. */
  fromMs: number;
  /** Right edge: "now" when a live tail exists, otherwise the end of the last sealed segment. */
  toMs: number;
}

/**
 * Manifest to timeline. With no sealed segment but a live tail (before the first rotation after
 * startup), falls back to a display window of `fallbackSpanMs` ending now; null when neither exists.
 */
export function timelineFromManifest(
  manifest: RewindManifest,
  liveNowMs: number | null,
  fallbackSpanMs: number,
): RewindTimeline | null {
  const latestRun = manifest.segments.reduce((max, s) => Math.max(max, s.run), 0);
  const segments = manifest.segments.filter((s) => s.run === latestRun);
  if (segments.length === 0) {
    if (!manifest.has_live_tail || liveNowMs === null) return null;
    return { fromMs: Math.max(0, liveNowMs - fallbackSpanMs), toMs: liveNowMs };
  }
  const fromMs = segments.reduce((min, s) => Math.min(min, s.sim_from_ms), Number.MAX_SAFE_INTEGER);
  const sealedTo = segments.reduce((max, s) => Math.max(max, s.sim_to_ms), 0);
  const toMs = manifest.has_live_tail && liveNowMs !== null ? Math.max(sealedTo, liveNowMs) : sealedTo;
  return { fromMs, toMs };
}

/**
 * How much sim time the recording holds right now, for the track while live: from the start of
 * the latest run's recording to now, whole seconds. The server keeps a wall-clock span, so at any
 * sim speed but 1x a fixed sim span would draw the track wider or narrower than what can be
 * rewound. Null when the manifest has nothing to measure, so the caller keeps its fallback.
 */
export function liveSpanFromManifest(manifest: RewindManifest, liveNowMs: number | null): number | null {
  const timeline = timelineFromManifest(manifest, liveNowMs, 0);
  if (!timeline) return null;
  const span = Math.round((timeline.toMs - timeline.fromMs) / 1000) * 1000;
  return span > 0 ? span : null;
}

/**
 * Fetches the shape of the recording (`GET /rewind/manifest`), all that entering rewind needs.
 *
 * @throws On a non-2xx status (503 = recording not configured; the caller tells it apart).
 */
export async function fetchRewindManifest(url: string, token: string): Promise<RewindManifest> {
  const response = await fetchWithSession(`${url}/manifest`, token);
  if (!response.ok) {
    throw new Error(`rewind:${response.status}`);
  }
  const body = (await response.json()) as Partial<RewindManifest>;
  return {
    segments: Array.isArray(body.segments) ? body.segments : [],
    has_live_tail: Boolean(body.has_live_tail),
    default_span_secs: typeof body.default_span_secs === 'number' ? body.default_span_secs : 30,
    max_span_secs: typeof body.max_span_secs === 'number' ? body.max_span_secs : 120,
  };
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
  const query = `${url}/window?at_ms=${Math.max(0, Math.floor(atMs))}&span_secs=${Math.max(1, Math.floor(spanSecs))}`;
  const response = await fetchWithSession(query, token);
  if (!response.ok) {
    // 503 = recording not configured: an absent feature rather than an error, so the status is
    // included for the caller to tell apart.
    throw new Error(`rewind:${response.status}`);
  }
  const body = (await response.json()) as { entries?: RewindEntry[]; truncated?: boolean };
  return windowFromEntries(
    Array.isArray(body.entries) ? body.entries : [],
    Boolean(body.truncated),
  );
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

/** One point of a robot's rewind trail: a measured pose and the frame time it was recorded at. */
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
    points.push({ t: frame.t, x: robot.x, y: robot.y });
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
