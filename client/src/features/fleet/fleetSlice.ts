import {
  createEntityAdapter,
  createSlice,
  isDraft,
  original,
  type PayloadAction,
} from '@reduxjs/toolkit';
import type {
  AlarmLive,
  ChargerLive,
  ConnectionStatus,
  EventCategory,
  FleetEvent,
  FleetUpdate,
  MissionLive,
  OrderLive,
  Pose,
  PoseSource,
  Robot,
  ZoneLive,
} from './fleetTypes';
import type { EstopLive } from './estop';
import { loggedOut } from '../auth/authSlice';
import { robotFromLive } from './fleetTypes';
import {
  frameAtWall,
  playableAt,
  spanAt,
  type RecordedSpan,
  type RewindFrame,
  type RewindWindow,
} from './fleetRewind';
import { newestFirst, placedOnFrameWall } from './fleetOpsHistory';

/**
 * Fleet slice: the live monitoring state.
 *
 * Two core rules.
 * 1. Measured poses (`livePose`) and manual seeds (`seedPose`) are stored separately. Stream updates
 *    touch only `livePose`, and the displayed pose is derived as `displayPose = livePose ?? seedPose`,
 *    so once a measurement arrives the seed automatically yields.
 *    **"Measured" means only what the server sends with `localized: true`.** Unlocalized robots also
 *    carry x / y / theta, but those are placeholders and never become `livePose`; otherwise the seed
 *    would always lose to the origin and setting it would appear to do nothing.
 * 2. **Robots are state, events are a time axis.** Robots are upserted as entities holding only the
 *    current value; events accumulate in a ring buffer. The channel delivers 5 Hz without end, so
 *    without a cap memory leaks and timeline rendering slows as the session grows.
 */

/** Timeline cap; the oldest events leave it first, for `opsMore.older` behind it. */
export const TIMELINE_LIMIT = 200;

/**
 * How many events of a long connection are held behind the timeline, unless a person pulled more.
 * The feed draws every row it holds, so a console left open for days must not keep them all.
 */
export const OLDER_LIMIT = 300;

/** How far past its room the older list grows before it is cut, so a cut is not made on every event. */
const OLDER_SLACK = 100;

/**
 * Identity key of a timeline event, used to drop boundary duplicates between listed (server) and
 * live events. Server events carry no stable id, so the key is built from observable fields.
 */
function timelineKey(e: FleetEvent): string {
  return `${e.sim_time_ms}|${e.kind}|${e.category}|${e.robot_id ?? ''}|${e.detail ?? ''}`;
}

/**
 * React keys for a list of events: the identity key, with a running count for repeats. Unlike a
 * list index, a row keeps its key when newer events are put in front of it.
 */
export function eventRowKeys(events: readonly FleetEvent[]): string[] {
  const seen = new Map<string, number>();
  return events.map((e) => {
    const key = timelineKey(e);
    const n = seen.get(key) ?? 0;
    seen.set(key, n + 1);
    return n === 0 ? key : `${key}#${n}`;
  });
}

/**
 * Today's feed when live: the live events and the older ones pulled from the server, newest first. An
 * event can stand in both, as the list may bring it before its frame arrives; it is shown once. Two
 * alike in one of the lists are two events.
 */
export function mergedFeed(
  timeline: FleetEvent[],
  older: readonly FleetEvent[],
  wallOffsetMs: number | null,
): FleetEvent[] {
  if (older.length === 0) return timeline;
  const live = new Map<string, number>();
  for (const e of timeline) live.set(timelineKey(e), (live.get(timelineKey(e)) ?? 0) + 1);
  const rest = older.filter((e) => {
    const key = timelineKey(e);
    const n = live.get(key) ?? 0;
    if (n > 0) live.set(key, n - 1);
    return n === 0;
  });
  return newestFirst([...timeline, ...rest], wallOffsetMs);
}

/** The rows of a list page that neither the live `timeline` nor `older` holds yet. */
export function notHeld(
  rows: readonly FleetEvent[],
  timeline: readonly FleetEvent[],
  older: readonly FleetEvent[],
): FleetEvent[] {
  const held = new Set([...older, ...timeline].map(timelineKey));
  return rows.filter((e) => !held.has(timelineKey(e)));
}

/**
 * The older list with the events that just left the timeline put in front, so none is missing
 * between the two. Past its room the oldest are let go of and paging starts over from the newest
 * page: no cursor is known for where the list then ends, as a live event carries no row id. Nothing
 * is let go of while a page is on its way, as that page follows on from the end the list had.
 */
function withSpilled(opsMore: OpsMoreState, spilled: FleetEvent[]): OpsMoreState {
  const older = mergedFeed(spilled, opsMore.older, null);
  const room = Math.max(OLDER_LIMIT, opsMore.pulled);
  if (opsMore.loading || older.length <= room + OLDER_SLACK) return { ...opsMore, older };
  return { ...opsMore, older: older.slice(0, room), nextCursor: null, exhausted: false };
}

/** Trail cap in points; on a 5 Hz stream the trail would otherwise grow with the session. */
export const TRAIL_LIMIT = 240;

/** Minimum movement in meters before a trail point is added, so jitter while standing does not bloat it. */
const TRAIL_MIN_STEP_M = 0.15;

