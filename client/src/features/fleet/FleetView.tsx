import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  Autocomplete,
  Box,
  Chip,
  Paper,
  Stack,
  TextField,
  Typography,
} from '@mui/material';
import { visuallyHidden } from '@mui/utils';
import { useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { currentAuthToken } from '../../api/client';
import type { EquipmentLiveState, RobotMarker, ZoneOccupancy } from '../layout/LayoutCanvas';
import FleetMap from './FleetMap';
import OperationsPanel from './OperationsPanel';
import OrderDialog from './OrderDialog';
import RetentionSettings from './RetentionSettings';
import {
  alarmsAcknowledged,
  displayPose,
  feedFilterChanged,
  filterRoster,
  filterTimeline,
  matchRobot,
  poseSource,
  rewindAdvanced,
  rewindEventMarksToggled,
  rewindExited,
  rewindFrame,
  rewindLoadFailed,
  rewindLoadStarted,
  rewindEntered,
  rewindModeSet,
  rewindScrubbed,
  rewindSpeedSet,
  rewindWindowLoaded,
  robotLabel,
  robotSelected,
  robotsSelectors,
  statusFilterToggled,
  seedPoseCleared,
  seedPoseSet,
  timelineCleared,
  timelineSeeded,
  opsCountsLoaded,
  opsMoreReset,
  opsMoreLoading,
  opsMorePageLoaded,
  opsMoreFailed,
  TIMELINE_LIMIT,
  type FeedFilter,
  type RewindSpeed,
} from './fleetSlice';
import { computeFleetKpi, recentAlarms } from './fleetKpi';
import KpiStrip from './KpiStrip';
import {
  fetchHeldMissions,
  resumeHeldMission,
  settleHeldMission,
  type HeldMission,
  type SettleOutcome,
} from './heldApi';
import { hasRobot, oldestHeldMinutes } from './heldText';
import WorldSwapBand from './WorldSwapBand';
import { fetchWorldStatus, withdrawWorld, type WorldSwapStatus } from './worldApi';
import { fetchFleetRunStatus, type FleetRunStatus } from './fleetRunApi';
import { opsPanelCollapseToggled } from '../ui/uiSlice';
import {
  fetchRewindManifest,
  fetchRewindWindow,
  frameAt,
  localClock,
  rewindClock,
  rewindUrlFrom,
  timelineFromManifest,
} from './fleetRewind';
import RewindBar, { RewindModeOverlay } from './RewindBar';
import { activeFleetWsUrl, connectFleetSocket, FLEET_WS_URLS } from './fleetSocket';
import {
  timelineBaseFrom,
  fetchTimelineSummary,
  fetchTimelineThroughput,
  fetchTimelineList,
  foldSeverityCounts,
  opsRowToEvent,
} from './fleetOpsHistory';
import { useLiveSolutions } from './useLiveSolutions';
import { useSeedPoses } from './useSeedPoses';
import { robotTopAlarm } from './robotStatus';
import { toRobotStatus, type ConnectionStatus, type Pose, type Robot, type TimelineThroughput } from './fleetTypes';
import { fs } from '../../theme/tokens';

const CONN_DOT: Record<ConnectionStatus, string> = {
  connected: 'success.main',
  connecting: 'warning.main',
  disconnected: 'text.disabled',
};

/**
 * Monitoring view: live selector, real-time map and operations panel.
 *
 * Map and panel read **the same WS frame**: robots as current state in both, events as a time axis
 * in the panel only. Parsing a frame twice or keeping two copies of state would let a robot's map
 * color and its roster chip disagree for a moment.
 */
export default function FleetView() {
  const { t } = useTranslation('fleet');
  const dispatch = useAppDispatch();
  const robots = useAppSelector(robotsSelectors.selectAll);
  const connectionStatus = useAppSelector((s) => s.fleet.connectionStatus);
  const simTimeMs = useAppSelector((s) => s.fleet.simTimeMs);
  const wallTimeMs = useAppSelector((s) => s.fleet.wallTimeMs);
  const timeline = useAppSelector((s) => s.fleet.timeline);
  const missions = useAppSelector((s) => s.fleet.missions);
  const orders = useAppSelector((s) => s.fleet.orders);
  const unreadAlarms = useAppSelector((s) => s.fleet.unreadAlarms);
  const feedFilter = useAppSelector((s) => s.fleet.feedFilter);
  const statusFilter = useAppSelector((s) => s.fleet.statusFilter);
  const selectedRobotId = useAppSelector((s) => s.fleet.selectedRobotId);
  const liveZones = useAppSelector((s) => s.fleet.zones);
  const liveChargers = useAppSelector((s) => s.fleet.chargers);
  const liveAlarms = useAppSelector((s) => s.fleet.alarms);
  const opsCounts = useAppSelector((s) => s.fleet.opsCounts);
  const opsMore = useAppSelector((s) => s.fleet.opsMore);
  const rewind = useAppSelector((s) => s.fleet.rewind);
  // Display source during rewind; null when live (the fanout as is).
  const frame = useAppSelector(rewindFrame);

  // `/fleet?robot=<id|serial>` is where master data's "operations" deep link lands. Master data
  // passes the serial, links inside monitoring pass the runtime id, so both are accepted.
  const [searchParams] = useSearchParams();
  const focusKey = searchParams.get('robot');

  const { lives } = useLiveSolutions();
  // The live solution the operator picked. With no pick, or when the picked one leaves the list, it
  // falls back to the first entry: monitoring is the default view after login, not a place to pick
  // every time. Derived, so no effect syncs it.
  const [pickedId, setPickedId] = useState<string | null>(null);
  const live = lives.find((l) => l.id === pickedId) ?? lives[0] ?? null;

  // "Add order" opens the order dialog; on success a one-line notice appears above the operations panel.
  const [orderOpen, setOrderOpen] = useState(false);
  const [orderNotice, setOrderNotice] = useState<string | null>(null);
  // The rewind bar's gear opens the retention settings dialog (ADR-056).
  const [retentionOpen, setRetentionOpen] = useState(false);

  // WS subscription: connect **only when there is a live solution to monitor**.
  //
  // The live selector decides which Fleet to monitor, but the WS address is still a fixed constant,
  // so a live connection without a live solution would make the screen contradict itself ("no live
  // solution running" next to "connected, 2 robots"). The contract has no per-solution Fleet address
  // yet (a single Fleet is assumed), so for now the contradiction is avoided by not connecting when
  // there is nothing to monitor.
  //
  // The token is passed as a **supplier**, not a value: the socket refreshes and reconnects on
  // expiry by itself, and a token captured at connect time would get the reconnect rejected again.
  useEffect(() => {
    if (!live) return undefined;
    return connectFleetSocket(dispatch, FLEET_WS_URLS, currentAuthToken);
  }, [dispatch, live]);

  // The deep link target resolves against arrived frames; null until the robot shows up.
  const focusRobot = useMemo(() => matchRobot(robots, focusKey), [robots, focusKey]);
  useEffect(() => {
    if (focusRobot) dispatch(robotSelected(focusRobot.robotId));
  }, [focusRobot, dispatch]);

  // Loads stored initial poses, including seeds set in master data.
  const seedStore = useSeedPoses(Boolean(live));

  // Joined by serial. Frames may arrive before seeds or after, so they are applied once both are
  // present, and skipped when unchanged; dispatching on every 5 Hz frame would keep the store churning.
  useEffect(() => {
    if (seedStore.entries.size === 0) return;
    for (const robot of robots) {
      const serial = robot.serialNumber;
      if (!serial) continue;
      const stored = seedStore.entries.get(serial)?.pose ?? null;
      if (stored === null) continue;
      const current = robot.seedPose;
      if (current && current.x === stored.x && current.y === stored.y && current.theta === stored.theta) {
        continue;
      }
      dispatch(seedPoseSet({ robotId: robot.robotId, pose: stored }));
    }
  }, [robots, seedStore.entries, dispatch]);

  // ── Live Rewind ──────────────────────────────────────────────────
  //
  // During rewind every live surface (markers, roster, zones, chargers, missions, feed) reads the
  // **replayed frame** instead of the live entities. Live frames keep arriving and update the
  // entities, but they are not the display source, so the screen stays still, and returning to live
  // only switches the source back and resyncs to the latest at once.
  const rewindTrail = useMemo<Array<[number, number]>>(() => {
    if (!frame || !selectedRobotId) return [];
    // Retrace the measured positions from the window's frames up to the playhead (selected robot
    // only), with the same minimum-step filter as the live trail.
    const points: Array<[number, number]> = [];
    for (const past of rewind.frames) {
      if (past.t > rewind.playheadMs) break;
      const robot = past.update.robots.find((r) => r.robot_id === selectedRobotId);
      if (!robot?.localized) continue;
      const last = points[points.length - 1];
      if (last && (robot.x - last[0]) ** 2 + (robot.y - last[1]) ** 2 < 0.15 ** 2) continue;
      points.push([robot.x, robot.y]);
    }
    return points.length > 1 ? points : [];
  }, [frame, selectedRobotId, rewind.frames, rewind.playheadMs]);

  const rewindRobots = useMemo<Robot[]>(() => {
    if (!frame) return [];
    return frame.update.robots.map((r) => ({
      robotId: r.robot_id,
      serialNumber: r.serial_number ?? null,
      livePose: r.localized ? { x: r.x, y: r.y, theta: r.theta } : null,
      seedPose: null,
      lastFrameMs: frame.t,
      status: toRobotStatus(r.status),
      battery: r.battery,
      velocity: typeof r.velocity === 'number' ? r.velocity : null,
      mode: r.mode,
      currentTask: r.current_task ?? null,
      route: Array.isArray(r.route) ? r.route : [],
      trail: r.robot_id === selectedRobotId ? rewindTrail : [],
    }));
  }, [frame, selectedRobotId, rewindTrail]);

  const displayRobots = frame ? rewindRobots : robots;
  const displayZones = frame ? frame.update.zones : liveZones;
  const displayChargers = frame ? frame.update.chargers : liveChargers;
  const displayMissions = frame ? frame.update.missions : missions;
  // During rewind orders also come from that moment's frame. Windows recorded before frames carried
  // `orders` have none, so they fold to an empty array.
  const displayOrders = frame ? (frame.update.orders ?? []) : orders;
  // Standing active alarms, the source of the alarm tab's "active" filter. Rewind frames recorded
  // before the split may lack them, so they fold to an empty array.
  const displayAlarms = useMemo(
    () => (frame ? (frame.update.alarms ?? []) : liveAlarms),
    [frame, liveAlarms],
  );

  // Rewind feed: events up to the playhead, newest first. The rest becomes the number in the
  // "not happened yet" (hidden-ahead) banner.
  const rewindPast = useMemo(
    () => (frame ? rewind.events.filter((e) => e.sim_time_ms <= rewind.playheadMs) : null),
    [frame, rewind.events, rewind.playheadMs],
  );
  const displayTimeline = useMemo(
    // Same cap as live: a rewind window holds hundreds of events, and rendering all of them would
    // make the feed heavy (the feed shows recent ones; the timeline bar anchors the time axis).
    // When live, older events of today pulled by "show more" follow (ADR-056), newest first; once
    // everything is pulled, count and list match.
    () =>
      rewindPast
        ? [...rewindPast.slice(-TIMELINE_LIMIT)].reverse()
        : opsMore.older.length === 0
          ? timeline
          : [...timeline, ...opsMore.older].sort((a, b) => b.sim_time_ms - a.sim_time_ms),
    [rewindPast, timeline, opsMore.older],
  );
  const hiddenAhead = rewindPast ? rewind.events.length - rewindPast.length : 0;

  /**
   * Sim time to wall-clock epoch ms. During rewind the replayed frame's recorded time is the anchor,
   * when live the latest frame (the offset assumes 1x, a display approximation). Null for old frames
   * without a wall clock; labels then fall back to the sim clock.
   */
  const toWall = useCallback(
    (simMs: number): number | null => {
      if (rewind.frames.length > 0) {
        const anchor = frameAt(rewind.frames, simMs);
        const wall = anchor?.update.wall_time_ms;
        if (anchor && typeof wall === 'number' && wall > 0) return wall + (simMs - anchor.t);
      }
      if (wallTimeMs !== null && simTimeMs !== null) return wallTimeMs + (simMs - simTimeMs);
      return null;
    },
    [rewind.frames, wallTimeMs, simTimeMs],
  );

  /** Playhead label: local wall time first, otherwise the sim clock. */
  const playClock = useMemo(() => {
    if (!frame) return null;
    const wall = toWall(rewind.playheadMs);
    return wall !== null ? localClock(wall) : rewindClock(rewind.playheadMs);
  }, [frame, toWall, rewind.playheadMs]);

  // Of a redundant pair, the fleet the socket reached.
  const fleetWsUrl = useAppSelector((s) => s.fleet.fleetWsUrl) ?? activeFleetWsUrl();
  const rewindUrl = useMemo(() => rewindUrlFrom(fleetWsUrl), [fleetWsUrl]);
  // Window length in seconds from the manifest, used exactly as the server states it.
  const rewindSpanSecs = useRef(30);
  const simTimeRef = useRef(simTimeMs);
  useEffect(() => {
    simTimeRef.current = simTimeMs;
  }, [simTimeMs]);

  // Seed the timeline **once** on connect with the real recorded history. Once the first frame
  // sets the sim time, the recorded window reaching `max_span` back from it is loaded, so alarms from
  // before connecting also reach the counts and the rewind markers; the reducer does not raise the
  // badge. A 503 (recording not configured) or any other failure passes silently: seeding is an
  // extra, not an error path.
  const seededRef = useRef(false);
  useEffect(() => {
    if (!live) {
      seededRef.current = false; // A different live solution seeds again on the next connection.
      return;
    }
    if (seededRef.current || simTimeMs === null) return;
    seededRef.current = true;
    const token = currentAuthToken();
    if (!token) return;
    const atMs = simTimeMs;
    fetchRewindManifest(rewindUrl, token)
      .then((manifest) => fetchRewindWindow(rewindUrl, token, atMs, manifest.max_span_secs))
      .then((window) => dispatch(timelineSeeded(window.events)))
      .catch(() => {
        // Recording not configured (503) and the like: skip silently.
      });
  }, [live, simTimeMs, rewindUrl, dispatch]);

  // Today's critical / warning / info counts come from the server aggregate (ADR-056). The window
  // is a calendar day, so nothing accumulates over the session. Fetched once on connect and every
  // 15 s; on 503 or failure `null` (the panel falls back to counting the capped timeline). "Today" is
  // wall-clock based, so it does not wait for the sim time.
  const opsBase = useMemo(() => timelineBaseFrom(fleetWsUrl), [fleetWsUrl]);
  // Time-window KPI (today's completions): a server aggregate, unlike instantaneous KPIs, so the
  // strip carries it separately. Its window is the calendar day, so it is live-only (independent of
  // rewind scrubbing) and refreshes on the same 15 s cycle.
  const [throughput, setThroughput] = useState<TimelineThroughput | null>(null);
  // Missions held because their robot may carry the payload (TASK-169). Current state only, refreshed
  // on the same cycle; `null` = not received (or the server has no such surface), which hides it.
  const [held, setHeld] = useState<HeldMission[] | null>(null);
  // A reserved world swap and what it waits on (ADR-039 Amendment 4); null = none known.
  const [world, setWorld] = useState<WorldSwapStatus | null>(null);
  // Where the fleet run stands (TASK-193): while it stops it refuses new orders.
  const [runPhase, setRunPhase] = useState<FleetRunStatus['phase'] | null>(null);
  // Periodic and alarm-triggered refreshes may overlap; a late response to an earlier request would
  // overwrite newer counts, so each request is numbered and only the latest is applied.
  const opsSeqRef = useRef(0);
  const refreshOpsCounts = useCallback(() => {
    const token = currentAuthToken();
    if (!token) return;
    const seq = ++opsSeqRef.current;
    const stale = () => seq !== opsSeqRef.current;
    fetchTimelineSummary(opsBase, token)
      .then((summary) => {
        if (!stale()) dispatch(opsCountsLoaded(foldSeverityCounts(summary)));
      })
      .catch(() => {
        if (!stale()) dispatch(opsCountsLoaded(null));
      });
    fetchTimelineThroughput(opsBase, token)
      .then((next) => {
        if (!stale()) setThroughput(next);
      })
      .catch(() => {
        if (!stale()) setThroughput(null);
      });
    fetchHeldMissions(token)
      .then((next) => {
        if (!stale()) setHeld(next);
      })
      .catch(() => {
        if (!stale()) setHeld(null);
      });
    fetchWorldStatus(token)
      .then((next) => {
        if (!stale()) setWorld(next);
      })
      .catch(() => {
        if (!stale()) setWorld(null);
      });
    fetchFleetRunStatus(token)
      .then((next) => {
        if (!stale()) setRunPhase(next.phase);
      })
      .catch(() => {
        if (!stale()) setRunPhase(null);
      });
  }, [opsBase, dispatch]);
  useEffect(() => {
    if (!live) {
      // Bump the number to discard responses still in flight, so counts arriving after leaving live
      // cannot overwrite the cleared value.
      opsSeqRef.current += 1;
      dispatch(opsCountsLoaded(null));
      return undefined;
    }
    refreshOpsCounts();
    const timer = setInterval(refreshOpsCounts, 15_000);
    return () => clearInterval(timer);
  }, [live, refreshOpsCounts, dispatch]);
  // A new alarm (unread count rising) triggers an immediate recount instead of waiting 15 s.
  const prevUnreadRef = useRef(0);
  useEffect(() => {
    if (unreadAlarms > prevUnreadRef.current) refreshOpsCounts();
    prevUnreadRef.current = unreadAlarms;
  }, [unreadAlarms, refreshOpsCounts]);

  // "Show more" for today's list (ADR-056): pulls today's events older than `timeline` from server
  // pages. `nextCursor` is kept in a ref (no effect re-creation) to continue with the next page, and
  // `exhausted` is set once everything is pulled, when count and list match exactly.
  const opsCursorRef = useRef<number | null>(null);
  useEffect(() => {
    opsCursorRef.current = opsMore.nextCursor;
  }, [opsMore.nextCursor]);
  const loadMoreOps = useCallback(() => {
    const token = currentAuthToken();
    if (!token) return;
    dispatch(opsMoreLoading());
    fetchTimelineList(opsBase, token, {
      cursor: opsCursorRef.current ?? undefined,
      limit: 100,
    })
      .then((page) =>
        dispatch(
          opsMorePageLoaded({
            rows: page.rows.map(opsRowToEvent),
            nextCursor: page.next_cursor ?? null,
          }),
        ),
      )
      .catch(() => dispatch(opsMoreFailed()));
  }, [opsBase, dispatch]);
  // On connect, clear the pages and pull the first one once, to get a cursor and fill the gap
  // between the recent buffer and the server.
  useEffect(() => {
    if (!live) {
      dispatch(opsMoreReset());
    }
  }, [live, dispatch]);
  const opsInitRef = useRef(false);
  useEffect(() => {
    if (!live) {
      opsInitRef.current = false;
      return;
    }
    if (opsInitRef.current) return;
    opsInitRef.current = true;
    loadMoreOps();
  }, [live, loadMoreOps]);

  /**
   * Entering rewind needs only the manifest (ADR-042); once the timeline stands, the prefetch effect
   * below fills the frame window.
   */
  const enterRewind = useCallback(
    (atMs?: number) => {
      const token = currentAuthToken();
      if (!token) return;
      dispatch(rewindLoadStarted());
      fetchRewindManifest(rewindUrl, token)
        .then((manifest) => {
          rewindSpanSecs.current = manifest.default_span_secs;
          // Without a sealed segment yet (before the first rotation after startup), fall back to a display
          // window of the assumed live tail retention.
          const timeline = timelineFromManifest(manifest, simTimeRef.current, 600_000);
          if (!timeline) {
            dispatch(rewindLoadFailed('unavailable'));
            return;
          }
          dispatch(rewindEntered({ fromMs: timeline.fromMs, toMs: timeline.toMs, atMs }));
        })
        .catch((error: unknown) => {
          const unavailable = error instanceof Error && error.message === 'rewind:503';
          dispatch(rewindLoadFailed(unavailable ? 'unavailable' : 'error'));
        });
    },
    [dispatch, rewindUrl],
  );

  /**
   * Player prefetch: when the playhead leaves the buffer or the lead ahead of it runs thin, fetch
   * the window around the playhead and replace the buffer wholesale (the server seeks). A repeat
   * request for the same start is filtered by key, so a recording gap (a paused stretch) returning
   * empty responses does not cause endless refetching.
   */
  const windowFetchRef = useRef<{ key: number; inFlight: boolean }>({ key: -1, inFlight: false });
  useEffect(() => {
    if (rewind.mode === 'live') {
      windowFetchRef.current = { key: -1, inFlight: false };
      return;
    }
    const { frames, playheadMs, windowStartMs, windowEndMs } = rewind;
    const spanMs = rewindSpanSecs.current * 1_000;
    const bufferFrom = frames.length > 0 ? frames[0].t : null;
    const bufferTo = frames.length > 0 ? frames[frames.length - 1].t : null;
    // When the buffer reaches the recording's right end there is nothing more ahead to fetch.
    const atEdge = bufferTo !== null && bufferTo >= windowEndMs - 1_000;
    const margin = Math.min(10_000, spanMs / 3);
    const covered =
      bufferFrom !== null &&
      playheadMs >= bufferFrom &&
      (atEdge || (bufferTo !== null && playheadMs + margin <= bufferTo));
    if (covered || windowFetchRef.current.inFlight) return;
    // The frame just before the playhead is the anchor; a 5 s pre-roll also covers scrubbing backward.
    const at = Math.max(windowStartMs, playheadMs - 5_000);
    const key = Math.floor(at / 1_000);
    if (windowFetchRef.current.key === key) return;
    const token = currentAuthToken();
    if (!token) return;
    windowFetchRef.current = { key, inFlight: true };
    fetchRewindWindow(rewindUrl, token, at, rewindSpanSecs.current)
      .then((window) => {
        windowFetchRef.current.inFlight = false;
        dispatch(rewindWindowLoaded(window));
      })
      .catch((error: unknown) => {
        windowFetchRef.current.inFlight = false;
        const unavailable = error instanceof Error && error.message === 'rewind:503';
        dispatch(rewindLoadFailed(unavailable ? 'unavailable' : 'error'));
      });
  }, [rewind, rewindUrl, dispatch]);

  // Playback driver: 250 ms ticks; the reducer applies the speed factor.
  useEffect(() => {
    if (rewind.mode !== 'playing') return undefined;
    const timer = setInterval(() => dispatch(rewindAdvanced(250)), 250);
    return () => clearInterval(timer);
  }, [rewind.mode, dispatch]);

  // Map markers: only robots with a displayed pose (source !== 'unknown' narrows to 'live' | 'seed').
  // Held missions are current state, not recorded for rewind: live only. Their robots are locked,
  // which the roster, the popup and the map all read from this one map.
  const liveHeld = frame || !live ? null : held;
  const heldByRobot = useMemo(
    () => new Map((liveHeld ?? []).filter(hasRobot).map((row) => [row.robot_id, row])),
    [liveHeld],
  );

  const markers = useMemo<RobotMarker[]>(
    () =>
      displayRobots.flatMap((robot) => {
        const pose = displayPose(robot);
        const source = poseSource(robot);
        if (!pose || source === 'unknown') return [];
        return [
          {
            robotId: robot.robotId,
            label: robotLabel(robot),
            x: pose.x,
            y: pose.y,
            theta: pose.theta,
            source,
            status: robot.status,
            // Effective value carried by the frame (ADR-068). `undefined` is a rewind segment recorded
            // before this field existed and reads as enabled.
            inService: robot.enabled !== false,
            payloadHold: heldByRobot.has(robot.robotId),
          },
        ];
      }),
    [displayRobots, heldByRobot],
  );

  // Full state for the popup; markers carry only what drawing needs, so they lack battery and mode.
  const selectedRobot = useMemo(
    () => displayRobots.find((r) => r.robotId === selectedRobotId) ?? null,
    [displayRobots, selectedRobotId],
  );
  const selectedRobotAlarm = useMemo(
    () => (selectedRobot ? robotTopAlarm(displayAlarms, selectedRobot.robotId) : null),
    [displayAlarms, selectedRobot],
  );

  // Zone occupancy: resolves the frame's robot ids to display names (serial first) and builds the
  // occupancy chip text here. Occupants win over reservations when a zone has both; presence is the
  // more urgent fact for the operator.
  const zoneStates = useMemo<Record<string, ZoneOccupancy>>(() => {
    const nameOf = (id: string) => {
      const robot = displayRobots.find((r) => r.robotId === id);
      return robot?.serialNumber ?? id.slice(0, 8);
    };
    const out: Record<string, ZoneOccupancy> = {};
    for (const zone of displayZones) {
      const occupied = zone.occupants.length > 0;
      const ids = occupied ? zone.occupants : zone.reserved;
      if (ids.length === 0) continue;
      out[zone.zone_id] = {
        kind: occupied ? 'occupied' : 'reserved',
        label: t(`zoneState.${occupied ? 'occupied' : 'reserved'}`, {
          names: ids.map(nameOf).join(' · '),
        }),
      };
    }
    return out;
  }, [displayZones, displayRobots, t]);

  // Equipment (charger) state: maps the server's `ChargerStatus` vocabulary to canvas visual states.
  const equipmentStates = useMemo<Record<string, EquipmentLiveState>>(() => {
    const kind: Record<string, EquipmentLiveState> = {
      Charging: 'inUse',
      Reserved: 'reserved',
      Available: 'available',
      Fault: 'fault',
      Offline: 'offline',
    };
    const out: Record<string, EquipmentLiveState> = {};
    for (const charger of displayChargers) {
      out[charger.charger_id] = kind[charger.status] ?? 'offline';
    }
    return out;
  }, [displayChargers]);

  const visibleEvents = useMemo(
    () => filterTimeline(displayTimeline, feedFilter, statusFilter),
    [displayTimeline, feedFilter, statusFilter],
  );
  const visibleRobots = useMemo(
    () => filterRoster(displayRobots, statusFilter),
    [displayRobots, statusFilter],
  );

  // ── Header KPI and alarm strip ─────────────────────────────────────
  //
  // It also reads the `display*` values during rewind, so the strip shows that moment's values for
  // free, because there is a single display source.
  const opsPanelCollapsed = useAppSelector((s) => s.ui.opsPanelCollapsed);
  const kpi = useMemo(
    () => computeFleetKpi(displayRobots, displayMissions, displayZones, displayChargers),
    [displayRobots, displayMissions, displayZones, displayChargers],
  );
  // The alarms' "now" is the latest frame when live and the playhead during rewind.
  const stripNowMs = frame ? rewind.playheadMs : simTimeMs;
  const stripAlarms = useMemo(
    () => recentAlarms(displayTimeline, stripNowMs),
    [displayTimeline, stripNowMs],
  );
  const stripTimeOf = useCallback(
    (simMs: number) => {
      const wall = toWall(simMs);
      return wall !== null ? localClock(wall) : `${(simMs / 1000).toFixed(1)}s`;
    },
    [toWall],
  );
  const stripRobotName = useCallback(
    (robotId: string) => displayRobots.find((r) => r.robotId === robotId)?.serialNumber ?? null,
    [displayRobots],
  );

  // ── Setting the initial pose ──────────────────────────────────────
  //
  // The gesture is two clicks: the first sets the position, the second the **heading**. The angle is
  // not typed as a number because radians or degrees would have to be converted mentally while
  // looking at the map, and a second click rather than a drag keeps the wiring simple since it does
  // not collide with OpenLayers' pan gesture.
  const [seeding, setSeeding] = useState<{ robotId: string; label: string; anchor: Pose | null } | null>(null);
  const [seedError, setSeedError] = useState<string | null>(null);

  const startSeeding = useCallback(() => {
    if (!selectedRobot) return;
    setSeedError(null);
    setSeeding({
      robotId: selectedRobot.robotId,
      label: robotLabel(selectedRobot),
      anchor: null,
    });
  }, [selectedRobot]);

  const cancelSeeding = useCallback(() => setSeeding(null), []);

  // Seeds are saved by serial, the only key linking master data's robot instance to the runtime
  // robot. A robot without a serial has nowhere to store one.
  const persistSeed = useCallback(
    async (robotId: string, pose: Pose | null) => {
      const robot = robots.find((r) => r.robotId === robotId);
      const serial = robot?.serialNumber ?? null;
      if (!serial) {
        setSeedError(t('seed.error.noSerial'));
        return;
      }
      const ok = await seedStore.save(serial, pose);
      if (!ok) {
        setSeedError(
          seedStore.error?.startsWith('unregistered:')
            ? t('seed.error.unregistered', { serial })
            : t('seed.error.saveFailed'),
        );
      }
    },
    [robots, seedStore, t],
  );

  const handleSeedPoint = useCallback(
    (x: number, y: number) => {
      if (!seeding) return;
      if (!seeding.anchor) {
        setSeeding({ ...seeding, anchor: { x, y, theta: 0 } });
        return;
      }
      // Second click = heading. Clicking the same spot again leaves the angle undefined, so it is set
      // to 0 (east) and the gesture ends, which beats leaving it stuck.
      const dx = x - seeding.anchor.x;
      const dy = y - seeding.anchor.y;
      const theta = dx === 0 && dy === 0 ? 0 : Math.atan2(dy, dx);
      const pose: Pose = { x: seeding.anchor.x, y: seeding.anchor.y, theta };
      // State updates and side effects happen **outside the updater**. A setState updater must be pure,
      // and React calls it twice in development: saving inside it would send the PUT twice, and the
      // later one would fail with 412 on the ETag the first just made stale.
      setSeeding(null);
      dispatch(seedPoseSet({ robotId: seeding.robotId, pose }));
      void persistSeed(seeding.robotId, pose);
    },
    [seeding, dispatch, persistSeed],
  );

  const handleClearSeed = useCallback(() => {
    if (!selectedRobot) return;
    dispatch(seedPoseCleared({ robotId: selectedRobot.robotId }));
    void persistSeed(selectedRobot.robotId, null);
  }, [dispatch, persistSeed, selectedRobot]);

  const handleSelectRobot = useCallback(
    (robotId: string | null) => dispatch(robotSelected(robotId)),
    [dispatch],
  );
  const handleStatusFilter = useCallback(
    (value: string) => dispatch(statusFilterToggled(value)),
    [dispatch],
  );
  const handleFilter = useCallback(
    (filter: FeedFilter) => dispatch(feedFilterChanged(filter)),
    [dispatch],
  );

  // ── Held missions (TASK-169) ───────────────────────────────────────
  //
  // Resume and settle go to Fleet, then the list is fetched again at once: the row must leave the
  // moment the act lands, not up to 15 s later.
  const resumeHeld = useCallback(
    async (missionId: string) => {
      const token = currentAuthToken();
      if (!token) throw new Error('no session');
      await resumeHeldMission(missionId, token);
      refreshOpsCounts();
    },
    [refreshOpsCounts],
  );
  const settleHeld = useCallback(
    async (missionId: string, outcome: SettleOutcome, place: string | null) => {
      const token = currentAuthToken();
      if (!token) throw new Error('no session');
      await settleHeldMission(missionId, outcome, place, token);
      refreshOpsCounts();
    },
    [refreshOpsCounts],
  );
  const withdrawSwap = useCallback(async () => {
    const token = currentAuthToken();
    if (!token) throw new Error('no session');
    await withdrawWorld(token);
    refreshOpsCounts();
  }, [refreshOpsCounts]);
  // The KPI cell opens the held list: the order lane, its held filter, the panel expanded.
  const openHeld = useCallback(() => {
    dispatch(feedFilterChanged('order'));
    dispatch(statusFilterToggled('held'));
    if (opsPanelCollapsed) dispatch(opsPanelCollapseToggled());
  }, [dispatch, opsPanelCollapsed]);
  // The fleet server itself is stopping (not a solution): it refuses new orders, so the console says so
  // before anyone meets the 503.
  const fleetStopping = Boolean(live) && !frame && connectionStatus === 'connected' && runPhase === 'stopping';
  const heldSummary = useMemo(
    () => (liveHeld === null ? null : { count: liveHeld.length, oldestMin: oldestHeldMinutes(liveHeld, stripNowMs) }),
    [liveHeld, stripNowMs],
  );

  return (
    // useFlexGap: margin-based spacing would reset the live strip's negative horizontal margins to 0.
    <Stack useFlexGap sx={{ height: '100%', px: 3.5, pb: 2, boxSizing: 'border-box' }} spacing={2}>
      {/* Live selector bar and connection state */}
      {/*
       * useFlexGap: margin-based spacing would override the KPI strip's `ml: auto` with higher
       * specificity and lose its right alignment.
       */}
      {/* Live bar: a full-width white strip with a bottom rule, extending past the page padding. */}
      <Stack
        direction="row"
        spacing={2}
        alignItems="center"
        useFlexGap
        sx={{ mx: -3.5, px: 3.5, py: 1.25, bgcolor: 'background.paper', borderBottom: 1, borderColor: 'divider', flex: 'none' }}
      >
        {/* No visible title (the breadcrumb states it); kept for screen readers only. */}
        <Typography component="h1" sx={visuallyHidden}>
          {t('title')}
        </Typography>
        <Typography
          sx={{
            fontSize: fs.tableHead,
            fontWeight: 700,
            color: 'probe.textFaint',
            textTransform: 'uppercase',
            letterSpacing: '.05em',
            whiteSpace: 'nowrap',
          }}
        >
          {t('live.barLabel')}
        </Typography>
        {/*
         * Searchable dropdown with a Live badge per row. Fixed width: with only minWidth, the length of
         * the chosen name would make the width jump.
         */}
        <Autocomplete
          options={lives}
          value={live}
          onChange={(_, picked) => setPickedId(picked?.id ?? null)}
          getOptionLabel={(option) => option.name}
          isOptionEqualToValue={(option, value) => option.id === value.id}
          noOptionsText={t('live.noResults')}
          sx={{ width: 200, flex: 'none' }}
          renderOption={({ key, ...optionProps }, option) => (
            <Box
              component="li"
              key={key}
              {...optionProps}
              sx={{ display: 'flex', justifyContent: 'space-between', gap: 1 }}
            >
              <Typography component="span" noWrap sx={{ fontSize: fs.bodyStrong, flex: 1 }}>
                {option.name}
              </Typography>
              <Chip
                label={t('live.badge')}
                color="success"
                variant="outlined"
                sx={{ height: 18, fontSize: fs.badge }}
              />
            </Box>
          )}
          renderInput={(params) => (
            <TextField
              {...params}
              placeholder={t('live.none')}
              slotProps={{
                htmlInput: { ...params.inputProps, 'aria-label': t('live.pick') },
                input: {
                  ...params.InputProps,
                  startAdornment: live ? (
                    <Box
                      sx={{
                        width: 7,
                        height: 7,
                        borderRadius: '50%',
                        bgcolor: 'success.main',
                        ml: 0.75,
                        flex: 'none',
                      }}
                    />
                  ) : undefined,
                },
              }}
            />
          )}
        />
        {/*
         * Robot count, sim time and WS address are already in the status bar; here only connection state
         * and the rewind signal. The remaining space holds the KPI / alarm strip.
         */}
        {live && (
          <>
            {/*
             * Connection = dot plus text; a filled chip competed with the KPI strip's weight. Text keeps it from
             * relying on color alone.
             */}
            <Stack direction="row" spacing={0.75} alignItems="center" data-testid="fleet-connection" sx={{ flex: 'none' }}>
              <Box
                sx={{
                  width: 7,
                  height: 7,
                  borderRadius: '50%',
                  bgcolor: fleetStopping ? 'warning.main' : CONN_DOT[connectionStatus],
                }}
              />
              <Typography variant="body2" color="text.secondary" noWrap data-fleet-stopping={fleetStopping || undefined}>
                {fleetStopping
                  ? t('live.stopping')
                  : connectionStatus === 'connected'
                    ? t('live.connectedTo', { name: live.name })
                    : t(`connection.${connectionStatus}`, { ns: 'common' })}
              </Typography>
            </Stack>
            <KpiStrip
              kpi={kpi}
              throughput={live ? throughput : null}
              alarms={stripAlarms}
              rewindAt={playClock}
              timeOf={stripTimeOf}
              robotName={stripRobotName}
              held={heldSummary}
              onOpenHeld={openHeld}
            />
          </>
        )}
      </Stack>

      {/* Map and operations panel */}
      <Stack direction="row" spacing={1.5} sx={{ flex: 1, minHeight: 0 }}>
        <Paper variant="outlined" sx={{ flex: 1, minWidth: 0, overflow: 'hidden', position: 'relative' }}>
          {/* Live only: a reservation is current state, not recorded for rewind. */}
          {!frame && live && world?.reserved && (
            <WorldSwapBand
              status={world}
              robotName={stripRobotName}
              onSelectRobot={handleSelectRobot}
              onWithdraw={withdrawSwap}
            />
          )}
          <FleetMap
            solutionId={live?.id ?? null}
            mapId={live?.mapId ?? null}
            mapVersionId={live?.mapVersionId ?? null}
            robots={markers}
            selectedRobotId={selectedRobotId}
            selectedRobot={selectedRobot}
            selectedRobotAlarm={selectedRobotAlarm}
            selectedRobotHeld={selectedRobot ? (heldByRobot.get(selectedRobot.robotId) ?? null) : null}
            onOpenHeld={openHeld}
            zoneStates={zoneStates}
            equipmentStates={equipmentStates}
            onSelectRobot={handleSelectRobot}
            seeding={
              seeding ? { label: seeding.label, stage: seeding.anchor ? 'heading' : 'position' } : null
            }
            onSeedPoint={handleSeedPoint}
            onSeedCancel={cancelSeeding}
            onStartSeeding={startSeeding}
            onClearSeed={handleClearSeed}
            seedBusy={seedStore.saving !== null}
            hasSeed={selectedRobot?.seedPose != null}
            showEventMarks={rewind.showEventMarks}
            onToggleEventMarks={() => dispatch(rewindEventMarksToggled())}
          />
          {/* Live Rewind: the bar is always shown, the past overlay only during rewind. */}
          {frame && playClock && <RewindModeOverlay clockText={playClock} />}
          {live && (
            <RewindBar
              mode={rewind.mode}
              speed={rewind.speed}
              playheadMs={rewind.playheadMs}
              windowStartMs={rewind.windowStartMs}
              windowEndMs={rewind.windowEndMs}
              liveNowMs={simTimeMs}
              connected={connectionStatus === 'connected'}
              toWall={toWall}
              robotName={(id) => displayRobots.find((r) => r.robotId === id)?.serialNumber ?? null}
              events={frame ? rewind.events : timeline}
              showEventMarks={rewind.showEventMarks}
              loading={rewind.loading}
              onEnter={enterRewind}
              onScrub={(ms) => dispatch(rewindScrubbed(ms))}
              onPlayPause={() =>
                dispatch(rewindModeSet(rewind.mode === 'playing' ? 'paused' : 'playing'))
              }
              onSpeed={(value: RewindSpeed) => dispatch(rewindSpeedSet(value))}
              onExit={() => dispatch(rewindExited())}
              onOpenSettings={() => setRetentionOpen(true)}
            />
          )}
        </Paper>
        <Paper
          variant="outlined"
          sx={{
            // Operations panel width 320.
            width: opsPanelCollapsed ? 44 : 320,
            flex: 'none',
            overflow: 'hidden',
            transition: 'width .18s ease',
          }}
        >
          <OperationsPanel
            collapsed={opsPanelCollapsed}
            onToggleCollapse={() => dispatch(opsPanelCollapseToggled())}
            filter={feedFilter}
            onFilterChange={handleFilter}
            statusFilter={statusFilter}
            onStatusFilterToggle={handleStatusFilter}
            events={visibleEvents}
            allEvents={displayTimeline}
            robots={visibleRobots}
            allRobots={displayRobots}
            missions={displayMissions}
            orders={displayOrders}
            activeAlarms={displayAlarms}
            nowMs={stripNowMs}
            unreadAlarms={unreadAlarms}
            severityCounts={frame ? null : opsCounts}
            onLoadMore={frame ? undefined : loadMoreOps}
            moreAvailable={!frame && !opsMore.exhausted}
            moreLoading={opsMore.loading}
            selectedRobotId={selectedRobotId}
            onSelectRobot={handleSelectRobot}
            onAcknowledge={() => dispatch(alarmsAcknowledged())}
            onClear={() => dispatch(timelineCleared())}
            onAddOrder={() => setOrderOpen(true)}
            addOrderBlocked={fleetStopping ? t('live.stoppingNoOrders') : null}
            rewindAt={playClock}
            hiddenAhead={hiddenAhead}
            toWall={toWall}
            held={liveHeld}
            onResumeHeld={resumeHeld}
            onSettleHeld={settleHeld}
            solutionId={live?.id ?? null}
          />
        </Paper>
      </Stack>

      {seedError && (
        <Alert severity="error" onClose={() => setSeedError(null)} sx={{ flexShrink: 0 }}>
          {seedError}
        </Alert>
      )}
      {orderNotice && (
        <Alert
          data-order-notice
          severity="success"
          onClose={() => setOrderNotice(null)}
          sx={{ flexShrink: 0 }}
        >
          {orderNotice}
        </Alert>
      )}
      <OrderDialog
        open={orderOpen}
        onClose={() => setOrderOpen(false)}
        robots={displayRobots}
        solutionId={live?.id ?? null}
        onSubmitted={(notice) => setOrderNotice(notice)}
      />
      <RetentionSettings
        open={retentionOpen}
        onClose={() => setRetentionOpen(false)}
        base={opsBase}
        solutionName={live?.name}
      />
      {rewind.error && (
        <Alert
          severity={rewind.error === 'unavailable' ? 'info' : 'error'}
          onClose={() => dispatch(rewindExited())}
          sx={{ flexShrink: 0 }}
        >
          {t(rewind.error === 'unavailable' ? 'rewind.unavailable' : 'rewind.loadFailed')}
        </Alert>
      )}
    </Stack>
  );
}
