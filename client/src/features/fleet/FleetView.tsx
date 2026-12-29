import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import {
  Alert,
  Box,
  Chip,
  CircularProgress,
  Paper,
  Stack,
  Typography,
} from '@mui/material';
import { visuallyHidden } from '@mui/utils';
import { useNavigate, useSearchParams } from 'react-router-dom';
import { useTranslation } from 'react-i18next';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { currentFleetToken } from '../../api/client';
import { pollEvery, timedOut, type Poll } from '../../api/pollSignal';
import { WarningAmber as WarningAmberIcon } from '../../components/icons';
import { sameRecord, useStableValue } from '../../hooks/useStableValue';
import type { EquipmentLiveState, LiveZoneShape, RobotMarker, ZoneOccupancy } from '../layout/LayoutCanvas';
import { sharedLabelHead } from '../layout/mapLabels';
import { useRobotModels } from '../layout/useRobotModels';
import { DOOR_LEFT_OPEN_CODE, confirmDoorClosed } from './doors';
import { usePermission } from '../auth/usePermission';
import { releaseBreaker } from './breaker';
import { changeOrderPriority, type PriorityLevel } from './orderPriority';
import { notificationEnqueued } from '../ui/uiSlice';
import FleetMap from './FleetMap';
import OperationsPanel from './OperationsPanel';
import OrderDialog from './OrderDialog';
import FleetSettings from './FleetSettings';
import {
  alarmsAcknowledged,
  displayPose,
  feedFilterChanged,
  filterRoster,
  liveViewChanged,
  servedElsewhereChanged,
  filterTimeline,
  poseSource,
  rewindAdvanced,
  rewindEventMarksToggled,
  rewindExited,
  isRewinding,
  mergedFeed,
  notHeld,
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
  opsMoreReset,
  opsMoreLoading,
  opsMorePageLoaded,
  opsMoreFailed,
  TIMELINE_LIMIT,
  type FeedFilter,
  type RewindSpeed,
} from './fleetSlice';
import { computeFleetKpi, stripAlarms } from './fleetKpi';
import KpiStrip from './KpiStrip';
import {
  enterPayloadId,
  fetchHeldMissions,
  fetchUnreadableOrders,
  holdMission,
  redirectHeldMission,
  resumeHeldMission,
  settleHeldMission,
  settleUnreadableOrder,
  type HeldMission,
  type PayloadFound,
  type SettleOutcome,
  type UnreadableOrder,
} from './heldApi';
import { FleetRequestError } from './fleetRest';
import { heldByRobot, oldestHeldMinutes } from './heldText';
import { enteredResult } from './payloadIdentity';
import WorldSwapBand from './WorldSwapBand';
import { fetchWorldStatus, withdrawWorld, type WorldSwapStatus } from './worldApi';
import {
  fetchAnyFleetRunStatus,
  fetchFleetRunStatus,
  type FleetRunStatus,
} from './fleetRunApi';
import { notTakingOf, streamBehindOf, type StreamBehind } from './fleetRunState';
import EstopStatus from './EstopStatus';
import { estopStage, releaseStops, resumeAll, stopAnswer, stopRobot } from './estop';
import { sendRobotPose } from './poseRequest';
import { fetchRobotSettings } from './robotSettingsLive';
import { servedElsewhere } from './servingGate';
import { opsPanelCollapseToggled } from '../ui/uiSlice';
import {
  fetchRewindManifest,
  fetchRewindMarks,
  fetchRewindWindowAtWall,
  frameAt,
  isRecordingOff,
  rewindErrorOf,
  localClock,
  localClockFrom,
  recordedSpans,
  rewindTrailPoints,
  spanAt,
  rewindUrlFrom,
  trackLengthMs,
  trailAt,
  type RecordedSpan,
} from './fleetRewind';
import { bucketMarks, markGrid, mergeMarks, type MarkBucket, type MarkTrack } from './fleetRewindMarks';
import RewindBar, { RewindModeOverlay } from './RewindBar';
import { connectFleetSocket, FLEET_WS_URLS } from './fleetSocket';
import { useOtherLiveAlarms } from './liveAlarms';
import {
  timelineBaseFrom,
  fetchTimelineThroughput,
  fetchTimelineList,
  opsRowToEvent,
  recordedWallMs,
} from './fleetOpsHistory';
import { storeWindow, storedWindow } from './throughputWindow';
import { loadPickedLive, pickLive, savePickedLive, useLiveSolutions } from './useLiveSolutions';
import RunningSolutionPicker from './RunningSolutionPicker';
import { useSeedPoses } from './useSeedPoses';
import { knownRobotName, robotKind, robotNameOf, seedsToApply } from './robotRecords';
import { robotTopAlarm, topAlarmGrades } from './robotStatus';
import { payloadMark, robotPayload, settleRobotPayload, type PayloadWord } from './payloadMemory';
import { speedCapMark } from './speedCap';
import { fetchRobotDriveLimits } from './driveLimitsLive';
import { robotFromLive, type ConnectionStatus, type FleetUpdate, type OrderLive, type Pose, type Robot, type TimelineThroughput } from './fleetTypes';
import { fs } from '../../theme/tokens';
import { CRASH_LOOP_STATE, useCrashLoops } from './crashLoops';
import { useFleetSilence } from './fleetSilence';
import { SOFTWARE_PATH, type SoftwareLink } from '../master/softwareScope';

/** Rows of today's list pulled at a time. */
const OPS_PAGE = 100;

/** The most rows the fleet gives in one page, for reading past those the feed already holds. */
const OPS_PAGE_MAX = 500;

/** Track length, ms, until the recording says how long it keeps. */
const LIVE_TRACK_FALLBACK_MS = 600_000;

/** How often the live track and the operations counts are read again, ms. */
const LIVE_READ_PERIOD_MS = 15_000;

/**
 * The live rewind track as last read: its length, the stretches the recording holds, the bucket
 * grid of its marks and the fleet's buckets on it (null when the fleet could not give them).
 */
interface LiveTrack {
  /** The rewind address it was read from: a track read on another floor is not this floor's. */
  url: string;
  lengthMs: number;
  spans: RecordedSpan[];
  originMs: number;
  bucketMs: number;
  server: MarkBucket[] | null;
  /** Wall clock the read was made at: later live events are added to the fleet's buckets. */
  readAtMs: number;
}

/** Values the operations refresh reads from one floor's fleet, tagged with that floor. */
interface LiveOps {
  floor: string;
  /** Today's completions: a server aggregate over the calendar day, live only. */
  throughput?: TimelineThroughput | null;
  /** Orders received and completed over the last `minutes`, tagged with the window it was read for. */
  rate?: { minutes: number; counts: TimelineThroughput | null };
  held?: HeldMission[] | null;
  /** Orders this fleet version cannot read, which a person settles like held missions. */
  unreadable?: UnreadableOrder[] | null;
  world?: WorldSwapStatus | null;
  runPhase?: FleetRunStatus['phase'] | null;
  /** The fleet's order ledger is not taking writes; orders are refused until it clears. */
  ledgerStalled?: boolean | null;
  /**
   * The solution id the fleet reports serving; null when it serves none. A failed read keeps the last
   * value, so a mismatch once seen is not lifted by a lost response.
   */
  serving?: string | null;
  /** Order events the event stream has not taken past the bound; null while none is shown. */
  streamBehind?: StreamBehind | null;
}

/** A robot being placed on the map by hand; see where it is held. */
interface Seeding {
  robotId: string;
  label: string;
  /** Whether the position goes to the robot, or is only stored for the screen to draw. */
  send: boolean;
  anchor: Pose | null;
  pose: Pose | null;
  busy: boolean;
  error: string | null;
}
const PLACING = { anchor: null, pose: null, busy: false, error: null } as const;
/** Marker id of a position not sent yet; no robot has it. */
const DRAFT_MARKER = 'pose-draft';
/** Above this speed a robot reads as driving; a standing one reports a little noise. */
const MOVING_MPS = 0.02;

/** Zone occupancy as drawn: the same kind and chip text need no repaint. */
const sameZoneStates = (a: Record<string, ZoneOccupancy>, b: Record<string, ZoneOccupancy>) =>
  sameRecord(a, b, (p, q) => p.kind === q.kind && p.label === q.label);
const sameEquipmentStates = (a: Record<string, EquipmentLiveState>, b: Record<string, EquipmentLiveState>) =>
  sameRecord(a, b);
/** Door zones as drawn: the same outline and chips need no rebuild. */
const sameLiveZones = (a: LiveZoneShape[], b: LiveZoneShape[]) =>
  a.length === b.length &&
  a.every((z, i) => {
    const w = b[i];
    return (
      z.id === w.id &&
      z.occupied === w.occupied &&
      z.chips.length === w.chips.length &&
      z.chips.every((c, j) => c.kind === w.chips[j].kind && c.label === w.chips[j].label) &&
      z.polygon.length === w.polygon.length &&
      z.polygon.every(([x, y], j) => x === w.polygon[j][0] && y === w.polygon[j][1])
    );
  });

/** What rewind shows of a moment it has no frame of. */
const NO_RECORD: Pick<FleetUpdate, 'zones' | 'chargers' | 'missions' | 'orders' | 'alarms'> = {
  zones: [],
  chargers: [],
  missions: [],
  orders: [],
  alarms: [],
};