/** Appends a measured pose to the trail, only when the robot moved, up to the cap. */
function extendTrail(
  trail: Array<[number, number]>,
  pose: Pose | null,
): Array<[number, number]> {
  if (!pose) return trail;
  const last = trail[trail.length - 1];
  if (last) {
    const dx = pose.x - last[0];
    const dy = pose.y - last[1];
    if (dx * dx + dy * dy < TRAIL_MIN_STEP_M * TRAIL_MIN_STEP_M) return trail;
  }
  const next: Array<[number, number]> = [...trail, [pose.x, pose.y]];
  return next.length > TRAIL_LIMIT ? next.slice(next.length - TRAIL_LIMIT) : next;
}

/** Deep equality of plain JSON values, the shape a parsed frame holds. */
function sameJson(a: unknown, b: unknown): boolean {
  if (Object.is(a, b)) return true;
  if (typeof a !== 'object' || typeof b !== 'object' || a === null || b === null) return false;
  if (Array.isArray(a) || Array.isArray(b)) {
    if (!Array.isArray(a) || !Array.isArray(b) || a.length !== b.length) return false;
    for (let i = 0; i < a.length; i += 1) if (!sameJson(a[i], b[i])) return false;
    return true;
  }
  const left = a as Record<string, unknown>;
  const right = b as Record<string, unknown>;
  const keys = Object.keys(left);
  if (keys.length !== Object.keys(right).length) return false;
  for (const key of keys) {
    if (!Object.prototype.hasOwnProperty.call(right, key) || !sameJson(left[key], right[key])) return false;
  }
  return true;
}

/** The previous value when the new one equals it, so an unchanged value keeps its identity. */
function keepSame<T>(prev: T | undefined, next: T): T {
  return prev !== undefined && sameJson(prev, next) ? prev : next;
}

/**
 * Whether a robot rebuilt from a frame equals the stored one, field by field. `lastFrameMs` counts
 * only as known-or-not: it moves every frame, and bumping it alone would renew every robot.
 */
function sameRobot(prev: Robot, next: Robot): boolean {
  const keys = Object.keys(next) as Array<keyof Robot>;
  if (keys.length !== Object.keys(prev).length) return false;
  for (const key of keys) {
    if (key === 'lastFrameMs') {
      if ((prev.lastFrameMs == null) !== (next.lastFrameMs == null)) return false;
    } else if (!Object.is(prev[key], next[key])) {
      return false;
    }
  }
  return true;
}

const robotsAdapter = createEntityAdapter<Robot, string>({
  selectId: (robot) => robot.robotId,
});

/** Rewind playback mode; `live` means not rewinding (the fanout as is). */
export type RewindMode = 'live' | 'paused' | 'playing';

/** Playback speed. */
export type RewindSpeed = 1 | 2 | 4;

/**
 * Live Rewind state. See ADR-042.
 *
 * **The modes are exclusive.** While not `live`, the screen reads replayed frames from `frames`, and
 * live frames that keep arriving only update the entities behind it. Live data is not blocked; the
 * display source switches, which is why returning to live resyncs to the latest at once.
 * `windowStartMs..windowEndMs` is the **track**, a wall-clock span as long as the recording is kept
 * and ending at "now" when entering, and `frames` is the **window buffer** around the playhead; the
 * full history is never loaded on the client. Every time here is wall-clock epoch ms: the sim clock
 * restarts with each fleet run, so only the wall clock lays several runs on one track.
 */
export interface RewindState {
  mode: RewindMode;
  speed: RewindSpeed;
  /** Playhead, wall-clock epoch ms; meaningless in `live` mode. */
  playheadMs: number;
  windowStartMs: number;
  windowEndMs: number;
  /** The stretches the recording holds on the track, oldest first; the playhead stays inside them. */
  spans: RecordedSpan[];
  /**
   * The run still recording when rewind was entered; `null` = none. Its last stretch runs on into
   * live, so playback goes on past where the manifest saw it end; every other stretch ends there.
   */
  liveRunId: number | null;
  /**
   * Playback reached the end of a stretch that does not run on into live, and paused there: the
   * next play starts the following stretch, or returns to live when none follows. A run ended, or
   * nothing was recorded for a while.
   */
  atSpanEnd: boolean;
  /** Frames, oldest first: the window buffer around the playhead (the display source). */
  frames: RewindFrame[];
  /** Events carried by the buffered frames, oldest first; the timeline markers. */
  events: FleetEvent[];
  /** Whether timeline event markers are shown; with many robots they cover the track, so they can be hidden. */
  showEventMarks: boolean;
  loading: boolean;
  error: RewindError | null;
}

const initialRewind: RewindState = {
  mode: 'live',
  speed: 2, // Default; a 10-minute window is long to scan at 1x.
  playheadMs: 0,
  windowStartMs: 0,
  windowEndMs: 0,
  spans: [],
  liveRunId: null,
  atSpanEnd: false,
  frames: [],
  events: [],
  showEventMarks: true,
  loading: false,
  error: null,
};

/** `unavailable` = recording not configured on the server (503); any other failure carries its reason. */
export type RewindError = 'unavailable' | { detail: string };

/** State of "show more" on today's list: accumulated `/timeline/list` pages. See ADR-056. */
export interface OpsMoreState {
  /** Older events of today behind `timeline`: those that left it, and those pulled from server pages. */
  older: FleetEvent[];
  /** How many `older` held when a person last pulled a page; it is not cut below that. */
  pulled: number;
  /** Cursor of the next (older) page; `null` = from the newest page, or exhausted. */
  nextCursor: number | null;
  /** Whether the first page has arrived (once per connection). */
  initialized: boolean;
  /** Nothing more to pull (the last page arrived). */
  exhausted: boolean;
  loading: boolean;
  /** Why the last page could not be read; `null` once another is asked for. */
  error: string | null;
}

const initialOpsMore: OpsMoreState = {
  older: [],
  pulled: 0,
  nextCursor: null,
  initialized: false,
  exhausted: false,
  loading: false,
  error: null,
};

/** How far back from the right end rewind starts; "that scene just now" is why people rewind. */
const REWIND_ENTRY_BACK_MS = 6_000;

/** Scrubbing this close to the right end snaps to live; less than a second back is not the past. */
const REWIND_LIVE_SNAP_MS = 1_000;

/**
 * Returns rewind to live, keeping only the user's choice (marker visibility). A robot picked in the
 * past that the live fleet does not have is let go of with it.
 */
function resetRewind(state: Pick<FleetState, 'rewind' | 'robots' | 'selectedRobotId'>) {
  state.rewind = { ...initialRewind, showEventMarks: state.rewind.showEventMarks };
  if (state.selectedRobotId !== null && !(state.selectedRobotId in state.robots.entities)) {
    state.selectedRobotId = null;
  }
}

export interface FleetState {
  robots: ReturnType<typeof robotsAdapter.getInitialState>;
  connectionStatus: ConnectionStatus;
  /** The Fleet WS URL the socket last opened — of a redundant pair, the active fleet. */
  fleetWsUrl: string | null;
  /** `sim_time_ms` of the last FleetUpdate. */
  simTimeMs: number | null;
  /** Wall-clock time of the last FleetUpdate (epoch ms); the local-time anchor for rewind labels. */
  wallTimeMs: number | null;
  /**
   * Receive latency of the last frame in ms, shown in the status bar. It is the difference between
   * the frame's `wall_time_ms` and the receive time, so it includes clock skew between server and
   * browser (exact on the same host). Negative values fold to 0.
   */
  latencyMs: number | null;
  /**
   * `performance.now()` of the last frame, or of the socket opening before any frame: when the fleet
   * was last heard on an open socket. Monotonic, so a wall-clock step cannot fake or hide a
   * silence. `null` while the socket is not open.
   */
  heardAtMono: number | null;
  /** Unified timeline, newest first. */
  timeline: FleetEvent[];
  /** Missions in progress, replaced by the server's full list every frame (state, not events). */
  missions: MissionLive[];
  /** Orders, replaced every frame; finished ones keep arriving for a while. */
  orders: OrderLive[];
  /** Zone occupancy and reservations, replaced every frame; an absent zone is empty. */
  zones: ZoneLive[];
  /** Charging station state, replaced every frame. */
  chargers: ChargerLive[];
  /**
   * Standing active alarms (ADR-054), replaced every frame: Fleet's `AlarmManager` active set as
   * is. The source of the active alarms panel, unlike the transient alarms of the timeline lane; a
   * resolved alarm leaves with the next frame.
   */
  alarms: AlarmLive[];
  /**
   * The fleet's emergency stops, replaced every frame; `null` = its stored ones are not read yet,
   * `undefined` = the fleet does not send them.
   */
  estop: EstopLive | null | undefined;
  /** Alarms the operator has not read yet (chip badge). */
  unreadAlarms: number;
  /**
   * Today's list extended through server-paged **show more** (ADR-056): events older than the live
   * `timeline` (last 200) back to midnight, those that left it and, before them, those pulled from
   * `/timeline/list`. The panel feed merges
   * `timeline` and `older` with dedup; once everything is pulled, count and list match exactly.
   * Limited to today, live or rewinding.
   */
  opsMore: OpsMoreState;
  /** Live Rewind. See ADR-042. */
  rewind: RewindState;
  /** Selected filter chip. */
  feedFilter: FeedFilter;
  /**
   * Secondary filter from the stat cells (robots = roster status, alarms = severity, missions =
   * progress). Its meaning depends on the chip, so switching chips clears it.
   */
  statusFilter: string | null;
  /** Robot selected on the map. */
  selectedRobotId: string | null;
  /** The floor (live solution id) this state belongs to; each floor may run its own fleet. */
  shownLiveId: string | null;
  /** Switched floors and the new fleet's first frame has not arrived yet. */
  awaitingFirstFrame: boolean;
  /**
   * The fleet reports serving another solution than the floor's, so what its socket carries is not
   * this floor's: the shell's robot summary and bell leave it out as the fleet screen covers it.
   */
  servedElsewhere: boolean;
}

/** Operations panel filter chips: `all` plus the four server lanes (System shows only under `all`). */
export type FeedFilter = 'all' | 'order' | 'mission' | 'robot' | 'alarm';

const FILTER_CATEGORY: Record<Exclude<FeedFilter, 'all'>, EventCategory> = {
  order: 'Order',
  mission: 'Mission',
  robot: 'Robot',
  alarm: 'Alarm',
};