const CONN_DOT: Record<ConnectionStatus, string> = {
  connected: 'success.main',
  connecting: 'warning.main',
  disconnected: 'text.disabled',
  refused: 'warning.main',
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
  // Read by the status poll through a ref: a standby's socket fails again every few seconds, and a
  // poll restarted on each change would never finish a round.
  const socketOpenRef = useRef(false);
  const socketOpen = connectionStatus === 'connected';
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
  const estop = useAppSelector((s) => s.fleet.estop);
  const opsMore = useAppSelector((s) => s.fleet.opsMore);
  const rewind = useAppSelector((s) => s.fleet.rewind);
  const shownLiveId = useAppSelector((s) => s.fleet.shownLiveId);
  const awaitingFirstFrame = useAppSelector((s) => s.fleet.awaitingFirstFrame);
  // Whether the screen shows the past. What is drawn and what may be acted on both follow this, never
  // whether there is a frame: rewind has none while a window is on its way or nothing was recorded.
  const inRewind = useAppSelector(isRewinding);
  // Display source during rewind; null when live (the fanout as is) or when there is none to show.
  const frame = useAppSelector(rewindFrame);

  // `/fleet?robot=<id>` selects that robot; master data's "operations" deep link lands here.
  const [searchParams] = useSearchParams();
  const focusKey = searchParams.get('robot');

  const { lives, loading: livesLoading, error: livesError } = useLiveSolutions();
  // The floor on screen is derived from the pick, so no effect syncs it.
  const [pickedId, setPickedId] = useState<string | null>(loadPickedLive);
  const otherLiveAlarms = useOtherLiveAlarms(lives, pickedId);
  const live = pickLive(lives, pickedId);
  // The floor's fleet URLs as one dependency value; empty = its console address is unknown.
  const consoleKey = live?.consoleUrls?.join('\n') ?? '';
  const consoleError = live?.consoleError ?? null;
  const liveId = live?.id ?? null;
  // The slice follows the pick one render late; until it has switched, nothing it holds is this
  // floor's, and no floor-scoped fetch starts.
  const liveReady = liveId !== null && shownLiveId === liveId;
  // Covers the map and panel from the pick until the new fleet's first frame, so the previous
  // floor's robots never show under this floor's name.
  const switching = liveId !== null && consoleKey !== '' && (liveReady ? awaitingFirstFrame : shownLiveId !== null);
  // Counts floor visits: a response started under an earlier visit is dropped when it lands, and the
  // once-per-floor loads below run again on the next visit. A number rather than the floor id keeps
  // the id out of mutable refs. A new fleet address for the same floor is a new visit too.
  const visitGenRef = useRef(0);
  useEffect(() => {
    visitGenRef.current += 1;
  }, [liveId, consoleKey]);
  // The floor list and the "other floors" chip that opens it.
  const [liveListOpen, setLiveListOpen] = useState(false);

  // "Add order" opens the order dialog; on success a one-line notice appears above the operations panel.
  const [orderOpen, setOrderOpen] = useState(false);
  const [orderNotice, setOrderNotice] = useState<string | null>(null);
  // The rewind bar's gear opens the retention settings dialog (ADR-056).
  const [retentionOpen, setRetentionOpen] = useState(false);
  // The robot being placed on the map, `anchor` once its position is clicked. One to be sent (`send`)
  // then holds its whole `pose` until the person says so; a stored initial pose is saved at once.
  const [seeding, setSeeding] = useState<Seeding | null>(null);
  // It ends with the floor it was begun on. Reset while rendering, not in an effect: a position placed
  // on one floor must not stand on another's map, nor be sendable to its fleet, for even one frame.
  const floorKey = `${liveId ?? ''}\n${consoleKey}`;
  const [seedingFloor, setSeedingFloor] = useState(floorKey);
  if (seedingFloor !== floorKey) {
    setSeedingFloor(floorKey);
    setSeeding(null);
  }

  // WS subscription: one socket, to the picked floor's fleet (ADR-082). Picking another floor closes
  // the previous socket, drops what that fleet sent and connects to the new one; with no live
  // solution nothing connects, and a floor whose console address could not be read stays offline
  // rather than borrowing the console's own fleet address, which may be another floor's.
  //
  // The token is passed as a **supplier**, not a value: the socket refreshes and reconnects on
  // expiry by itself, and a token captured at connect time would get the reconnect rejected again.
  //
  // The same floor reached at a new fleet address drops what the old fleet sent, as a floor switch
  // does; otherwise its robots and alarms would stay merged under the new one's frames.
  const sourceRef = useRef<{ liveId: string; consoleKey: string } | null>(null);
  useEffect(() => {
    if (!liveId) return undefined;
    const prev = sourceRef.current;
    sourceRef.current = { liveId, consoleKey };
    const sourceChanged = prev !== null && prev.liveId === liveId && prev.consoleKey !== '' && prev.consoleKey !== consoleKey;
    dispatch(liveViewChanged(liveId, sourceChanged));
    if (!consoleKey) return undefined;
    return connectFleetSocket(dispatch, consoleKey.split('\n'), currentFleetToken);
  }, [dispatch, liveId, consoleKey]);

  // The deep link target is selected once, when it first appears in a frame. Selecting it again on a
  // later frame, or when it drops out and comes back, would take the selection back from whatever the
  // user picked since. Another link starts over.
  const focusRobotId = robots.some((r) => r.robotId === focusKey) ? focusKey : null;
  const linkFollowed = useRef(false);
  useEffect(() => {
    linkFollowed.current = false;
  }, [focusKey]);
  useEffect(() => {
    if (!focusRobotId || linkFollowed.current) return;
    linkFollowed.current = true;
    dispatch(robotSelected(focusRobotId));
  }, [focusRobotId, dispatch]);

  // Loads stored initial poses, including seeds set in master data.
  const seedStore = useSeedPoses(Boolean(live));

  // The robot's kind comes through its master data model and picks the marker's shape. A robot not in
  // master data has none and keeps the plain arrow.
  const models = useRobotModels();
  const kindOfModel = useMemo(() => new Map(models.map((model) => [model.id, model.kind])), [models]);

  // Frames may arrive before seeds or after, so they are applied once both are present, and skipped
  // when unchanged; dispatching on every 5 Hz frame would keep the store churning.
  useEffect(() => {
    for (const seed of seedsToApply(robots, seedStore.entries)) dispatch(seedPoseSet(seed));
  }, [robots, seedStore.entries, dispatch]);

  // ── Live Rewind ──────────────────────────────────────────────────
  //
  // During rewind every live surface (markers, roster, zones, chargers, missions, feed) reads the
  // **replayed frame** instead of the live entities. Live frames keep arriving and update the
  // entities, but they are not the display source, so the screen stays still, and returning to live
  // only switches the source back and resyncs to the latest at once.
  //
  // The trail retraces the selected robot's measured positions from the window's frames up to the
  // playhead, with the same minimum-step filter as the live trail.
  const rewindTrailSource = useMemo(
    () => (selectedRobotId ? rewindTrailPoints(rewind.frames, selectedRobotId) : []),
    [rewind.frames, selectedRobotId],
  );
  const rewindTrail = useMemo(
    () => (frame ? trailAt(rewindTrailSource, rewind.playheadMs) : []),
    [frame, rewindTrailSource, rewind.playheadMs],
  );

  const rewindRobots = useMemo<Robot[]>(() => {
    if (!frame) return [];
    // The recorded state is shown as it was, with no seed; acting on it is a live act.
    return frame.update.robots.map((r) =>
      robotFromLive(r, {
        seedPose: null,
        lastFrameMs: frame.t,
        trail: r.robot_id === selectedRobotId ? rewindTrail : [],
      }),
    );
  }, [frame, selectedRobotId, rewindTrail]);

  // With no frame to show, the past is empty: the live values under a past clock would be false.
  const past = frame?.update ?? NO_RECORD;
  const displayRobots = inRewind ? rewindRobots : robots;
  const displayZones = inRewind ? past.zones : liveZones;
  const displayChargers = inRewind ? past.chargers : liveChargers;
  const displayMissions = inRewind ? past.missions : missions;
  // During rewind orders also come from that moment's frame.
  const displayOrders = inRewind ? past.orders : orders;
  // Standing active alarms, the source of the alarm tab's "active" filter.
  const displayAlarms = inRewind ? past.alarms : liveAlarms;

  // Rewind feed: events up to the playhead, newest first. The rest becomes the number in the
  // "not happened yet" (hidden-ahead) banner.
  const rewindPast = useMemo(
    () => (inRewind ? rewind.events.filter((e) => (recordedWallMs(e) ?? -Infinity) <= rewind.playheadMs) : null),
    [inRewind, rewind.events, rewind.playheadMs],
  );
  // This run's wall clock minus its sim clock, to the second so the list is not re-sorted per frame.
  const liveWallOffsetMs =
    wallTimeMs !== null && simTimeMs !== null && wallTimeMs > 0
      ? Math.round((wallTimeMs - simTimeMs) / 1000) * 1000
      : null;
  const displayTimeline = useMemo(
    // Same cap as live: a rewind window holds hundreds of events, and rendering all of them would
    // make the feed heavy (the feed shows recent ones; the timeline bar anchors the time axis).
    // When live, older events of today pulled by "show more" follow (ADR-056), newest first on the
    // wall clock, since they may come from an earlier run; once everything is pulled, count and
    // list match.
    () =>
      rewindPast
        ? [...rewindPast.slice(-TIMELINE_LIMIT)].reverse()
        : mergedFeed(timeline, opsMore.older, liveWallOffsetMs),
    [rewindPast, timeline, opsMore.older, liveWallOffsetMs],
  );
  const hiddenAhead = rewindPast ? rewind.events.length - rewindPast.length : 0;

  /**
   * Sim time to wall-clock epoch ms. During rewind the replayed frame's recorded time is the anchor,
   * when live the latest frame (the offset assumes 1x, a display approximation). Null before the
   * first frame; labels then fall back to the sim clock.
   */
  const toWall = useCallback(
    (simMs: number): number | null => {
      const anchor = frameAt(rewind.frames, simMs);
      if (anchor) return anchor.wall + (simMs - anchor.t);
      if (wallTimeMs !== null && simTimeMs !== null) return wallTimeMs + (simMs - simTimeMs);
      return null;
    },
    [rewind.frames, wallTimeMs, simTimeMs],
  );

  /** Playhead label: the playhead is a wall-clock moment, read in local time. */
  const playClock = inRewind ? localClockFrom(rewind.playheadMs, wallTimeMs ?? rewind.windowEndMs) : null;

  // Of a redundant pair, the fleet the socket reached; before it opens, the floor's main.
  const reachedUrl = useAppSelector((s) => s.fleet.fleetWsUrl);
  const fleetWsUrl = (liveReady ? reachedUrl : null) ?? (consoleKey.split('\n')[0] || FLEET_WS_URLS[0]);
  const rewindUrl = useMemo(() => rewindUrlFrom(fleetWsUrl), [fleetWsUrl]);
  // Window length in seconds from the manifest, used exactly as the server states it.
  const rewindSpanSecs = useRef(30);
  // The live track: as long as the recording is kept, on the wall clock, with the stretches it holds
  // and the marks along it, read on connect and every 15 s while live. During rewind the last read
  // stands, as the track does. See ADR-042.
  const wallNowRef = useRef<number | null>(wallTimeMs);
  useEffect(() => {
    wallNowRef.current = wallTimeMs;
  }, [wallTimeMs]);
  const [liveTrack, setLiveTrack] = useState<LiveTrack | null>(null);
  const readsLiveTrack = liveReady && !inRewind;
  useEffect(() => {
    if (!readsLiveTrack) return undefined;
    const left = new AbortController();
    const read = (signal: AbortSignal) => {
      const token = currentFleetToken();
      if (!token) return Promise.resolve();
      const now = wallNowRef.current ?? Date.now();
      return fetchRewindManifest(rewindUrl, token, { signal })
        .then(async (manifest) => {
          const spans = recordedSpans(manifest);
          const lengthMs = trackLengthMs(manifest, spans, now) ?? LIVE_TRACK_FALLBACK_MS;
          const grid = markGrid(now, lengthMs);
          // The marks are an extra on the track: with the operations index off (503) the bar folds
          // the events the screen holds instead.
          const server = await fetchRewindMarks(rewindUrl, token, grid.originMs, grid.bucketMs, grid.count, {
            signal,
          }).catch(() => null);
          if (left.signal.aborted) return;
          setLiveTrack({
            url: rewindUrl,
            lengthMs,
            spans,
            originMs: grid.originMs,
            bucketMs: grid.bucketMs,
            server,
            readAtMs: now,
          });
        })
        .catch((error: unknown) => {
          // With the recording off (503) the last read no longer stands and the bar falls back; any
          // other failure is taken as passing and keeps the last read until the next one.
          if (!left.signal.aborted && isRecordingOff(error)) setLiveTrack(null);
        });
    };
    pollEvery(LIVE_READ_PERIOD_MS, left.signal, read);
    return () => left.abort();
  }, [readsLiveTrack, rewindUrl]);
  // A floor switch changes the address before the next read lands; until then no track is shown.
  const track = liveTrack?.url === rewindUrl ? liveTrack : null;

  // The marks the bar draws: the fleet's buckets with the live events since the read added, or, when
  // the fleet gave none, the events the screen holds folded on the same grid. Until the recording
  // has been read the grid is the fallback track's, moved once a minute.
  const markEvents = inRewind ? rewind.events : timeline;
  const fallbackNowMs = wallTimeMs === null ? null : Math.floor(wallTimeMs / 60_000) * 60_000;
  const trackMarks = useMemo<MarkTrack | null>(() => {
    const grid = track ?? (fallbackNowMs === null ? null : markGrid(fallbackNowMs, LIVE_TRACK_FALLBACK_MS));
    if (!grid) return null;
    const server = track?.server ?? null;
    const fresh = server ? markEvents.filter((e) => (recordedWallMs(e) ?? 0) > (track?.readAtMs ?? 0)) : markEvents;
    const local = bucketMarks(
      fresh,
      (e) => recordedWallMs(e) ?? Number.NaN,
      grid.originMs,
      Number.MAX_SAFE_INTEGER,
      grid.bucketMs,
    );
    return { originMs: grid.originMs, bucketMs: grid.bucketMs, buckets: server ? mergeMarks(server, local) : local };
  }, [track, fallbackNowMs, markEvents]);

  // Today's critical / warning / info counts come from the server aggregate (ADR-056). The window
  // is a calendar day, so nothing accumulates over the session. Fetched once on connect and every
  // 15 s; on 503 or failure `null` (the panel falls back to counting the capped timeline). "Today" is
  // wall-clock based, so it does not wait for the sim time.
  const opsBase = useMemo(() => timelineBaseFrom(fleetWsUrl), [fleetWsUrl]);
  // Time-window KPI (today's completions): a server aggregate, unlike instantaneous KPIs, so the
  // strip carries it separately. Its window is the calendar day, so it is live-only (independent of
  // rewind scrubbing) and refreshes on the same 15 s cycle.
  //
  // The same cycle also reads held missions (current state only; `null` = not received or no such
  // surface, which hides it), a reserved world swap and where the fleet run stands (while it stops it
  // refuses new orders). All of it is tagged with the floor it was read for, so another floor's values
  // never show after a switch. See ADR-039.
  const [liveOps, setLiveOps] = useState<LiveOps | null>(null);
  const ops = liveOps !== null && liveOps.floor === liveId ? liveOps : null;
  const throughput = ops?.throughput ?? null;
  // The completion rate's window is this browser's choice; a read for the window chosen before does
  // not stand for the one chosen now.
  const [rateWindow, setRateWindow] = useState(storedWindow);
  const rate = ops?.rate?.minutes === rateWindow ? ops.rate.counts : null;
  const chooseRateWindow = useCallback((minutes: number) => {
    setRateWindow(minutes);
    storeWindow(minutes);
  }, []);
  const held = ops?.held ?? null;
  const unreadable = ops?.unreadable ?? null;
  const world = ops?.world ?? null;
  const runPhase = ops?.runPhase ?? null;
  const ledgerStalled = ops?.ledgerStalled === true;
  const streamBehind = ops?.streamBehind ?? null;
  // One round is open at a time: a new alarm or an act on the panel asks the poll for its next round
  // early (`refreshOpsSoon`) rather than reading beside it, so a slow server never gets the six reads
  // stacked. A round settles when all of its reads have. A round aborted because the poll restarted
  // (a floor switch, a window change, leaving the floor) writes nothing, so its failures never blank
  // the new round's counts; a round cut at its deadline still shows its failures.
  const refreshOpsCounts = useCallback((signal: AbortSignal) => {
    const token = currentFleetToken();
    // The slice's floor: equal to the pick once the switch has landed, and a stable dependency.
    if (!token || !shownLiveId) return Promise.resolve();
    const floor = shownLiveId;
    const stale = () => signal.aborted && !timedOut(signal);
    const put = (patch: Partial<Omit<LiveOps, 'floor'>>) => {
      if (stale()) return;
      setLiveOps((prev) => ({ ...(prev?.floor === floor ? prev : {}), ...patch, floor }));
    };
    const init = { signal };
    const minutes = rateWindow;
    return Promise.allSettled([
      fetchTimelineThroughput(opsBase, token, {}, init)
        .then((next) => put({ throughput: next }))
        .catch(() => put({ throughput: null })),
      fetchTimelineThroughput(opsBase, token, { windowMinutes: minutes }, init)
        .then((counts) => put({ rate: { minutes, counts } }))
        .catch(() => put({ rate: { minutes, counts: null } })),
      fetchHeldMissions(token, init)
        .then((next) => put({ held: next }))
        .catch(() => put({ held: null })),
      fetchUnreadableOrders(token, init)
        .then((next) => put({ unreadable: next }))
        .catch(() => put({ unreadable: null })),
      fetchWorldStatus(token, init)
        .then((next) => put({ world: next }))
        .catch(() => put({ world: null })),
      // With the socket open the phase is its fleet's; without it, a standby answers only here.
      (socketOpenRef.current
        ? fetchFleetRunStatus(token, undefined, init)
        : fetchAnyFleetRunStatus(token, consoleKey === '' ? FLEET_WS_URLS : consoleKey.split('\n'), init)
      )
        .then((next) =>
          put({
            runPhase: next.phase,
            ledgerStalled: next.ledger_stalled,
            serving: next.serving_solution ?? null,
            streamBehind: streamBehindOf(next),
          }),
        )
        .catch(() => put({ runPhase: null, ledgerStalled: null, streamBehind: null })),
    ]);
  }, [opsBase, shownLiveId, rateWindow, consoleKey]);
  const opsPollRef = useRef<Poll | null>(null);
  useEffect(() => {
    if (!liveReady) return undefined;
    const left = new AbortController();
    const poll = pollEvery(LIVE_READ_PERIOD_MS, left.signal, refreshOpsCounts);
    opsPollRef.current = poll;
    return () => {
      left.abort();
      if (opsPollRef.current === poll) opsPollRef.current = null;
    };
  }, [liveReady, refreshOpsCounts, dispatch]);
  // Off the live floor nothing is polled, and nothing read then would be shown.
  const refreshOpsSoon = useCallback(() => opsPollRef.current?.soon(), []);
  // A socket that opens or closes changes whose phase speaks and may change the phase itself (a
  // standby promoted, a serving fleet gone), so the next read comes now rather than leaving the line
  // on the last one. Only an edge counts: a standby's socket failing again keeps it closed.
  useEffect(() => {
    if (socketOpenRef.current === socketOpen) return;
    socketOpenRef.current = socketOpen;
    refreshOpsSoon();
  }, [socketOpen, refreshOpsSoon]);
  // A new alarm (unread count rising) brings the recount forward instead of waiting 15 s.
  const prevUnreadRef = useRef(0);
  useEffect(() => {
    if (unreadAlarms > prevUnreadRef.current) refreshOpsSoon();
    prevUnreadRef.current = unreadAlarms;
  }, [unreadAlarms, refreshOpsSoon]);

  // "Show more" for today's list (ADR-056): pulls today's events older than `timeline` from server
  // pages. `nextCursor` is kept in a ref (no effect re-creation) to continue with the next page, and
  // `exhausted` is set once everything is pulled, when count and list match exactly.
  //
  // The newest page is owed on each visit to a floor and each time the connection opens: the
  // frames carry only what happens while connected, so an alarm that came and went before that is
  // on this list alone. It stays owed until a read brings it, a retry by hand included.
  //
  // Paging that starts over from the newest page first passes what the feed already holds. Those
  // pages show nothing new, so they are read past in one press.
  const heldFeedRef = useRef({ timeline, older: opsMore.older });
  useEffect(() => {
    heldFeedRef.current = { timeline, older: opsMore.older };
  }, [timeline, opsMore.older]);
  const opsCursorRef = useRef<number | null>(null);
  const opsFirstPageOwedRef = useRef(true);
  const opsReadRef = useRef(0);
  useEffect(() => {
    opsCursorRef.current = opsMore.nextCursor;
  }, [opsMore.nextCursor]);
  const loadMoreOps = useCallback(() => {
    const token = currentFleetToken();
    if (!token || !shownLiveId) return;
    const gen = visitGenRef.current;
    const first = opsFirstPageOwedRef.current;
    // A page still on its way when the newest one is asked for would move the cursor past it.
    const read = (opsReadRef.current += 1);
    const current = () => visitGenRef.current === gen && opsReadRef.current === read;
    dispatch(opsMoreLoading());
    const readFrom = async (cursor: number | undefined, limit: number): Promise<void> => {
      const page = await fetchTimelineList(opsBase, token, { cursor, limit });
      if (!current()) return;
      const rows = page.rows.map(opsRowToEvent);
      const nextCursor = page.next_cursor ?? null;
      const { timeline: live, older } = heldFeedRef.current;
      if (!first && nextCursor !== null && notHeld(rows, live, older).length === 0) {
        return readFrom(nextCursor, OPS_PAGE_MAX);
      }
      opsFirstPageOwedRef.current = false;
      dispatch(opsMorePageLoaded({ rows, nextCursor, first }));
    };
    readFrom(first ? undefined : (opsCursorRef.current ?? undefined), OPS_PAGE)
      .catch((err: unknown) => {
        if (current()) dispatch(opsMoreFailed(err instanceof Error ? err.message : String(err)));
      });
  }, [opsBase, dispatch, shownLiveId]);
  // A page on its way would bring back what was just cleared.
  const clearFeed = useCallback(() => {
    opsReadRef.current += 1;
    dispatch(timelineCleared());
  }, [dispatch]);
  // With no live solution the pages clear; a floor switch clears them in the slice. Each floor then
  // pulls its first page once, to get a cursor and fill the gap between the recent buffer and the
  // server.
  useEffect(() => {
    if (!live) {
      dispatch(opsMoreReset());
    }
  }, [live, dispatch]);
  const opsInitGenRef = useRef(-1);
  useEffect(() => {
    if (!liveReady || opsInitGenRef.current === visitGenRef.current) return;
    opsInitGenRef.current = visitGenRef.current;
    opsFirstPageOwedRef.current = true;
    loadMoreOps();
  }, [liveReady, loadMoreOps]);
  // Each time the connection opens, the first of a visit too: that visit's own read may have been
  // answered before the first frame came.
  useEffect(() => {
    if (!socketOpen || !liveReady) return;
    opsFirstPageOwedRef.current = true;
    loadMoreOps();
  }, [socketOpen, liveReady, loadMoreOps]);

  /**
   * Entering rewind needs only the manifest (ADR-042); once the timeline stands, the prefetch effect
   * below fills the frame window.
   */
  const enterRewind = useCallback(
    (atMs?: number) => {
      const token = currentFleetToken();
      if (!token) return;
      const gen = visitGenRef.current;
      // Placing a pose is an act on the live fleet: it ends here rather than wait behind the past.
      setSeeding(null);
      dispatch(rewindLoadStarted());
      fetchRewindManifest(rewindUrl, token)
        .then((manifest) => {
          if (visitGenRef.current !== gen) return;
          rewindSpanSecs.current = manifest.default_span_secs;
          // The same track the bar drew while live: the retention back from now, on the wall clock.
          const now = wallNowRef.current ?? Date.now();
          const spans = recordedSpans(manifest);
          if (spans.length === 0) {
            dispatch(rewindLoadFailed('unavailable'));
            return;
          }
          const lengthMs = trackLengthMs(manifest, spans, now) ?? LIVE_TRACK_FALLBACK_MS;
          const liveRunId = manifest.current_run?.run_id ?? null;
          dispatch(rewindEntered({ fromMs: now - lengthMs, toMs: now, spans, liveRunId, atMs }));
        })
        .catch((error: unknown) => {
          if (visitGenRef.current !== gen) return;
          dispatch(rewindLoadFailed(rewindErrorOf(error)));
        });
    },
    [dispatch, rewindUrl],
  );

  /**
   * Player prefetch: when the playhead leaves the buffer or the lead ahead of it runs thin, fetch
   * the window around the playhead by its wall clock and replace the buffer wholesale (the server
   * finds the run recording then and seeks in it). A repeat
   * request for the same start is filtered by key, so a recording gap (a paused stretch) returning
   * empty responses does not cause endless refetching.
   *
   * Each request owns its record here: one still on its way when rewind ends lands on nothing, so its
   * failure is not told over the live screen and its window is not taken for the next entry's.
   */
  const windowFetchRef = useRef<{ key: number; inFlight: boolean }>({ key: -1, inFlight: false });
  useEffect(() => {
    if (rewind.mode === 'live') {
      windowFetchRef.current = { key: -1, inFlight: false };
      return;
    }
    const { frames, playheadMs, windowStartMs, windowEndMs } = rewind;
    const spanMs = rewindSpanSecs.current * 1_000;
    const bufferFrom = frames.length > 0 ? frames[0].wall : null;
    const bufferTo = frames.length > 0 ? frames[frames.length - 1].wall : null;
    const stretch = spanAt(rewind.spans, playheadMs);
    // When the buffer reaches the end of the stretch the playhead is in, there is nothing more ahead
    // to fetch: past an earlier run's end the fleet recorded nothing until the next run began.
    const edgeMs = Math.min(windowEndMs, stretch?.toMs ?? windowEndMs);
    const atEdge = bufferTo !== null && bufferTo >= edgeMs - 1_000;
    const margin = Math.min(10_000, spanMs / 3);
    const covered =
      bufferFrom !== null &&
      playheadMs >= bufferFrom &&
      (atEdge || (bufferTo !== null && playheadMs + margin <= bufferTo));
    if (covered || windowFetchRef.current.inFlight) return;
    // The frame just before the playhead is the anchor; a 5 s pre-roll also covers scrubbing backward.
    // The pre-roll stays inside the stretch the playhead is in: before it no run was recording, and
    // the fleet answers a window starting there with nothing.
    const at = Math.max(windowStartMs, stretch?.fromMs ?? windowStartMs, playheadMs - 5_000);
    const key = Math.floor(at / 1_000);
    if (windowFetchRef.current.key === key) return;
    const token = currentFleetToken();
    if (!token) return;
    const request = { key, inFlight: true };
    windowFetchRef.current = request;
    const gen = visitGenRef.current;
    const current = () => windowFetchRef.current === request && visitGenRef.current === gen;
    fetchRewindWindowAtWall(rewindUrl, token, at, rewindSpanSecs.current)
      .then((window) => {
        request.inFlight = false;
        if (current()) dispatch(rewindWindowLoaded(window));
      })
      .catch((error: unknown) => {
        request.inFlight = false;
        if (current()) dispatch(rewindLoadFailed(rewindErrorOf(error)));
      });
  }, [rewind, rewindUrl, dispatch]);

  // Stable, so the rewind bar's event ticks are not redrawn on every frame.
  const scrubRewind = useCallback((ms: number) => dispatch(rewindScrubbed(ms)), [dispatch]);

  // Playback driver: 250 ms ticks; the reducer applies the speed factor.
  useEffect(() => {
    if (rewind.mode !== 'playing') return undefined;
    const timer = setInterval(() => dispatch(rewindAdvanced(250)), 250);
    return () => clearInterval(timer);
  }, [rewind.mode, dispatch]);

  // Map markers: only robots with a displayed pose (source !== 'unknown' narrows to 'live' | 'seed').
  // Held missions are current state, not recorded for rewind: live only. Their robots are locked,
  // which the roster, the popup and the map all read from this one map.
  const liveHeld = inRewind || !live ? null : held;
  const liveUnreadable = inRewind || !live ? null : unreadable;
  // Crash loops stand on the Solution server now, whatever floor is shown; rewind does not record them.
  const crashLoops = useCrashLoops();
  const navigate = useNavigate();
  const openCrashLoop = useCallback(
    (installId: string) => {
      const link: SoftwareLink = { tab: 'instances', installState: CRASH_LOOP_STATE, selectId: installId };
      void navigate(SOFTWARE_PATH, { state: link });
    },
    [navigate],
  );
  const robotsHeld = useMemo(() => heldByRobot(liveHeld ?? []), [liveHeld]);

  const alarmGrades = useMemo(() => topAlarmGrades(displayAlarms), [displayAlarms]);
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
            payloadHold: robotsHeld.has(robot.robotId),
            payload: payloadMark(robotPayload(robot, displayAlarms)),
            kind: robotKind(robot.robotId, seedStore.entries, kindOfModel),
            speedCap: speedCapMark(robot.speedCapMps),
            alarmGrade: alarmGrades.get(robot.robotId) ?? null,
          },
        ];
      }),
    [displayRobots, robotsHeld, displayAlarms, alarmGrades, seedStore.entries, kindOfModel],
  );

  // The position about to be sent, drawn as a pale marker of its own beside the one the robot has now.
  const draftPose = inRewind ? null : (seeding?.pose ?? null);
  const draftLabel = seeding?.label ?? '';
  const shownMarkers = useMemo<RobotMarker[]>(
    () =>
      draftPose
        ? [...markers, { robotId: DRAFT_MARKER, label: draftLabel, ...draftPose, source: 'seed', status: null }]
        : markers,
    [markers, draftPose, draftLabel],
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
  const selectedRobotPayload = useMemo(
    () => (selectedRobot ? robotPayload(selectedRobot, displayAlarms) : null),
    [displayAlarms, selectedRobot],
  );
  const selectedRobotUuid = selectedRobot?.robotId ?? null;
  // Every act a person takes on the live fleet from this screen goes out with this token. Its button is
  // disabled during rewind; a dialog opened just before rewind began is refused here.
  const commandToken = useCallback((): string => {
    if (inRewind) throw new Error(t('rewind.actBlocked'));
    const token = currentFleetToken();
    if (!token) throw new Error(t('fleetSettings.noSession'));
    return token;
  }, [inRewind, t]);
  const selectedRobotSerial = selectedRobot?.serialNumber ?? selectedRobotUuid?.slice(0, 8) ?? '';
  // The settled memory comes back on the next frame. Whether another payload is still aboard once a slot
  // is said to be empty is in the fleet's answer alone, so that is told here.
  const settlePayload = useCallback(
    async (word: PayloadWord) => {
      if (!selectedRobotUuid) throw new Error('no session');
      const result = await settleRobotPayload(selectedRobotUuid, word, commandToken());
      if (word.slot !== undefined && !word.aboard && (result === 'laden' || result === 'clear')) {
        const said = t(`payload.deck.emptied.${result}`, { robot: selectedRobotSerial, slot: word.slot });
        dispatch(notificationEnqueued(said, result === 'clear' ? 'success' : 'info'));
      }
      return result;
    },
    [selectedRobotUuid, selectedRobotSerial, commandToken, dispatch, t],
  );
  // The alarm clears on a later frame; the toast says what the fleet answered.
  const releaseSelectedBreaker = useCallback(async () => {
    if (!selectedRobotUuid) throw new Error('no session');
    const result = await releaseBreaker(selectedRobotUuid, commandToken());
    dispatch(
      notificationEnqueued(
        t(`breaker.result.${result}`, { robot: selectedRobotSerial }),
        result === 'released' ? 'success' : result === 'unrecorded' ? 'warning' : 'info',
      ),
    );
  }, [selectedRobotUuid, selectedRobotSerial, commandToken, dispatch, t]);
  const loadDriveLimits = useCallback(
    async (signal: AbortSignal) => {
      const token = currentFleetToken();
      if (!token || !selectedRobotUuid) throw new Error('no session');
      return fetchRobotDriveLimits(selectedRobotUuid, token, signal);
    },
    [selectedRobotUuid],
  );

  const loadSettings = useCallback(
    async (signal: AbortSignal) => {
      const token = currentFleetToken();
      if (!token || !selectedRobotUuid) throw new Error('no session');
      return fetchRobotSettings(selectedRobotUuid, token, signal);
    },
    [selectedRobotUuid],
  );

  // Robot serials by runtime id, for every place that names a robot from an id in a frame or event.
  const robotSerialById = useMemo(
    () => new Map(displayRobots.map((r) => [r.robotId, r.serialNumber])),
    [displayRobots],
  );
  // The same names as the map writes them: the serial head every robot shares is left out, as the
  // robot labels leave it out, so a zone's chip matches the marker it points at and stays short.
  const robotMapNameById = useMemo(() => {
    const labels = displayRobots.map((r) => [r.robotId, robotLabel(r)] as const);
    const head = sharedLabelHead(labels.map(([, label]) => label));
    return new Map(labels.map(([id, label]) => [id, label.slice(head.length)]));
  }, [displayRobots]);

  // Zone occupancy: resolves the frame's robot ids to display names (serial first) and builds the
  // occupancy chip text here. Occupants win over reservations when a zone has both; presence is the
  // more urgent fact for the operator.
  //
  // Zone and equipment states are derived from every 5 Hz frame but keep their identity until their
  // content changes: the map repaints both layers whenever they change.
  const zoneStatesNow = useMemo<Record<string, ZoneOccupancy>>(() => {
    const nameOf = (id: string) => robotMapNameById.get(id) ?? id.slice(0, 8);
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
  }, [displayZones, robotMapNameById, t]);
  const zoneStates = useStableValue(zoneStatesNow, sameZoneStates);

  // Equipment (charger) state: maps the server's `ChargerStatus` vocabulary to canvas visual states.
  const equipmentStatesNow = useMemo<Record<string, EquipmentLiveState>>(() => {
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
    // A door left open: its alarm stands against the door placement.
    for (const alarm of displayAlarms) {
      if (alarm.code === DOOR_LEFT_OPEN_CODE) out[alarm.source] = 'leftOpen';
    }
    return out;
  }, [displayChargers, displayAlarms]);
  const equipmentStates = useStableValue(equipmentStatesNow, sameEquipmentStates);

  // Door zones the fleet draws itself: the outline rides on the frame, and each robot holding the
  // zone gets a chip, the one in it first. See ADR-102.
  const doorZonesNow = useMemo<LiveZoneShape[]>(() => {
    const nameOf = (id: string) => robotMapNameById.get(id) ?? id.slice(0, 8);
    return displayZones.flatMap((zone) => {
      if (!zone.polygon || zone.polygon.length < 3) return [];
      return [
        {
          id: zone.zone_id,
          polygon: zone.polygon.map(([x, y]) => [x, y] as [number, number]),
          occupied: zone.occupants.length > 0,
          chips: [
            ...zone.occupants.map((id) => ({
              kind: 'occupied' as const,
              label: t('zoneState.occupied', { names: nameOf(id) }),
            })),
            ...zone.reserved.map((id) => ({
              kind: 'reserved' as const,
              label: t('zoneState.reserved', { names: nameOf(id) }),
            })),
          ],
        },
      ];
    });
  }, [displayZones, robotMapNameById, t]);
  const doorZones = useStableValue(doorZonesNow, sameLiveZones);

  // A person saw a door closed on site; the alarm going from the next frame says it took.
  const confirmDoor = useCallback(
    async (doorId: string) => confirmDoorClosed(doorId, commandToken()),
    [commandToken],
  );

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
  // Of a moment with no record nothing is known, which is not zero: the counts are dashes, the strip away.
  const known = !inRewind || frame !== null;
  const kpi = useMemo(
    () => (known ? computeFleetKpi(displayRobots, displayZones, displayChargers) : null),
    [known, displayRobots, displayZones, displayChargers],
  );
  // The alarms' "now" is the latest frame when live and the playhead during rewind.
  // The strips read sim time; in rewind that is the shown frame's own.
  const stripNowMs = inRewind ? (frame?.t ?? null) : simTimeMs;
  // Standing critical alarms take the strip; the frame's list is the playhead's during rewind.
  const standingCritical = useMemo(() => stripAlarms(displayAlarms), [displayAlarms]);
  const stripTimeOf = useCallback(
    (simMs: number) => {
      const wall = toWall(simMs);
      return wall !== null ? localClock(wall) : `${(simMs / 1000).toFixed(1)}s`;
    },
    [toWall],
  );
  const robotNameIfKnown = useCallback(
    (robotId: string) => knownRobotName(robotId, robotSerialById, seedStore.entries),
    [robotSerialById, seedStore.entries],
  );
  // A robot the fleet has no row for has not been heard since the fleet started; before the first
  // frame nothing is known of any robot.
  const robotOffline = useCallback(
    (robotId: string) => {
      const status = displayRobots.find((r) => r.robotId === robotId)?.status;
      return status ? status === 'Offline' : simTimeMs !== null;
    },
    [displayRobots, simTimeMs],
  );

  // ── Setting the initial pose ──────────────────────────────────────
  //
  // The gesture is two clicks: the first sets the position, the second the **heading**. The angle is
  // not typed as a number because radians or degrees would have to be converted mentally while
  // looking at the map, and a second click rather than a drag keeps the wiring simple since it does
  // not collide with OpenLayers' pan gesture.
  // Navigation mode: the map rides on one robot, picked from its popup or menu. It holds while that
  // robot stays the selected one; picking anything else ends it. A drag of the map pauses it.
  const [follow, setFollow] = useState<{ robotId: string; headingUp: boolean; paused: boolean } | null>(null);
  const [seedError, setSeedError] = useState<string | null>(null);

  // A robot's menu starts it on a robot not yet picked, so the robot is picked with it.
  const startPlacing = useCallback(
    (robotId: string, send: boolean) => {
      const robot = displayRobots.find((r) => r.robotId === robotId);
      if (!robot || inRewind) return;
      setSeedError(null);
      setFollow(null);
      dispatch(robotSelected(robotId));
      setSeeding({ ...PLACING, robotId, label: robotLabel(robot), send });
    },
    [displayRobots, inRewind, dispatch],
  );
  const startSeeding = useCallback((robotId: string) => startPlacing(robotId, false), [startPlacing]);
  const startSendingPose = useCallback((robotId: string) => startPlacing(robotId, true), [startPlacing]);

  // The robot being placed, which is not always the one picked: another may be picked meanwhile.
  const placedRobot = seeding ? displayRobots.find((r) => r.robotId === seeding.robotId) : undefined;

  const cancelSeeding = useCallback(() => setSeeding(null), []);

  const robotName = useCallback(
    (robotId: string) => robotNameOf(robotId, robotSerialById, seedStore.entries),
    [robotSerialById, seedStore.entries],
  );

  const saveSeed = seedStore.save;
  const persistSeed = useCallback(
    async (robotId: string, pose: Pose | null) => {
      const result = await saveSeed(robotId, pose);
      if (result === 'saved') return;
      setSeedError(
        result === 'unregistered'
          ? t('seed.error.unregistered', { robot: robotName(robotId) })
          : t('seed.error.saveFailed', { detail: result.failed }),
      );
    },
    [saveSeed, robotName, t],
  );

  const handleSeedPoint = useCallback(
    (x: number, y: number) => {
      if (!seeding || seeding.pose || inRewind) return;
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
      if (seeding.send) {
        setSeeding({ ...seeding, pose });
        return;
      }
      // State updates and side effects happen **outside the updater**. A setState updater must be pure,
      // and React calls it twice in development: saving inside it would send the PUT twice, and the
      // later one would fail with 412 on the ETag the first just made stale.
      setSeeding(null);
      dispatch(seedPoseSet({ robotId: seeding.robotId, pose }));
      void persistSeed(seeding.robotId, pose);
    },
    [seeding, inRewind, dispatch, persistSeed],
  );

  const sendPlacedPose = useCallback(() => {
    if (!seeding?.pose || seeding.busy) return;
    const { robotId, pose } = seeding;
    // Another placing may have begun by the time the answer comes; it is not this one's to end.
    const settle = (next: (held: Seeding) => Seeding | null) =>
      setSeeding((held) => (held?.pose === pose ? next(held) : held));
    setSeeding({ ...seeding, busy: true, error: null });
    void (async () => {
      try {
        await sendRobotPose(robotId, pose, commandToken());
        settle(() => null);
      } catch (err) {
        settle((held) => ({ ...held, busy: false, error: err instanceof Error ? err.message : String(err) }));
      }
    })();
  }, [seeding, commandToken]);
  const retakePose = useCallback(
    () => setSeeding((held) => held && { ...held, anchor: null, pose: null, error: null }),
    [],
  );
  const sendPoseBlocked = useCallback(
    (robotId: string) => {
      if (inRewind) return t('poseSend.rewindBlocked');
      const blocked = displayRobots.find((r) => r.robotId === robotId)?.poseBlocked;
      if (!blocked) return undefined;
      return t(`poseSend.blocked.${blocked}`, { defaultValue: t('poseSend.blocked.unsaid') });
    },
    [inRewind, displayRobots, t],
  );
  const stopOneRobot = useCallback(async (robotId: string) => stopRobot(robotId, commandToken()), [commandToken]);
  // The stops kept from the last frame are not those of now while no frame comes: they may have been
  // released and the robots be driving.
  const silentMs = useFleetSilence();
  const estopStale = connectionStatus !== 'connected' || silentMs !== null;
  const stopAnswerOf = useCallback(
    (robotId: string) => {
      const robot = robots.find((r) => r.robotId === robotId);
      const answer = robot ? stopAnswer(estop, robot, liveAlarms) : 'none';
      // One not known to stand is to be gone to all the same.
      return estopStale && answer !== 'unanswered' ? 'unseen' : answer;
    },
    [estopStale, estop, robots, liveAlarms],
  );
  const releaseEstop = useCallback(async (stopIds: string[]) => releaseStops(commandToken(), stopIds), [commandToken]);
  const resumeEveryRobot = useCallback(async () => resumeAll(commandToken()), [commandToken]);

  const handleClearSeed = useCallback(() => {
    if (!selectedRobot || inRewind) return;
    dispatch(seedPoseCleared({ robotId: selectedRobot.robotId }));
    void persistSeed(selectedRobot.robotId, null);
  }, [dispatch, persistSeed, selectedRobot, inRewind]);

  const activeFollow = follow !== null && selectedRobot?.robotId === follow.robotId ? follow : null;
  // The map takes the width while following (a robot's screen is 1280 px wide); the person's own
  // choice for the panel is kept for afterwards.
  const opsPanelFolded = opsPanelCollapsed || activeFollow !== null;
  const handleSelectRobot = useCallback(
    (robotId: string | null) => {
      setFollow((current) => (current && current.robotId === robotId ? current : null));
      dispatch(robotSelected(robotId));
    },
    [dispatch],
  );
  // Following another robot keeps the map's orientation the person chose.
  const startFollow = useCallback(
    (robotId: string) => {
      dispatch(robotSelected(robotId));
      setFollow((current) => ({ robotId, headingUp: current?.headingUp ?? true, paused: false }));
    },
    [dispatch],
  );
  const endFollow = useCallback(() => setFollow(null), []);
  // A drag to look elsewhere pauses the follow rather than ending it: the person beside the robot
  // comes back with one tap, and only the end button or Esc leaves the mode.
  const pauseFollow = useCallback(
    () => setFollow((current) => (current && !current.paused ? { ...current, paused: true } : current)),
    [],
  );
  const resumeFollow = useCallback(
    () => setFollow((current) => (current?.paused ? { ...current, paused: false } : current)),
    [],
  );
  const setFollowHeadingUp = useCallback(
    (headingUp: boolean) => setFollow((current) => (current ? { ...current, headingUp } : null)),
    [],
  );
  // Esc leaves the mode, unless a dialog or a field has the key.
  useEffect(() => {
    if (!activeFollow) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key !== 'Escape' || event.defaultPrevented) return;
      const target = event.target as HTMLElement | null;
      if (target?.closest('input, textarea, [role="dialog"]')) return;
      setFollow(null);
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [activeFollow]);
  // A door an alarm row asks for: the map picks it, its popup taking the place of a robot's.
  const [doorRequest, setDoorRequest] = useState<{ doorId: string; at: number } | null>(null);
  const handleSelectDoor = useCallback(
    (doorId: string) => {
      setFollow(null);
      dispatch(robotSelected(null));
      setDoorRequest({ doorId, at: performance.now() });
    },
    [dispatch],
  );
  // A robot a strip cell names: selected as from the roster, and the map moves to it. A cell that
  // counts several walks through them, one per press, starting after the robot already selected.
  const [robotRequest, setRobotRequest] = useState<{ robotId: string; at: number } | null>(null);
  const pickRobotOnMap = useCallback(
    (candidates: readonly string[]) => {
      if (candidates.length === 0) return;
      const robotId = candidates[(candidates.indexOf(selectedRobotId ?? '') + 1) % candidates.length];
      handleSelectRobot(robotId);
      setRobotRequest({ robotId, at: performance.now() });
    },
    [selectedRobotId, handleSelectRobot],
  );
  const handleStatusFilter = useCallback(
    (value: string) => dispatch(statusFilterToggled(value)),
    [dispatch],
  );
  const handleFilter = useCallback(
    (filter: FeedFilter) => dispatch(feedFilterChanged(filter)),
    [dispatch],
  );

  // ── Held missions ────────────────────────────────────────────────
  //
  // Resume and settle go to Fleet, then the list is read again at once (or as soon as the open read
  // lands): the row must leave the moment the act lands, not up to 15 s later.
  const holdOrderMission = useCallback(
    async (order: OrderLive, missionId: string) => {
      await holdMission(missionId, commandToken());
      refreshOpsSoon();
      dispatch(notificationEnqueued(t('orderList.held', { order: order.external_id }), 'success'));
    },
    [commandToken, dispatch, refreshOpsSoon, t],
  );
  const resumeHeld = useCallback(
    async (missionId: string, found: PayloadFound | null) => {
      await resumeHeldMission(missionId, found, commandToken());
      refreshOpsSoon();
    },
    [commandToken, refreshOpsSoon],
  );
  const settleHeld = useCallback(
    async (missionId: string, outcome: SettleOutcome, place: string | null) => {
      await settleHeldMission(missionId, outcome, place, commandToken());
      refreshOpsSoon();
    },
    [commandToken, refreshOpsSoon],
  );
  const redirectHeld = useCallback(
    async (missionId: string, place: string) => {
      await redirectHeldMission(missionId, place, commandToken());
      refreshOpsSoon();
    },
    [commandToken, refreshOpsSoon],
  );
  // The list read here tells what came of it; the poll's own read may have begun before the entry.
  const enterHeldPayloadId = useCallback(
    async (row: HeldMission, payloadId: string, ordered: boolean) => {
      const token = commandToken();
      await enterPayloadId(row.mission_id, payloadId, token);
      refreshOpsSoon();
      const held = ordered ? null : await fetchHeldMissions(token).catch(() => null);
      dispatch(
        notificationEnqueued(
          t(`payloadId.result.${enteredResult(ordered, row, held)}`, { order: row.external_id }),
          ordered ? 'success' : 'warning',
        ),
      );
    },
    [commandToken, dispatch, refreshOpsSoon, t],
  );
  // A 404 means the order is no longer unreadable (a fleet that reads it took it back), so there is
  // nothing left to settle: the list is read again and the row leaves, as after a settle.
  const settleUnreadable = useCallback(
    async (orderId: string, outcome: SettleOutcome, place: string | null) => {
      const token = commandToken();
      try {
        await settleUnreadableOrder(orderId, outcome, place, token);
      } catch (err) {
        if (!(err instanceof FleetRequestError && err.status === 404)) throw err;
      }
      refreshOpsSoon();
    },
    [commandToken, refreshOpsSoon],
  );
  // The row takes its new level from the next frame, which says who set it too.
  const canChangePriority = usePermission('fleet:changePriority');
  const changePriority = useCallback(
    async (order: OrderLive, priority: PriorityLevel) => {
      const result = await changeOrderPriority(order.order_id, priority, commandToken());
      dispatch(
        notificationEnqueued(
          t(`orderList.result.${result}`, { order: order.external_id, level: t(`orderList.level.${priority}`) }),
          result === 'changed' ? 'success' : 'warning',
        ),
      );
    },
    [commandToken, dispatch, t],
  );
  const withdrawSwap = useCallback(async () => {
    await withdrawWorld(commandToken());
    refreshOpsSoon();
  }, [commandToken, refreshOpsSoon]);
  // The KPI cell opens the held list: the order lane, its held filter, the panel expanded.
  const openHeld = useCallback(() => {
    dispatch(feedFilterChanged('order'));
    dispatch(statusFilterToggled('held'));
    if (opsPanelCollapsed) dispatch(opsPanelCollapseToggled());
  }, [dispatch, opsPanelCollapsed]);
  const openOrders = useCallback(() => {
    dispatch(feedFilterChanged('order'));
    if (opsPanelCollapsed) dispatch(opsPanelCollapseToggled());
  }, [dispatch, opsPanelCollapsed]);
  // A self-check step's alarm opens the alarm lane on its standing alarms.
  const openActiveAlarms = useCallback(() => {
    dispatch(feedFilterChanged('alarm'));
    dispatch(statusFilterToggled('active'));
    if (opsPanelCollapsed) dispatch(opsPanelCollapseToggled());
  }, [dispatch, opsPanelCollapsed]);
  // Where the live fleet stands, whatever moment the screen shows; the lines that say it are hidden
  // during rewind.
  //
  // The fleet server itself is stopping (not a solution): it refuses new orders, so the console says so
  // before anyone meets the 503.
  const fleetStopping = Boolean(live) && connectionStatus === 'connected' && runPhase === 'stopping';
  // The fleet answers but takes no orders: it waits for its solution's handover, or it is the standby
  // of a redundant pair. Neither shows in the socket, so the phase is read from `/status`. A standby
  // opens no socket at all, so the line does not wait for one: no socket plus a standby phase is how
  // a standby looks, not a lost connection.
  const fleetNotTaking = live ? notTakingOf(runPhase) : null;
  // The fleet's database is not taking writes: new orders are refused until it answers again.
  const fleetLedgerStalled = Boolean(live) && connectionStatus === 'connected' && ledgerStalled;
  // Order events the event stream has not taken for a while. A stalled ledger is the larger matter
  // and stands alone.
  const fleetStreamBehind =
    Boolean(live) && connectionStatus === 'connected' && !fleetLedgerStalled ? streamBehind : null;
  // No live stream: nothing on screen is current, so an order would be sent blind.
  const fleetDisconnected = Boolean(live) && connectionStatus !== 'connected';
  // The fleet reports serving another solution: whatever it sends is not this floor's, so map, panel
  // and counts are covered instead of shown mixed. Rewind is covered too; its recording is that fleet's.
  const servingId = ops?.serving;
  const elsewhere = useMemo(
    () => (live && !switching ? servedElsewhere(live.id, servingId, lives) : null),
    [live, switching, servingId, lives],
  );
  const coveredElsewhere = elsewhere !== null;
  useEffect(() => {
    dispatch(servedElsewhereChanged(coveredElsewhere));
  }, [coveredElsewhere, dispatch]);
  // Connection line: a floor switch and an unknown console address come before the socket's state.
  // A floor served as it should be has no line: the picker's live chip already says so, and a line
  // that is always there stops being read. Anything short of that keeps the line. A fleet quiet on an
  // open socket comes before what its REST reads said: those reads stopped answering with it.
  const liveName = live?.name ?? '';
  const silentS = silentMs === null ? null : Math.floor(silentMs / 1000);
  const connection = useMemo(() => {
    if (switching) return { dot: CONN_DOT.connecting, text: t('live.switching', { name: liveName }) };
    if (consoleKey === '') {
      const text = consoleError
        ? t('live.consoleUnread', { name: liveName, detail: consoleError })
        : t('live.consoleUnknown', { name: liveName });
      return { dot: CONN_DOT.disconnected, text };
    }
    if (silentS !== null) return { dot: 'error.main', text: t('live.fleetSilent', { s: silentS }) };
    if (elsewhere) return { dot: 'warning.main', text: t('live.servingOtherShort') };
    if (fleetStopping && !inRewind) return { dot: 'warning.main', text: t('live.stopping') };
    if (fleetNotTaking && !inRewind) return { dot: 'warning.main', text: t(`live.${fleetNotTaking}`) };
    if (connectionStatus === 'connected') return null;
    return { dot: CONN_DOT[connectionStatus], text: t(`connection.${connectionStatus}`, { ns: 'common' }) };
  }, [switching, consoleKey, consoleError, silentS, elsewhere, fleetStopping, fleetNotTaking, inRewind, connectionStatus, liveName, t]);
  // A floor's count in the floor list: the visible floor's from its socket frames, the others' from
  // their fleets' `/status`; null shows nothing.
  const visibleLiveAlarms =
    liveReady && !switching && !elsewhere && connectionStatus === 'connected' ? liveAlarms.length : null;
  const liveAlarmCountOf = useCallback(
    (id: string): number | null =>
      id === liveId ? visibleLiveAlarms : (otherLiveAlarms.counts[id] ?? null),
    [liveId, visibleLiveAlarms, otherLiveAlarms],
  );
  const heldSummary = useMemo(
    () =>
      liveHeld === null && liveUnreadable === null
        ? null
        : {
            count: liveHeld?.length ?? 0,
            oldestMin: liveHeld ? oldestHeldMinutes(liveHeld, stripNowMs) : null,
            unreadable: liveUnreadable?.length ?? 0,
          },
    [liveHeld, liveUnreadable, stripNowMs],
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
        <RunningSolutionPicker
          options={lives}
          value={live}
          onChange={(picked) => {
            const id = picked?.id ?? null;
            savePickedLive(id);
            setPickedId(id);
          }}
          barLabel={t('live.barLabel')}
          pickLabel={t('live.pick')}
          placeholder={t('live.none')}
          noResults={t('live.noResults')}
          groupOf={(option) => t(option.lifecycle === 'live' ? 'live.groupLive' : 'live.groupSimulation')}
          badgeOf={liveAlarmCountOf}
          badgeLabel={(n) => t('live.liveAlarms', { n })}
          open={liveListOpen}
          onOpen={() => setLiveListOpen(true)}
          onClose={() => setLiveListOpen(false)}
        />
        {/* The bell counts only the visible floor; the other floors' active alarms live in the floor list. */}
        {otherLiveAlarms.total > 0 && (
          <Chip
            data-testid="other-live-alarms"
            label={t('live.otherLiveAlarms', { n: otherLiveAlarms.total })}
            title={t('live.otherLiveAlarmsTip')}
            color="error"
            variant="outlined"
            size="small"
            onClick={() => setLiveListOpen(true)}
            sx={{ flex: 'none', fontWeight: 700, fontSize: fs.chip }}
          />
        )}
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
            {connection && (
              <Stack direction="row" spacing={0.75} alignItems="center" data-testid="fleet-connection" sx={{ flex: 'none' }}>
                <Box
                  sx={{
                    width: 7,
                    height: 7,
                    borderRadius: '50%',
                    bgcolor: connection.dot,
                  }}
                />
                <Typography
                  variant="body2"
                  color="text.secondary"
                  noWrap
                  title={connection.text}
                  data-fleet-stopping={(fleetStopping && !inRewind) || undefined}
                >
                  {connection.text}
                </Typography>
              </Stack>
            )}
            {/* Gone with the last stop, so that the next one does not find its panel open. */}
            {!elsewhere && !inRewind && estopStage(estop) !== null && (
              <EstopStatus
                estop={estop}
                stale={estopStale}
                noRobots={robots.length === 0}
                nowMs={wallTimeMs ?? 0}
                robotName={(robotId) => robotName(robotId) ?? robotId.slice(0, 8)}
                onSelectRobot={(robotId) => pickRobotOnMap([robotId])}
                onRelease={releaseEstop}
                onResume={resumeEveryRobot}
              />
            )}
            {!elsewhere && kpi && (
              <KpiStrip
                kpi={kpi}
                throughput={live ? throughput : null}
                rate={live ? rate : null}
                rateWindow={rateWindow}
                onRateWindow={chooseRateWindow}
                alarms={standingCritical}
                rewindAt={playClock}
                timeOf={stripTimeOf}
                robotName={robotNameIfKnown}
                held={heldSummary}
                onOpenHeld={openHeld}
                onPickRobot={pickRobotOnMap}
              />
            )}
          </>
        )}
      </Stack>

      {/*
       * Standing fleet-wide holds sit above the map, where the operator is looking; a band under the
       * map is missed. Feedback for an act just taken (seed error, order notice) stays below.
       */}
      {!inRewind && fleetLedgerStalled && (
        <Alert
          data-ledger-stalled
          severity="error"
          icon={<WarningAmberIcon fontSize="inherit" />}
          sx={{ flexShrink: 0 }}
        >
          {t('live.ledgerStalled')}
        </Alert>
      )}
      {!inRewind && fleetStreamBehind && (
        <Alert
          data-stream-behind
          severity="warning"
          icon={<WarningAmberIcon fontSize="inherit" />}
          sx={{ flexShrink: 0 }}
        >
          {t('live.streamBehind', { count: fleetStreamBehind.unsent, s: fleetStreamBehind.oldestS })}
        </Alert>
      )}

      {/* Map and operations panel */}
      {/* useFlexGap: margin-based spacing would offset the floor-switch cover, which is a child too. */}
      <Stack direction="row" spacing={1.5} useFlexGap sx={{ flex: 1, minHeight: 0, position: 'relative' }}>
        <Paper variant="outlined" sx={{ flex: 1, minWidth: 0, overflow: 'hidden', position: 'relative' }}>
          {/* Live only: a reservation is current state, not recorded for rewind. */}
          {!inRewind && live && world?.reserved && (
            <WorldSwapBand
              status={world}
              robotName={robotNameIfKnown}
              robotOffline={robotOffline}
              onSelectRobot={handleSelectRobot}
              onWithdraw={withdrawSwap}
            />
          )}
          <FleetMap
            solutionId={live?.id ?? null}
            mapId={live?.mapId ?? null}
            mapVersionId={live?.mapVersionId ?? null}
            robots={shownMarkers}
            selectedRobotId={selectedRobotId}
            selectedRobot={selectedRobot}
            selectedRobotAlarm={selectedRobotAlarm}
            alarms={displayAlarms}
            onOpenAlarms={openActiveAlarms}
            selectedRobotHeld={selectedRobot ? robotsHeld.get(selectedRobot.robotId) : undefined}
            onOpenHeld={openHeld}
            selectedRobotPayload={selectedRobotPayload}
            onSettlePayload={live ? settlePayload : undefined}
            onReleaseBreaker={live ? releaseSelectedBreaker : undefined}
            breakerBlockedReason={inRewind ? t('breaker.rewindBlocked') : undefined}
            // The fleet holds only the latest report: a rewind frame has no limits to ask for.
            loadDriveLimits={live && !inRewind ? loadDriveLimits : undefined}
            loadSettings={live && !inRewind ? loadSettings : undefined}
            payloadBlockedReason={inRewind ? t('payload.rewindBlocked') : undefined}
            onOpenOrders={openOrders}
            zoneStates={zoneStates}
            equipmentStates={equipmentStates}
            liveZones={doorZones}
            zones={displayZones}
            // A door is confirmed closed now, not at a moment of the past.
            onConfirmDoorClosed={live && !inRewind ? confirmDoor : undefined}
            doorRequest={doorRequest}
            robotRequest={robotRequest}
            nowMs={stripNowMs}
            onSelectRobot={handleSelectRobot}
            robotName={robotName}
            seeding={
              seeding && !inRewind
                ? {
                    label: seeding.label,
                    stage: seeding.pose ? 'review' : seeding.anchor ? 'heading' : 'position',
                    moving: seeding.send && Math.abs(placedRobot?.velocity ?? 0) > MOVING_MPS,
                    busy: seeding.busy,
                    error: seeding.error,
                  }
                : null
            }
            onSeedPoint={handleSeedPoint}
            onSeedCancel={cancelSeeding}
            onSeedSend={sendPlacedPose}
            onSeedRetake={retakePose}
            onSendPose={live ? startSendingPose : undefined}
            sendPoseBlocked={sendPoseBlocked}
            wallNowMs={inRewind ? null : wallTimeMs}
            onEmergencyStop={live ? stopOneRobot : undefined}
            emergencyStopBlocked={inRewind ? t('estopStatus.rewindBlocked') : undefined}
            stopAnswerOf={stopAnswerOf}
            onStartSeeding={startSeeding}
            onClearSeed={handleClearSeed}
            seedBusy={seedStore.saving !== null}
            hasSeed={selectedRobot?.seedPose != null}
            showEventMarks={rewind.showEventMarks}
            onToggleEventMarks={() => dispatch(rewindEventMarksToggled())}
            follow={activeFollow}
            onFollow={startFollow}
            onFollowHeadingUp={setFollowHeadingUp}
            onFollowEnd={endFollow}
            onFollowPause={pauseFollow}
            onFollowResume={resumeFollow}
          />
          {/* Live Rewind: the bar is always shown, the past overlay only during rewind. */}
          {playClock && (
            <RewindModeOverlay
              clockText={playClock}
              missing={frame ? null : rewind.error ? 'failed' : rewind.loading ? 'loading' : 'noRecord'}
            />
          )}
          {live && (
            <RewindBar
              mode={rewind.mode}
              speed={rewind.speed}
              playheadMs={rewind.playheadMs}
              windowStartMs={rewind.windowStartMs}
              windowEndMs={rewind.windowEndMs}
              liveNowMs={wallTimeMs}
              trackLengthMs={track?.lengthMs ?? null}
              spans={inRewind ? rewind.spans : (track?.spans ?? [])}
              atSpanEnd={rewind.atSpanEnd}
              connected={connectionStatus === 'connected'}
              robotName={robotNameIfKnown}
              marks={trackMarks}
              showEventMarks={rewind.showEventMarks}
              loading={rewind.loading}
              onEnter={enterRewind}
              onScrub={scrubRewind}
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
            width: opsPanelFolded ? 44 : 320,
            flex: 'none',
            overflow: 'hidden',
            transition: 'width .18s ease',
          }}
        >
          <OperationsPanel
            collapsed={opsPanelFolded}
            onToggleCollapse={() => {
              // Opening the panel while following is a wish to watch the fleet again: the follow
              // ends and the panel comes back as the person keeps it.
              if (activeFollow) {
                setFollow(null);
                if (opsPanelCollapsed) dispatch(opsPanelCollapseToggled());
                return;
              }
              dispatch(opsPanelCollapseToggled());
            }}
            filter={feedFilter}
            onFilterChange={handleFilter}
            statusFilter={statusFilter}
            onStatusFilterToggle={handleStatusFilter}
            events={visibleEvents}
            allEvents={displayTimeline}
            robots={visibleRobots}
            allRobots={displayRobots}
            robotName={robotNameIfKnown}
            missions={displayMissions}
            orders={displayOrders}
            onChangePriority={canChangePriority ? changePriority : undefined}
            activeAlarms={displayAlarms}
            nowMs={stripNowMs}
            // The badge and what clears it are about now, which the panel does not show during rewind.
            unreadAlarms={inRewind ? 0 : unreadAlarms}
            onLoadMore={inRewind ? undefined : loadMoreOps}
            moreAvailable={!inRewind && !opsMore.exhausted}
            moreLoading={opsMore.loading}
            moreError={opsMore.error}
            selectedRobotId={selectedRobotId}
            onSelectRobot={handleSelectRobot}
            onSelectDoor={handleSelectDoor}
            onAcknowledge={() => dispatch(alarmsAcknowledged())}
            onClear={inRewind ? undefined : clearFeed}
            onAddOrder={() => setOrderOpen(true)}
            addOrderBlocked={
              // No floor, no fleet to order from; the button also must not be live for the moment
              // the list is still being read, only to go dead while the floor connects.
              !live
                ? livesError && !livesLoading
                  ? t('live.unreadNoOrdersWhy', { detail: livesError })
                  : t(livesLoading ? 'live.unreadNoOrders' : 'live.none')
                : elsewhere
                ? t('live.servingOtherNoOrders')
                : inRewind
                ? t('rewind.noOrders')
                : fleetNotTaking
                  ? t(`live.${fleetNotTaking}NoOrders`)
                  : fleetDisconnected
                    ? t('live.disconnectedNoOrders')
                    : fleetStopping
                      ? t('live.stoppingNoOrders')
                      : fleetLedgerStalled
                        ? t('live.ledgerStalledNoOrders')
                        : null
            }
            countsKnown={inRewind ? known : connectionStatus === 'connected'}
            rewindAt={playClock}
            hiddenAhead={hiddenAhead}
            toWall={toWall}
            wallNowMs={wallTimeMs}
            held={liveHeld}
            onHoldMission={holdOrderMission}
            onResumeHeld={resumeHeld}
            onSettleHeld={settleHeld}
            onRedirectHeld={redirectHeld}
            onEnterPayloadId={enterHeldPayloadId}
            unreadable={liveUnreadable}
            onSettleUnreadable={settleUnreadable}
            solutionId={live?.id ?? null}
            crashLoops={inRewind ? undefined : crashLoops}
            onOpenCrashLoop={openCrashLoop}
          />
        </Paper>
        {switching && live && (
          <Box
            role="status"
            data-testid="fleet-live-switching"
            sx={{
              position: 'absolute',
              inset: 0,
              zIndex: 20,
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              gap: 1.5,
              bgcolor: 'background.default',
              borderRadius: 1,
            }}
          >
            <CircularProgress size={22} thickness={5} />
            <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 700, color: 'text.secondary' }}>
              {t('live.switching', { name: live.name })}
            </Typography>
          </Box>
        )}
        {elsewhere && (
          <Box
            role="status"
            data-testid="fleet-served-elsewhere"
            sx={{
              position: 'absolute',
              inset: 0,
              zIndex: 20,
              display: 'flex',
              flexDirection: 'column',
              alignItems: 'center',
              justifyContent: 'center',
              gap: 1,
              bgcolor: 'background.default',
              borderRadius: 1,
            }}
          >
            <WarningAmberIcon sx={{ color: 'warning.main', fontSize: 24 }} />
            <Typography sx={{ fontSize: fs.bodyStrong, fontWeight: 700, color: 'text.primary' }}>
              {t('live.servingOther')}
            </Typography>
            {elsewhere.name !== null && (
              <Typography sx={{ fontSize: fs.body, color: 'text.secondary' }}>
                {t('live.servingOtherName', { name: elsewhere.name })}
              </Typography>
            )}
          </Box>
        )}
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
        open={orderOpen && !inRewind}
        onClose={() => setOrderOpen(false)}
        robots={robots}
        solutionId={live?.id ?? null}
        onSubmitted={(notice) => setOrderNotice(notice)}
        alarms={liveAlarms}
      />
      <FleetSettings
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
          {rewind.error === 'unavailable'
            ? t('rewind.unavailable')
            : t('rewind.loadFailed', { detail: rewind.error.detail })}
        </Alert>
      )}
    </Stack>
  );
}