const initialState: FleetState = {
  robots: robotsAdapter.getInitialState(),
  connectionStatus: 'disconnected',
  fleetWsUrl: null,
  simTimeMs: null,
  wallTimeMs: null,
  latencyMs: null,
  heardAtMono: null,
  timeline: [],
  missions: [],
  orders: [],
  zones: [],
  chargers: [],
  alarms: [],
  estop: undefined,
  opsMore: initialOpsMore,
  rewind: initialRewind,
  unreadAlarms: 0,
  feedFilter: 'all',
  statusFilter: null,
  selectedRobotId: null,
  shownLiveId: null,
  awaitingFirstFrame: false,
  servedElsewhere: false,
};

const fleetSlice = createSlice({
  name: 'fleet',
  initialState,
  reducers: {
    /** Applies a WS FleetUpdate: updates livePose and status, keeps seedPose. */
    fleetUpdateReceived: {
      // The receive time is taken outside the reducer (in prepare) so the reducer stays pure.
      prepare(update: FleetUpdate) {
        return { payload: update, meta: { receivedAt: Date.now(), receivedMono: performance.now() } };
      },
      reducer(state, action: PayloadAction<FleetUpdate, string, { receivedAt: number; receivedMono: number }>) {
        const { sim_time_ms, robots, events, missions } = action.payload;
        const base: FleetState = isDraft(state) ? original(state)! : state;
        state.awaitingFirstFrame = false;
        state.heardAtMono = action.meta.receivedMono;
        if (typeof sim_time_ms === 'number') state.simTimeMs = sim_time_ms;
        state.wallTimeMs = action.payload.wall_time_ms;
        state.latencyMs = Math.max(0, action.meta.receivedAt - action.payload.wall_time_ms);

      // Guard against malformed frames (robots missing, etc.); best-effort fanout, so ignore silently.
      if (Array.isArray(robots)) {
        // A frame lists **every** registered robot. Missing robots no longer exist and are removed;
        // keeping them would pile up ghosts whenever a Fleet restart issues new ids, showing a wrong count.
        // Entries with only a manual seed are client-owned and stay (no measurement ever arrived).
        const present = new Set(robots.map((r) => r.robot_id));
        const stale = state.robots.ids.filter((id) => {
          const robot = state.robots.entities[id];
          return robot?.lastFrameMs != null && !present.has(String(id));
        });
        if (stale.length > 0) robotsAdapter.removeMany(state.robots, stale);
        // Drop the selection only for a robot that **actually disappeared**. Using "not in the frame"
        // would clear it on the next tick after picking a seed-only robot, which is never in frames.
        // During rewind the robot looked at is the recording's; the return to live settles it.
        if (
          state.rewind.mode === 'live' &&
          state.selectedRobotId !== null &&
          stale.includes(state.selectedRobotId)
        ) {
          state.selectedRobotId = null;
        }

        // Previous robots are read from the base state, not the draft: reading through the draft
        // would proxy every robot, and only the ones this frame changed are written back.
        const before = base.robots.entities;
        for (const r of robots) {
          const existing = before[r.robot_id];
          const read = robotFromLive(r, { seedPose: existing?.seedPose ?? null, lastFrameMs: sim_time_ms, trail: [] });
          // Parts the frame repeats unchanged keep their stored objects, so `sameRobot` can skip the write.
          const livePose =
            read.livePose &&
            existing?.livePose &&
            existing.livePose.x === read.livePose.x &&
            existing.livePose.y === read.livePose.y &&
            existing.livePose.theta === read.livePose.theta
              ? existing.livePose
              : read.livePose;
          const next: Robot = {
            ...read,
            livePose,
            deck: keepSame(existing?.deck, read.deck),
            redirect: keepSame(existing?.redirect, read.redirect),
            selfCheck: keepSame(existing?.selfCheck, read.selfCheck),
            poseRequest: keepSame(existing?.poseRequest, read.poseRequest),
            link: keepSame(existing?.link, read.link),
            route: keepSame(existing?.route, read.route),
            // The trail joins measured poses only; placeholder coordinates would draw a fake tail from the origin.
            trail: extendTrail(existing?.trail ?? [], livePose),
          };
          if (existing && sameRobot(existing, next)) continue;
          if (!(r.robot_id in state.robots.entities)) state.robots.ids.push(r.robot_id);
          state.robots.entities[r.robot_id] = next;
        }
      }

      // Lists are state the server resends whole every frame; an unchanged one keeps its array.
      if (Array.isArray(missions) && !sameJson(base.missions, missions)) state.missions = missions;
      const { orders, zones, chargers, alarms, estop } = action.payload;
      if (Array.isArray(orders) && !sameJson(base.orders, orders)) state.orders = orders;
      if (Array.isArray(zones) && !sameJson(base.zones, zones)) state.zones = zones;
      if (Array.isArray(chargers) && !sameJson(base.chargers, chargers)) state.chargers = chargers;
      // Standing active alarms: state the frame resends whole, not events.
      if (Array.isArray(alarms) && !sameJson(base.alarms, alarms)) state.alarms = alarms;
      if (!sameJson(base.estop, estop)) state.estop = estop;

      if (Array.isArray(events) && events.length > 0) {
        // A live event has only its run's sim clock, which restarts with each fleet run and runs
        // faster than the wall at more than 1x. The frame's wall clock places it within a tick, so
        // a list that keeps an earlier run's events, or a run at 2x, still orders and shows them by
        // when they happened.
        const placed = placedOnFrameWall(events, action.payload.wall_time_ms);
        // Newest first. The server sends a tick's events in occurrence order, so they are reversed.
        // Read from the base state, as the robots are: the draft would proxy every event listed.
        const timeline = [...placed].reverse().concat(base.timeline);
        state.timeline = timeline.slice(0, TIMELINE_LIMIT);
        if (timeline.length > TIMELINE_LIMIT) {
          state.opsMore = withSpilled(base.opsMore, timeline.slice(TIMELINE_LIMIT));
        }
        state.unreadAlarms += events.filter(isRaisedAlarm).length;
      }
      },
    },

    /** Sets a manual initial pose (seed); creates the entity if missing and never touches livePose. */
    seedPoseSet(state, action: PayloadAction<{ robotId: string; pose: Pose }>) {
      const { robotId, pose } = action.payload;
      const existing = state.robots.entities[robotId];
      robotsAdapter.upsertOne(state.robots, {
        robotId,
        serialNumber: existing?.serialNumber ?? null,
        seedPose: pose,
        livePose: existing?.livePose ?? null,
        lastFrameMs: existing?.lastFrameMs ?? null,
        status: existing?.status ?? null,
        battery: existing?.battery ?? null,
        velocity: existing?.velocity ?? null,
        mode: existing?.mode ?? null,
        runState: existing?.runState,
        paused: existing?.paused,
        fault: existing?.fault,
        estopRelease: existing?.estopRelease ?? null,
        speedCapMps: existing?.speedCapMps ?? null,
        intake: existing?.intake ?? null,
        enabled: existing?.enabled,
        payloadAboard: existing?.payloadAboard,
        carrying: existing?.carrying,
        deck: existing?.deck,
        payloadInNoSlot: existing?.payloadInNoSlot,
        load: existing?.load,
        redirect: existing?.redirect,
        selfCheck: existing?.selfCheck,
        poseRequest: existing?.poseRequest,
        poseBlocked: existing?.poseBlocked,
        link: existing?.link,
        currentTask: existing?.currentTask ?? null,
        route: existing?.route ?? [],
        trail: existing?.trail ?? [],
      });
    },

    /**
     * Removes a manual seed. A seed-only robot the server does not know has no reason to remain, so
     * the entity is removed too (no zombies).
     *
     * The test is `lastFrameMs`, not `livePose`: unlocalized robots also have a null `livePose`, and
     * judging by it would delete a known robot, recreate it on the next tick, and lose the selection.
     */
    seedPoseCleared(state, action: PayloadAction<{ robotId: string }>) {
      const { robotId } = action.payload;
      const existing = state.robots.entities[robotId];
      if (!existing) return;
      if (existing.lastFrameMs != null) {
        robotsAdapter.updateOne(state.robots, { id: robotId, changes: { seedPose: null } });
      } else {
        robotsAdapter.removeOne(state.robots, robotId);
      }
    },

    connectionStatusChanged: {
      prepare(status: ConnectionStatus) {
        return { payload: status, meta: { atMono: performance.now() } };
      },
      reducer(state, action: PayloadAction<ConnectionStatus, string, { atMono: number }>) {
        state.connectionStatus = action.payload;
        // The latency of a dropped connection is not a fact; the status bar must not keep showing a stale value.
        if (action.payload !== 'connected') state.latencyMs = null;
        state.heardAtMono = action.payload === 'connected' ? action.meta.atMono : null;
      },
    },

    fleetReached(state, action: PayloadAction<string>) {
      state.fleetWsUrl = action.payload;
    },

    /**
     * The monitored floor changed. Everything the previous floor's fleet sent (robots, missions,
     * orders, alarms, timeline, pages, rewind) is dropped so none of it shows under the new floor's
     * name; the view choices (lane, secondary filter, marker visibility) stay. Picking the same floor
     * again keeps the state. Leaving a floor for another waits for the new fleet's first frame; the
     * first floor of a session does not, since nothing stale is on screen.
     *
     * `sourceChanged` says the same floor's fleet address changed, so another fleet answers from now
     * on: what the old one sent is dropped as on a floor switch.
     */
    liveViewChanged: {
      prepare(liveId: string, sourceChanged = false) {
        return { payload: { liveId, sourceChanged } };
      },
      reducer(state, action: PayloadAction<{ liveId: string; sourceChanged: boolean }>) {
        const { liveId, sourceChanged } = action.payload;
        if (state.shownLiveId === liveId && !sourceChanged) return state;
        return {
          ...initialState,
          connectionStatus: state.connectionStatus,
          feedFilter: state.feedFilter,
          statusFilter: state.statusFilter,
          rewind: { ...initialRewind, showEventMarks: state.rewind.showEventMarks },
          shownLiveId: liveId,
          awaitingFirstFrame: state.shownLiveId !== null,
        };
      },
    },

    servedElsewhereChanged(state, action: PayloadAction<boolean>) {
      state.servedElsewhere = action.payload;
    },

    feedFilterChanged(state, action: PayloadAction<FeedFilter>) {
      state.feedFilter = action.payload;
      // The secondary filter's vocabulary depends on the chip (robots = status, alarms = severity), so
      // a previous value loses its meaning when the chip changes.
      state.statusFilter = null;
      // Opening the alarm lane counts as reading it; the badge clears here. During rewind the lane
      // shows the past, so the alarms raised since stay unread.
      if (action.payload === 'alarm' && state.rewind.mode === 'live') state.unreadAlarms = 0;
    },

    /** Stat cell click; pressing the same value again clears it. */
    statusFilterToggled(state, action: PayloadAction<string>) {
      state.statusFilter = state.statusFilter === action.payload ? null : action.payload;
    },

    /** "Mark all read": clears the badge and keeps the timeline. */
    alarmsAcknowledged(state) {
      state.unreadAlarms = 0;
    },

    /**
     * "Clear": empties the feed, the pages pulled from the server with it (the server's own list is
     * untouched). "Show more" starts over from the newest page.
     */
    timelineCleared(state) {
      state.timeline = [];
      state.opsMore = { ...initialOpsMore, initialized: state.opsMore.initialized };
      state.unreadAlarms = 0;
    },

    /** Clears the "show more" pages (on connect or date change). */
    opsMoreReset(state) {
      state.opsMore = { ...initialOpsMore };
    },

    /** Starts a "show more" request; the button prevents duplicates. */
    opsMoreLoading(state) {
      state.opsMore.loading = true;
      state.opsMore.error = null;
    },

    /**
     * A page of today's server list arrived (ADR-056). Appends older events to `older`, dedups
     * against the live `timeline` and existing `older`, and keeps them newest first on the wall
     * clock, as the day's list spans fleet runs whose sim clocks each start over. No `next_cursor`
     * means today's list is fully pulled (count and list match).
     *
     * `first` marks the newest page, read on connect and again after the connection was down. One
     * that reaches a row already held leaves the paging where it was; otherwise events lie between
     * the two, so paging goes on from the new page. Rows held are kept either way: the fleet that
     * answers after a pair switched over may not list them.
     */
    opsMorePageLoaded(
      state,
      action: PayloadAction<{ rows: FleetEvent[]; nextCursor: number | null; first?: boolean }>,
    ) {
      const { rows, nextCursor, first } = action.payload;
      const held = new Set(state.opsMore.older.map(timelineKey));
      const fresh = notHeld(rows, state.timeline, state.opsMore.older);
      state.opsMore.older = newestFirst(state.opsMore.older.concat(fresh), null);
      if (!first) state.opsMore.pulled = state.opsMore.older.length;
      if (!first || !rows.some((e) => held.has(timelineKey(e)))) {
        state.opsMore.nextCursor = nextCursor;
        state.opsMore.exhausted = nextCursor === null;
      }
      state.opsMore.initialized = true;
      state.opsMore.loading = false;
    },

    /** "Show more" failed or is not configured: the reason stands and the button stays for a retry. */
    opsMoreFailed(state, action: PayloadAction<string>) {
      state.opsMore.loading = false;
      state.opsMore.error = action.payload;
    },

    robotSelected(state, action: PayloadAction<string | null>) {
      state.selectedRobotId = action.payload;
    },

    // ── Live Rewind (ADR-042) ─────────────────────────────────────────

    rewindLoadStarted(state) {
      state.rewind.loading = true;
      state.rewind.error = null;
    },

    /**
     * Manifest arrived = rewind entered (ADR-042: entering needs the **shape** of the recording, not
     * frames). The track stands, **paused 6 s back from the right end** (or at the clicked track
     * point, moved to where the recording holds it). The frame window follows; `loading` covers the
     * gap.
     */
    rewindEntered(
      state,
      action: PayloadAction<{
        fromMs: number;
        toMs: number;
        spans: RecordedSpan[];
        liveRunId?: number | null;
        atMs?: number;
      }>,
    ) {
      const { fromMs, toMs, spans, liveRunId, atMs } = action.payload;
      const wanted = Math.min(toMs, Math.max(fromMs, atMs ?? toMs - REWIND_ENTRY_BACK_MS));
      state.rewind.windowStartMs = fromMs;
      state.rewind.windowEndMs = toMs;
      state.rewind.spans = spans;
      state.rewind.liveRunId = liveRunId ?? null;
      state.rewind.atSpanEnd = false;
      state.rewind.playheadMs = playableAt(spans, wanted) ?? wanted;
      state.rewind.frames = [];
      state.rewind.events = [];
      state.rewind.mode = 'paused';
    },

    /**
     * Window loaded: replaces the buffer around the playhead wholesale. An empty window is not an
     * error; nothing was recorded in that range (a paused sim leaves no frames), and the screen shows
     * the nearest frame.
     *
     * A window that lands late is dropped: once back in live it would stand as the buffer the next
     * entry starts from, and one read from another run than the playhead is in now would show that
     * run's robots. Dropping it empties the buffer, so the player fetches again for where it is.
     */
    rewindWindowLoaded(state, action: PayloadAction<RewindWindow & { runId?: number | null }>) {
      if (state.rewind.mode === 'live') return;
      const { frames, events, runId } = action.payload;
      const playingRun = spanAt(state.rewind.spans, state.rewind.playheadMs)?.runId ?? null;
      if (runId != null && playingRun !== null && runId !== playingRun) {
        state.rewind.frames = [];
        state.rewind.events = [];
        state.rewind.loading = true;
        return;
      }
      state.rewind.loading = false;
      state.rewind.frames = frames;
      state.rewind.events = events;
    },

    rewindLoadFailed(state, action: PayloadAction<RewindError>) {
      state.rewind.loading = false;
      state.rewind.error = action.payload;
    },

    /**
     * Scrubbing or an event marker click: clamped into the timeline, and playback continues if it was
     * playing. **Within 1 s of the right end it snaps to live**; keeping less than a second of past in
     * rewind mode would only make the mode signal loud while the screen equals live. Scrubbing outside
     * the buffer is not blocked here; the player fetches the window. A point where nothing was
     * recorded moves to the start of the next recorded stretch.
     */
    rewindScrubbed(state, action: PayloadAction<number>) {
      if (state.rewind.windowEndMs === 0) return;
      const { windowStartMs, windowEndMs, spans } = state.rewind;
      if (action.payload >= windowEndMs - REWIND_LIVE_SNAP_MS) {
        resetRewind(state);
        return;
      }
      const clamped = Math.min(windowEndMs, Math.max(windowStartMs, action.payload));
      state.rewind.playheadMs = playableAt(spans, clamped) ?? clamped;
      state.rewind.atSpanEnd = false;
      if (state.rewind.mode === 'live') state.rewind.mode = 'paused';
    },

    /**
     * Play / pause. Pressing play at the right end resumes there, not from the start; pressing it
     * where playback paused at a stretch's end starts the next stretch, or returns to live when
     * nothing was recorded after it.
     */
    rewindModeSet(state, action: PayloadAction<'paused' | 'playing'>) {
      if (state.rewind.windowEndMs === 0) return;
      if (action.payload === 'playing' && state.rewind.atSpanEnd) {
        const next = state.rewind.spans.find((s) => s.fromMs > state.rewind.playheadMs);
        if (!next) {
          resetRewind(state);
          return;
        }
        state.rewind.playheadMs = next.fromMs;
        state.rewind.atSpanEnd = false;
      }
      state.rewind.mode = action.payload;
    },

    rewindSpeedSet(state, action: PayloadAction<RewindSpeed>) {
      state.rewind.speed = action.payload;
    },

    /**
     * Playback tick: advances by elapsed real time (ms) times speed. **Reaching the right end returns
     * to live automatically**: playback caught up with "now", and live already holds the latest frame.
     * Reaching the end of any stretch but the one still recording **pauses there**: a run ended or
     * the recording broke off, and playing on through the empty time would show no frame at all.
     */
    rewindAdvanced(state, action: PayloadAction<number>) {
      if (state.rewind.mode !== 'playing') return;
      const { playheadMs, spans, windowEndMs, liveRunId } = state.rewind;
      const next = playheadMs + action.payload * state.rewind.speed;
      if (next >= windowEndMs) {
        resetRewind(state);
        return;
      }
      const span = spanAt(spans, playheadMs);
      const runsIntoLive = span !== null && span.runId === liveRunId && !spans.some((s) => s.fromMs > span.toMs);
      if (span && !runsIntoLive && next > span.toMs) {
        state.rewind.playheadMs = span.toMs;
        state.rewind.mode = 'paused';
        state.rewind.atSpanEnd = true;
        return;
      }
      state.rewind.playheadMs = next;
    },

    /** Returns to live: drops the window and switches the display source back to the fanout. */
    rewindExited(state) {
      resetRewind(state);
    },

    /** Shows or hides timeline event markers. */
    rewindEventMarksToggled(state) {
      state.rewind.showEventMarks = !state.rewind.showEventMarks;
    },
  },
  extraReducers: (builder) => {
    // A shared console signs the next person in without a page reload, so nothing the last
    // session received may stay on screen or in an export, view choices included.
    builder.addCase(loggedOut, () => initialState);
  },
});

export const {
  fleetUpdateReceived,
  seedPoseSet,
  seedPoseCleared,
  connectionStatusChanged,
  fleetReached,
  liveViewChanged,
  servedElsewhereChanged,
  feedFilterChanged,
  statusFilterToggled,
  alarmsAcknowledged,
  timelineCleared,
  opsMoreReset,
  opsMoreLoading,
  opsMorePageLoaded,
  opsMoreFailed,
  robotSelected,
  rewindLoadStarted,
  rewindEntered,
  rewindWindowLoaded,
  rewindLoadFailed,
  rewindScrubbed,
  rewindModeSet,
  rewindSpeedSet,
  rewindAdvanced,
  rewindExited,
  rewindEventMarksToggled,
} = fleetSlice.actions;

export default fleetSlice.reducer;

// --- Selectors ---------------------------------------------------------------
// A minimal shape that knows only the fleet slice, avoiding a circular RootState reference.

type FleetSliceRoot = { fleet: FleetState };

export const robotsSelectors = robotsAdapter.getSelectors(
  (state: FleetSliceRoot) => state.fleet.robots,
);

/**
 * Whether the screen shows the past: the one test every part of it reads, for what it draws and for
 * whether a person may act on the live fleet from it. A missing {@link rewindFrame} is no such test:
 * during rewind there is none while the first window is on its way or where nothing was recorded.
 */
export function isRewinding(state: FleetSliceRoot): boolean {
  return state.fleet.rewind.mode !== 'live';
}

/**
 * Frame the screen reads during rewind; null in `live` mode (the display source is the fanout), and
 * while there is none to show (see {@link isRewinding}).
 * Derived by a selector so playback ticks never copy frames into the store.
 */
export function rewindFrame(state: FleetSliceRoot): RewindFrame | null {
  const { rewind } = state.fleet;
  if (rewind.mode === 'live') return null;
  return frameAtWall(rewind.frames, rewind.playheadMs);
}

/** Displayed pose: measured first, otherwise the manual seed. */
export function displayPose(robot: Robot): Pose | null {
  return robot.livePose ?? robot.seedPose;
}

/** Where the displayed pose comes from. */
export function poseSource(robot: Robot): PoseSource {
  if (robot.livePose) return 'live';
  if (robot.seedPose) return 'seed';
  return 'unknown';
}

/** Robot display name: serial first, otherwise the first 8 characters of the runtime id. */
export function robotLabel(robot: Pick<Robot, 'robotId' | 'serialNumber'>): string {
  return robot.serialNumber ?? robot.robotId.slice(0, 8);
}

/** Battery percent to tone; unknown counts as fine (no invented danger). */
export function batteryTone(percent: number | null): 'success' | 'warning' | 'error' {
  if (percent === null || percent >= 40) return 'success';
  return percent >= 20 ? 'warning' : 'error';
}

/**
 * Alarm severity bucket: the server sends the origin's vocabulary (`Emergency`, `Critical`,
 * `Warning`, ...), while the operator filters by three levels.
 */
export type Severity = 'critical' | 'warning' | 'info';

export function severityOf(event: FleetEvent): Severity {
  // An end carries the grade of what ended, which its words need, and is no danger itself.
  return ENDS.has(event.kind) ? 'info' : severityOfGrade(event.severity);
}

/** The same three-level fold for a raw grade, as a standing alarm or a per-grade count carries it. */
export function severityOfGrade(grade: string | null | undefined): Severity {
  const raw = (grade ?? '').toLowerCase();
  if (raw === 'danger' || raw === 'emergency' || raw === 'critical') return 'critical';
  if (raw === 'warning') return 'warning';
  return 'info';
}

/** Alarm lane events that tell of an end: an alarm cleared, an emergency stop let go of or resumed. */
const ENDS: ReadonlySet<string> = new Set(['AlarmCleared', 'EstopReleased', 'EstopResumed']);

/**
 * Whether an event counts as an alarm: an Alarm lane event that does not tell of an end (ADR-054).
 * An end stays in the lane as history, but the badge, the strip and the severity counts leave it out.
 */
export function isRaisedAlarm(event: FleetEvent): boolean {
  return event.category === 'Alarm' && !ENDS.has(event.kind);
}

/**
 * Standing active alarms (ADR-054), the source of the active alarms panel. A different axis
 * from the transient alarms of the timeline lane; a resolved alarm leaves with the next frame.
 */
export function selectActiveAlarms(state: FleetSliceRoot): AlarmLive[] {
  return state.fleet.alarms;
}

/**
 * Alarm grade rank (`AlarmGrade`); higher is more urgent, used to order alarms from the top.
 * The server's vocabulary as is; unknown values rank lowest (0). `Critical` ranks above `Emergency`
 * (maintenance needed, no automatic recovery; ADR-054).
 */
export function alarmGradeRank(grade: string | null | undefined): number {
  switch (grade) {
    case 'Critical':
      return 5;
    case 'Emergency':
      return 4;
    case 'Danger':
      return 3;
    case 'Warning':
      return 2;
    case 'Caution':
      return 1;
    default:
      return 0; // None, undefined or unknown
  }
}

/** Folds the server's mission `state` names into active or not. */
export function missionIsActive(mission: MissionLive): boolean {
  return mission.state.toLowerCase().startsWith('running');
}

/** Orders not finished yet, which the operations panel counts. */
export function orderIsOpen(order: OrderLive): boolean {
  const state = order.state.toLowerCase();
  return state === 'received' || state === 'processing';
}

/**
 * Whether an open order stands waiting for a robot: it has no mission yet, or one of its missions
 * (`waiting` = ids of the missions the fleet says wait for one) has a task no robot has taken.
 * `Processing` alone does not mean a robot took it: the fleet turns an order into missions the
 * moment it takes it in, before any robot is chosen.
 */
export function orderWaitsForRobot(order: OrderLive, waiting: ReadonlySet<string>): boolean {
  if (order.state.toLowerCase() === 'received') return true;
  return order.mission_ids.some((id) => waiting.has(id));
}

/**
 * Events passing the selected chip (and the secondary filter from the stat cells). `all` also
 * includes System.
 */
export function filterTimeline(
  timeline: FleetEvent[],
  filter: FeedFilter,
  statusFilter: string | null = null,
): FleetEvent[] {
  const lane = filter === 'all' ? timeline : timeline.filter((e) => e.category === FILTER_CATEGORY[filter]);
  if (!statusFilter) return lane;
  if (filter === 'alarm') return lane.filter((e) => isRaisedAlarm(e) && severityOf(e) === statusFilter);
  return lane;
}

/** Robots kept in the roster: only the chosen status when a stat cell narrowed it. */
export function filterRoster(robots: Robot[], statusFilter: string | null): Robot[] {
  if (!statusFilter) return robots;
  return robots.filter((robot) => robot.status === statusFilter);
}
