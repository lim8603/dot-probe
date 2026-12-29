import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import {
  Box,
  Button,
  Chip,
  Divider,
  IconButton,
  InputBase,
  List,
  ListItemButton,
  ListItemText,
  Menu,
  MenuItem,
  Paper,
  Popover,
  Stack,
  Tooltip,
  Typography,
  alpha,
  useTheme,
} from '@mui/material';
import {
  Add as ZoomInIcon,
  CropFree as FitIcon,
  Remove as ZoomOutIcon,
  Search as SearchIcon,
  Visibility as LayersIcon,
} from '../../components/icons';
import { useTranslation } from 'react-i18next';
import { fs } from '../../theme/tokens';
import { equipmentTypeName } from '../../lib/systemNames';

import EmptyState from '../../components/EmptyState';
import LayoutCanvas, {
  type EquipmentLiveState,
  type LiveZoneShape,
  type MapFollow,
  type MapViewApi,
  type RobotMarker,
  type ZoneOccupancy,
} from '../layout/LayoutCanvas';
import { useMapBackground } from '../layout/useMapBackground';
import { MAP_INSET, mapNotice, mapSurface } from '../layout/mapChrome';
import { statusLegendSrc } from '../layout/statusMark';
import {
  effectiveEnabled,
  isOverridePending,
  overrideBlockKey,
  type OverrideKind,
  type OverrideMap,
  overrideOf,
  overrideErrorText,
  useSolutionOverrides,
} from './useSolutionOverrides';
import MapObjectPopup, { type DoorCard, type MapObjectKind } from './MapObjectPopup';
import OffObjectsBadge from './OffObjectsBadge';
import { usePermission } from '../auth/usePermission';
import { portEnabled } from '../layout/overlayTypes';
import type { EditorSelection } from '../layout/LayoutCanvas';
import { useOverlayDocument } from '../layout/useOverlayDocument';
import type { OverlayDocument } from '../layout/overlayTypes';
import { EMPTY_OVERLAY } from '../layout/overlayTypes';
import { outlineContains } from '../layout/zoneArea';
import { DEFAULT_SITE_EXTENT } from '../layout/mapProjection';
import { OVERLAY_LAYER_KEYS, type OverlayLayerKey } from '../layout/editorTools';
import RobotPopup, { type PopupRedirect } from './RobotPopup';
import RobotNavigation, { NAVIGATION_BOTTOM_PX } from './RobotNavigation';
import { nearestNode } from './nearestNode';
import SignalCard from './SignalCard';
import { mediaOf, mediumShown, nodeNear, zoneKey, type SignalMedium, type SignalPeriod, type SignalZone } from './signalMap';
import { useSignalMap } from './useSignalMap';
import { placeLabel, routeEnds } from './fleetPlaces';
import type { PayloadSettleResult, RobotPayload } from './payloadMemory';
import { NON_MODAL, useCloseOnOutsidePress, useNonModalHost } from './nonModalPanel';
import CheckMenuItem from '../../components/CheckMenuItem';
import type { LiveDriveLimits } from './driveLimitsLive';
import type { HeldMission } from './heldApi';
import type { AlarmLive, Robot, ZoneLive } from './fleetTypes';
import type { StopAnswer } from './estop';
import { doorHolders, doorLeftOpen, isDoor } from './doors';
import { formatElapsed } from './alarmText';
import type { RobotSettingsLive } from '../master/robotSettingsTypes';
import { useAppDispatch, useAppSelector } from '../../app/hooks';
import { isRewinding } from './fleetSlice';
import { notificationEnqueued } from '../ui/uiSlice';
import { useStableValue } from '../../hooks/useStableValue';

export interface FleetMapProps {
  /** Live solution being monitored; null shows the empty state. */
  solutionId: string | null;
  /** Background map pinned by that solution. */
  mapId: string | null;
  /** Pinned background map version; monitoring draws this version's tiles. */
  mapVersionId: string | null;
  robots: RobotMarker[];
  selectedRobotId: string | null;
  /** Display name of a robot by id, also for one that is not on the map. */
  robotName: (robotId: string) => string;
  /** Full state of the selected robot; the popup also shows battery and connection. */
  selectedRobot: Robot | null;
  /** The held mission locking the selected robot, if any. */
  selectedRobotHeld?: HeldMission | null;
  /** Opens the held list in the operations panel. */
  onOpenHeld?: () => void;
  /** Highest-grade active alarm on the selected robot; the popup's reason line. */
  selectedRobotAlarm?: AlarmLive | null;
  /** Standing alarms, where the popup's self-check steps find the alarms they raised. */
  alarms?: readonly AlarmLive[];
  /** Opens the alarm lane's active list. */
  onOpenAlarms?: () => void;
  /** The selected robot's payload memory and sensor (ADR-035); see `RobotPopup`. */
  selectedRobotPayload?: RobotPayload | null;
  onSettlePayload?: (aboard: boolean) => Promise<PayloadSettleResult>;
  payloadBlockedReason?: string;
  onReleaseBreaker?: () => Promise<void>;
  breakerBlockedReason?: string;
  /** Opens the order lane, where a robot's work under way is. */
  onOpenOrders?: () => void;
  /** Reads the selected robot's reported drive limits; see `RobotPopup`. */
  loadDriveLimits?: (signal: AbortSignal) => Promise<LiveDriveLimits>;
  /** Reads what the robot makes of its model's settings; without it the row is not shown. */
  loadSettings?: (signal: AbortSignal) => Promise<RobotSettingsLive>;
  /** Zone id to occupancy; zones absent from the frame stay empty. */
  zoneStates?: Record<string, ZoneOccupancy>;
  /** Equipment id to live state (chargers, mainly). */
  equipmentStates?: Record<string, EquipmentLiveState>;
  /** Zones the fleet draws itself (doors'); see `LiveZoneShape`. */
  liveZones?: LiveZoneShape[];
  /** The frame's zones, where a door's popup reads who holds the door. */
  zones?: readonly ZoneLive[];
  /** A person saw a door closed on site; absent while that cannot be said (rewind, no live fleet). */
  onConfirmDoorClosed?: (doorId: string) => Promise<'confirmed' | 'notOpen'>;
  /** Picks a door on the map and moves the view to it, as an alarm row about it asks. */
  doorRequest?: { doorId: string; at: number } | null;
  /**
   * Moves the view to a robot picked off the map (a strip cell), once per request; the selection
   * itself arrives through `selectedRobotId`. It competes with object picks like any other pick.
   */
  robotRequest?: { robotId: string; at: number } | null;
  /** Display time in sim ms (live = latest frame, rewind = playhead), for how long an alarm stood. */
  nowMs?: number | null;
  onSelectRobot: (robotId: string | null) => void;
  /**
   * Initial pose placement in progress: clicks place coordinates instead of selecting, and the
   * cursor and a banner say so. Without that, users would read robots no longer being selectable as a
   * fault.
   */
  seeding?: SeedingState | null;
  onSeedPoint?: (x: number, y: number) => void;
  onSeedCancel?: () => void;
  /** Sends the position placed, in its `review` stage. */
  onSeedSend?: () => void;
  /** Places the position again from the start. */
  onSeedRetake?: () => void;
  /** Starts placing a position to send to a robot (the popup's button, a robot's menu); hidden when omitted. */
  onSendPose?: (robotId: string) => void;
  /** Why no position can be sent to the robot now; `undefined` = one can. */
  sendPoseBlocked?: (robotId: string) => string | undefined;
  /** The fleet's wall clock; `null` during rewind. */
  wallNowMs?: number | null;
  /** Stops one robot at once; hidden when omitted. */
  onEmergencyStop?: (robotId: string) => Promise<void>;
  emergencyStopBlocked?: string;
  stopAnswerOf?: (robotId: string) => StopAnswer | 'unseen';
  /** Starts placing a robot's stored initial pose, which only the screen draws; hidden when omitted. */
  onStartSeeding?: (robotId: string) => void;
  onClearSeed?: () => void;
  seedBusy?: boolean;
  hasSeed?: boolean;
  /**
   * Whether event markers show on the rewind timeline; with many robots they cover the track. The
   * toggle lives in the display options menu.
   */
  showEventMarks?: boolean;
  onToggleEventMarks?: () => void;
  /**
   * The robot followed in navigation mode and whether the map turns with its heading; `null` when
   * none. While it is on, the view rides on that robot and the navigation chrome takes the place of
   * the toolbar and the robot's popup.
   */
  follow?: { robotId: string; headingUp: boolean; paused?: boolean } | null;
  /** Starts following a robot (the popup's button, a robot's menu); hidden when omitted. */
  onFollow?: (robotId: string) => void;
  onFollowHeadingUp?: (headingUp: boolean) => void;
  /** Ends the follow: its button, Esc. */
  onFollowEnd?: () => void;
  /** A drag of the map: the view stays where the person moved it until they resume. */
  onFollowPause?: () => void;
  /** Brings a paused follow back onto the robot. */
  onFollowResume?: () => void;
}

/**
 * Placing a robot on the map: click the position, then the heading. A position to be sent to the robot
 * is then looked over before it goes, since a heading read the wrong way round sends it off wrong.
 */
export interface SeedingState {
  /** Display name of the target robot (serial first). */
  label: string;
  /** `position` and `heading` wait for a click, `review` for the word to send. */
  stage: 'position' | 'heading' | 'review';
  /** The robot is driving, so it may refuse. */
  moving?: boolean;
  busy?: boolean;
  /** Why the last sending failed. */
  error?: string | null;
}

/** Monitoring display options: the five overlay layers plus route and trail. */
type FleetLayerKey = OverlayLayerKey | 'paths';

const FLEET_LAYER_KEYS: readonly FleetLayerKey[] = [...OVERLAY_LAYER_KEYS, 'paths'];

/** The four kinds toolbar search finds; it locates a map object by name and moves the view there. */
type SearchKind = 'robot' | 'equipment' | 'node' | 'zone';

interface SearchHit {
  kind: SearchKind;
  id: string;
  name: string;
  /** Status for robots and equipment, id for nodes, category for zones. */
  sub: string | null;
  at: [number, number] | null;
}

/** Px the rewind bar covers at the bottom of the map; the canvas and the navigation chrome keep clear of it. */
const REWIND_BAR_PX = 88;

/**
 * A robot menu row: a finger's height. Doubled to outrank the menu's own rule that drops its rows to
 * their content height on wider screens, which a robot's screen is.
 */
const ROBOT_MENU_ROW = { '&&': { minHeight: 44 }, fontSize: fs.body } as const;

/** Width of the search menu, the same as the display options menu. */
const SEARCH_WIDTH = 238;

/** No override: every object as designed. */
const NO_OVERRIDES: OverrideMap = new Map();

/** Robot statuses in the legend's order, read across. */
const STATUS_LEGEND = ['Ready', 'Working', 'Charging', 'Fault', 'Offline', 'Starting'] as const;

/** One empty list for an absent prop, so the popup's props keep their identity between renders. */
const NO_ALARMS: readonly AlarmLive[] = [];
const NO_ZONES: readonly ZoneLive[] = [];

// Port count badges hide robot labels in monitoring, so they start off and are enabled in display options.
const DEFAULT_VISIBLE: Record<FleetLayerKey, boolean> = {
  zones: true,
  links: true,
  nodes: true,
  ports: false,
  equipments: true,
  paths: true,
};

/** Two polylines through the same points, in order. */
function sameLine(a: Array<[number, number]> | null, b: Array<[number, number]> | null): boolean {
  if (a === null || b === null) return a === b;
  return a.length === b.length && a.every(([x, y], i) => x === b[i][0] && y === b[i][1]);
}

/**
 * The **remaining** planned route of the selected robot: from its current position along the
 * remaining node chain. The server sends the whole chain (node ids), and coordinates come from the
 * overlay nodes, so the route and the route graph share one geometry and the route visibly runs on
 * the graph. Nodes already passed are cut at the segment closest to the robot.
 */
function remainingRoute(
  route: string[],
  nodes: Array<{ id: string; position: { x: number; y: number } }>,
  from: { x: number; y: number },
): Array<[number, number]> | null {
  const nodeAt = new Map(nodes.map((n) => [n.id, n.position]));
  const chain = route.flatMap((id): Array<[number, number]> => {
    const p = nodeAt.get(id);
    return p ? [[p.x, p.y]] : [];
  });
  if (chain.length === 0) return null;
  if (chain.length === 1) return [[from.x, from.y], chain[0]];

  // Find the segment closest to the robot (point-to-segment distance); the route remains from its end.
  let bestSegment = 0;
  let bestDistance = Number.POSITIVE_INFINITY;
  for (let i = 0; i < chain.length - 1; i += 1) {
    const [ax, ay] = chain[i];
    const [bx, by] = chain[i + 1];
    const abx = bx - ax;
    const aby = by - ay;
    const lengthSq = abx * abx + aby * aby;
    const t = lengthSq === 0 ? 0 : Math.max(0, Math.min(1, ((from.x - ax) * abx + (from.y - ay) * aby) / lengthSq));
    const dx = from.x - (ax + abx * t);
    const dy = from.y - (ay + aby * t);
    const distance = dx * dx + dy * dy;
    if (distance < bestDistance) {
      bestDistance = distance;
      bestSegment = i;
    }
  }
  return [[from.x, from.y], ...chain.slice(bestSegment + 1)];
}

/**
 * Toolbar search results. Its own component so the candidates are built only while the popover
 * is open: a closed popover renders no children, while the robot list changes every frame.
 */
function SearchResults({
  query,
  robots,
  doc,
  equipmentStates,
  onPick,
}: {
  query: string;
  robots: RobotMarker[];
  doc: OverlayDocument | null;
  equipmentStates?: Record<string, EquipmentLiveState>;
  onPick: (hit: SearchHit) => void;
}) {
  const { t } = useTranslation('fleet');
  const { t: ts } = useTranslation('solution');
  /**
   * Search candidates: filtering over the four lists monitoring already holds (no extra request).
   * An empty query lists everything, so what can be found is visible first. Matches names and ids
   * (`R-018`, "charger C1").
   */
  const searchHits = useMemo<SearchHit[]>(() => {
    const q = query.trim().toLowerCase();
    const matches = (...texts: Array<string | null | undefined>) =>
      q === '' || texts.some((text) => text != null && text.toLowerCase().includes(q));
    const hits: SearchHit[] = [];
    for (const r of robots) {
      if (matches(r.label, r.robotId)) {
        hits.push({
          kind: 'robot',
          id: r.robotId,
          name: r.label,
          sub: r.status ? t(`status.${r.status}`) : t('status.unknown'),
          at: [r.x, r.y],
        });
      }
    }
    for (const eq of doc?.equipments ?? []) {
      const name = eq.label ?? equipmentTypeName(ts, eq);
      if (matches(name, eq.id)) {
        const live = equipmentStates?.[eq.id];
        hits.push({
          kind: 'equipment',
          id: eq.id,
          name,
          sub: live ? t(`map.equipmentState.${live}`) : eq.type_name ? equipmentTypeName(ts, eq) : null,
          at: [eq.pose.x, eq.pose.y],
        });
      }
    }
    for (const n of doc?.nodes ?? []) {
      if (matches(n.label, n.id)) {
        hits.push({ kind: 'node', id: n.id, name: n.label ?? n.id, sub: n.label ? n.id : null, at: [n.position.x, n.position.y] });
      }
    }
    for (const z of doc?.zones ?? []) {
      if (matches(z.name, z.id)) {
        const count = z.polygon.length;
        const at: [number, number] = [
          z.polygon.reduce((s, [x]) => s + x, 0) / count,
          z.polygon.reduce((s, [, y]) => s + y, 0) / count,
        ];
        hits.push({ kind: 'zone', id: z.id, name: z.name || z.id, sub: t('override.zoneTaxonomy', { taxonomy: z.taxonomy }), at });
      }
    }
    return hits;
  }, [query, robots, doc, equipmentStates, t, ts]);
  return (
    <List dense disablePadding sx={{ maxHeight: 280, overflowY: 'auto' }}>
      {searchHits.map((hit) => (
        <ListItemButton key={`${hit.kind}:${hit.id}`} onClick={() => onPick(hit)} sx={{ py: 0.5, gap: 1 }} data-testid="map-search-hit">
          <ListItemText
            primary={hit.name}
            secondary={hit.sub}
            slotProps={{ primary: { noWrap: true, fontSize: fs.body }, secondary: { noWrap: true, fontSize: fs.help } }}
          />
          <Chip variant="outlined" label={t(`map.searchKind.${hit.kind}`)} sx={{ height: 18, fontSize: fs.micro }} />
        </ListItemButton>
      ))}
      {searchHits.length === 0 && (
        <Typography variant="body2" color="text.secondary" sx={{ px: 1.5, py: 1.5 }}>
          {t('map.searchEmpty')}
        </Typography>
      )}
    </List>
  );
}

/**
 * Real-time monitoring map.
 *
 * Uses the editor's **canvas** read-only: `LayoutCanvas` already draws the background tiles
 * (ADR-028), zones and routes, and monitoring adds the robot layer on top. A separate 2D renderer
 * would duplicate the coordinate system, tile pyramid and minimap, against the single-engine
 * (OpenLayers) decision of ADR-023.
 *
 * Background and overlay come from the **selected live solution**: its pinned background map
 * version supplies tiles and extent, and its overlay document supplies zones and routes.
 */
export default function FleetMap({
  solutionId,
  mapId,
  mapVersionId,
  robots,
  selectedRobotId,
  robotName,
  selectedRobot,
  selectedRobotAlarm = null,
  alarms = NO_ALARMS,
  onOpenAlarms,
  selectedRobotHeld = null,
  onOpenHeld,
  selectedRobotPayload = null,
  onSettlePayload,
  payloadBlockedReason,
  onReleaseBreaker,
  breakerBlockedReason,
  loadDriveLimits,
  loadSettings,
  onOpenOrders,
  zoneStates,
  equipmentStates,
  liveZones,
  zones = NO_ZONES,
  onConfirmDoorClosed,
  doorRequest = null,
  robotRequest = null,
  nowMs = null,
  onSelectRobot,
  seeding = null,
  onSeedPoint,
  onSeedCancel,
  onSeedSend,
  onSeedRetake,
  onSendPose,
  sendPoseBlocked,
  wallNowMs = null,
  onEmergencyStop,
  emergencyStopBlocked,
  stopAnswerOf,
  onStartSeeding,
  onClearSeed,
  seedBusy = false,
  hasSeed = false,
  showEventMarks = true,
  onToggleEventMarks,
  follow = null,
  onFollow,
  onFollowHeadingUp,
  onFollowEnd,
  onFollowPause,
  onFollowResume,
}: FleetMapProps) {
  const { t } = useTranslation('fleet');
  const { t: tc } = useTranslation('common');
  const { t: ts } = useTranslation('solution');
  const theme = useTheme();
  const { background } = useMapBackground(mapId, mapVersionId);
  const { doc } = useOverlayDocument(solutionId ?? undefined);
  // The canvas rebuilds zone, node, port and equipment features only when `renderKey` changes. The
  // monitor never drags, so every new document gets a new key: otherwise a document that arrives
  // after the map was built is never drawn, and a switch keeps the previous solution's objects.
  // Adjusted during render rather than in an effect, so the frame that shows the document draws it.
  const [docKey, setDocKey] = useState({ doc, key: 0 });
  if (docKey.doc !== doc) setDocKey({ doc, key: docKey.key + 1 });
  // Runtime override layer (ADR-068). The overlay is the **design source** and can draw disabled
  // objects; this list says what is disabled now.
  const dispatch = useAppDispatch();
  const overrideFailed = useCallback(
    (kind: OverrideKind, error: unknown) =>
      dispatch(notificationEnqueued(overrideErrorText(t, kind, error), 'error')),
    [dispatch, t],
  );
  const overrides = useSolutionOverrides(solutionId ?? undefined, overrideFailed);
  // What is off now says nothing of a past moment, and a recording holds it for robots only: during
  // rewind the map draws the design, lists nothing as off and changes nothing.
  const inRewind = useAppSelector(isRewinding);
  const shownOverrides = inRewind ? NO_OVERRIDES : overrides.map;
  const [view, setView] = useState<MapViewApi | null>(null);
  const [visibility, setVisibility] = useState<Record<FleetLayerKey, boolean>>(DEFAULT_VISIBLE);
  const [layerMenuAt, setLayerMenuAt] = useState<HTMLElement | null>(null);
  // The signal map is for a person looking into the wireless, not for watching the floor, so it is
  // off until asked for.
  const [signalOn, setSignalOn] = useState(false);
  const [signalDays, setSignalDays] = useState<SignalPeriod>(7);
  const [signalMedium, setSignalMedium] = useState<SignalMedium | null>(null);
  const [signalDrops, setSignalDrops] = useState(false);
  const [signalZone, setSignalZone] = useState<string | null>(null);
  const signalMap = useSignalMap({ on: signalOn, solutionId, days: signalDays, withDrops: signalDrops });
  const signalMedia = useMemo(() => mediaOf(signalMap.read?.cells ?? null), [signalMap.read]);
  const mediumNow = mediumShown(signalMedia, signalMedium);
  const signalZones = useMemo(
    () => signalMap.read?.zones?.zones.filter((zone) => zone.medium === mediumNow) ?? [],
    [signalMap.read, mediumNow],
  );
  const signalMarks = useMemo(() => {
    const { cells, drops } = signalMap.read ?? {};
    if (!cells) return null;
    return {
      cellM: cells.window.cell_m,
      cells: cells.cells.filter((cell) => cell.medium === mediumNow),
      drops: (signalDrops ? (drops?.drops ?? []) : [])
        .filter((drop) => drop.medium === mediumNow)
        .map((drop) => ({ from: [drop.from_x, drop.from_y] as [number, number], to: [drop.to_x, drop.to_y] as [number, number] })),
      picked: signalZones.find((zone) => zoneKey(zone) === signalZone) ?? null,
    };
  }, [signalMap.read, mediumNow, signalDrops, signalZones, signalZone]);
  // A robot's menu, opened on its marker by a right click or a long press, at the page point.
  const [robotMenu, setRobotMenu] = useState<{ robotId: string; x: number; y: number } | null>(null);
  // What the navigation's bottom cards take; one row until they report a wrap.
  const [navigationBottom, setNavigationBottom] = useState(NAVIGATION_BOTTOM_PX);
  const menuRobot = robotMenu ? (robots.find((r) => r.robotId === robotMenu.robotId) ?? null) : null;
  // Toolbar search shares its place with the display options menu: opening one closes the other.
  const [searchAt, setSearchAt] = useState<HTMLElement | null>(null);
  const [query, setQuery] = useState('');
  const layerPanelRef = useRef<HTMLDivElement | null>(null);
  const searchPanelRef = useRef<HTMLDivElement | null>(null);
  const layerMenuHost = useNonModalHost();
  const searchHost = useNonModalHost();
  const closeSearch = () => {
    setSearchAt(null);
    setQuery('');
  };
  useCloseOnOutsidePress(layerMenuAt, layerPanelRef, () => setLayerMenuAt(null));
  useCloseOnOutsidePress(searchAt, searchPanelRef, closeSearch);
  /**
   * World object picked on the map (ADR-068), stored **bound to the live solution**.
   *
   * Bound because after a live solution change the previous solution's object id would remain and its
   * popup would point at a missing object; clearing it in an effect would show that state for a frame.
   *
   * It **competes with robot selection**: there is one popup anchor, and showing both would leave
   * unclear whose enabled switch it is. Picking one clears the other.
   */
  const [objectPick, setObjectPick] = useState<{
    solution: string | null;
    sel: EditorSelection | null;
    /** When it was picked (`performance.now()`), against a door the alarm lane asks for. */
    at: number;
  } | null>(null);
  const pickObject = useCallback(
    (sel: EditorSelection | null) => setObjectPick({ solution: solutionId, sel, at: performance.now() }),
    [solutionId],
  );
  // A door the alarm lane asked for and a pick on the map compete like any two picks: the later
  // one wins, decided here rather than reset in an effect.
  const picked = useMemo<EditorSelection | null>(() => {
    const mapPick = objectPick && objectPick.solution === solutionId ? objectPick : null;
    // A robot asked for later than both leaves the popup anchor to the robot.
    if (robotRequest !== null && robotRequest.at > Math.max(mapPick?.at ?? -1, doorRequest?.at ?? -1)) {
      return null;
    }
    if (doorRequest !== null && (mapPick === null || doorRequest.at > mapPick.at)) {
      return { kind: 'equipment', id: doorRequest.doorId };
    }
    return mapPick?.sel ?? null;
  }, [objectPick, solutionId, doorRequest, robotRequest]);
  const canOverride = usePermission('fleet:override');
  // Permission first, then Fleet having taken the start (ADR-084): a state, so the switch stays
  // visible and says why it is disabled.
  const overrideBlock = overrideBlockKey(canOverride, overrides.fleetReady);
  const objectBlock = inRewind ? 'override.rewindUnrecorded' : overrideBlock;
  const robotBlock = inRewind ? 'override.rewindBlocked' : overrideBlock;

  /**
   * Effective enabled state: **the override if present, otherwise the design value** (ADR-068).
   *
   * Five of the canvas's `SelectionKind` values match five of the six override kinds word for word,
   * so they pass through as is; the sixth, `robot`, is read by the marker side.
   */
  const enabledOf = useCallback(
    (kind: string, id: string, design: boolean) =>
      effectiveEnabled(shownOverrides, kind as OverrideKind, id, design),
    [shownOverrides],
  );

  // Kept between renders, as the map repaints its equipment whenever these change.
  const equipmentStateLabels = useMemo(
    () => ({
      leftOpen: t('door.leftOpenTag'),
      fault: t('map.equipmentState.fault'),
      offline: t('map.equipmentState.offline'),
    }),
    [t],
  );

  const backgroundTiles = useMemo(
    () =>
      background && mapId
        ? { mapId, versionId: background.version.id, maxZoom: background.version.tile_max_zoom }
        : undefined,
    [background, mapId],
  );

  // The popup sticks to the marker's coordinates; looking it up in the marker list keeps it in step
  // with pan and zoom.
  const selectedMarker = useMemo(
    () => robots.find((r) => r.robotId === selectedRobotId) ?? null,
    [robots, selectedRobotId],
  );

  // Navigation mode: the followed robot is the selected one, and the canvas rides on its marker.
  const following = follow !== null && selectedRobot !== null && follow.robotId === selectedRobot.robotId;
  const followX = following && selectedMarker ? selectedMarker.x : null;
  const followY = following && selectedMarker ? selectedMarker.y : null;
  const followTheta = following && selectedMarker ? selectedMarker.theta : 0;
  const followHeadingUp = follow?.headingUp ?? true;
  const followPaused = following && follow?.paused === true;
  const mapFollow = useMemo<MapFollow | null>(
    () =>
      following
        ? {
            at: followX !== null && followY !== null ? [followX, followY] : null,
            theta: followTheta,
            headingUp: followHeadingUp,
            paused: followPaused,
          }
        : null,
    [following, followX, followY, followTheta, followHeadingUp, followPaused],
  );
  // The nearest node and how to bring the robot onto it, read against what the site uses now.
  const near = useMemo(
    () =>
      doc && followX !== null && followY !== null
        ? nearestNode(doc, { x: followX, y: followY, theta: followTheta }, enabledOf)
        : null,
    [doc, followX, followY, followTheta, enabledOf],
  );

  /**
   * Finds the picked object in the overlay and produces everything its popup needs.
   *
   * The coordinates are decided here because the five kinds carry different geometry (polygon,
   * point, line) and the popup must sit **on the object**; the canvas takes the anchor only as a
   * coordinate.
   */
  const objectCard = useMemo(() => {
    if (!picked || !doc) return null;
    const kind = picked.kind as MapObjectKind;
    const t1 = (v: string | undefined | null) => (v && v.length > 0 ? v : null);

    switch (kind) {
      case 'zone': {
        const zone = doc.zones.find((z) => z.id === picked.id);
        if (!zone) return null;
        // The **vertex average**, not the centroid: it usually lands inside concave zones too, and a
        // one-line computation leaves nothing to get wrong.
        const n = zone.polygon.length;
        const at: [number, number] = [
          zone.polygon.reduce((s, [x]) => s + x, 0) / n,
          zone.polygon.reduce((s, [, y]) => s + y, 0) / n,
        ];
        return {
          kind,
          id: zone.id,
          name: t1(zone.name),
          detail: t('override.zoneTaxonomy', { taxonomy: zone.taxonomy }),
          design: zone.enabled ?? true,
          at,
        };
      }
      case 'node': {
        const node = doc.nodes.find((n) => n.id === picked.id);
        if (!node) return null;
        return {
          kind,
          id: node.id,
          name: t1(node.label),
          detail: null,
          design: node.enabled ?? true,
          at: [node.position.x, node.position.y] as [number, number],
        };
      }
      case 'link': {
        const link = doc.links.find((l) => l.id === picked.id);
        if (!link) return null;
        const from = doc.nodes.find((n) => n.id === link.from);
        const to = doc.nodes.find((n) => n.id === link.to);
        if (!from || !to) return null;
        return {
          kind,
          id: link.id,
          name: t1(`${from.label ?? from.id} → ${to.label ?? to.id}`),
          detail: null,
          design: link.enabled ?? true,
          at: [
            (from.position.x + to.position.x) / 2,
            (from.position.y + to.position.y) / 2,
          ] as [number, number],
        };
      }
      case 'port': {
        const port = doc.ports.find((pt) => pt.id === picked.id);
        if (!port) return null;
        const contact = doc.nodes.find((n) => n.id === port.node_id);
        if (!contact) return null;
        return {
          kind,
          id: port.id,
          name: t1(port.label),
          // Only ports have two design layers: the placement override covers the instance design value,
          // and the runtime override sits on top of that effective value. See ADR-066.
          detail: port.level == null ? null : t('override.portLevel', { level: port.level }),
          design: portEnabled(port),
          at: [contact.position.x, contact.position.y] as [number, number],
        };
      }
      case 'equipment': {
        const eq = doc.equipments.find((e) => e.id === picked.id);
        if (!eq) return null;
        return {
          kind,
          id: eq.id,
          name: t1(eq.label ?? equipmentTypeName(ts, eq)),
          detail: t1(equipmentTypeName(ts, eq)),
          design: eq.enabled ?? true,
          at: [eq.pose.x, eq.pose.y] as [number, number],
        };
      }
      default:
        return null;
    }
  }, [picked, doc, t, ts]);

  // A door the alarm lane asked for comes into view; moving the view is the only thing done here.
  const requestedDoor = doorRequest?.doorId ?? null;
  const requestedAt = doorRequest?.at ?? null;
  useEffect(() => {
    if (requestedDoor === null || requestedAt === null) return;
    const eq = doc?.equipments.find((e) => e.id === requestedDoor);
    if (eq) view?.centerOn(eq.pose.x, eq.pose.y);
  }, [requestedDoor, requestedAt, doc, view]);

  // A robot a strip cell asked for comes into view once. It keeps moving after that, and the view
  // must not chase it; a robot with no pose on the map is selected without moving the view.
  const robotCenteredFor = useRef<number | null>(null);
  useEffect(() => {
    if (robotRequest === null || !view || robotCenteredFor.current === robotRequest.at) return;
    robotCenteredFor.current = robotRequest.at;
    const marker = robots.find((r) => r.robotId === robotRequest.robotId);
    if (marker) view.centerOn(marker.x, marker.y);
  }, [robotRequest, robots, view]);

  // Doors this console confirmed closed, with who and when: the popup's line once the alarm is gone.
  const userName = useAppSelector((s) => s.auth.user?.name ?? null);
  const [doorConfirmed, setDoorConfirmed] = useState<Record<string, { by: string; at: string }>>({});
  const robotNames = useMemo(() => new Map(robots.map((r) => [r.robotId, r.label])), [robots]);

  /** A picked door's live facts: who holds its zone, a left-open alarm, and the confirmation. */
  const doorCard = useMemo<DoorCard | null>(() => {
    if (!objectCard || objectCard.kind !== 'equipment' || !doc) return null;
    const eq = doc.equipments.find((e) => e.id === objectCard.id);
    if (!eq || !isDoor(eq)) return null;
    const nameOf = (id: string) => robotNames.get(id) ?? id.slice(0, 8);
    const holders = doorHolders(zones, eq.id);
    const alarm = doorLeftOpen(alarms, eq.id);
    const params = alarm?.params ?? {};
    return {
      name: objectCard.name ?? eq.id,
      holders: [
        ...holders.occupants.map((id) => ({ kind: 'occupied' as const, name: nameOf(id) })),
        ...holders.reserved.map((id) => ({ kind: 'reserved' as const, name: nameOf(id) })),
      ],
      leftOpen: alarm
        ? {
            robot: params.robot ? nameOf(params.robot) : '—',
            task: params.task ? params.task.slice(0, 8) : '—',
            stage: params.stage ?? '—',
            elapsed: formatElapsed(nowMs, alarm.raised_at_ms),
          }
        : null,
      confirmed: inRewind ? null : (doorConfirmed[eq.id] ?? null),
      onConfirm: onConfirmDoorClosed
        ? async () => {
            const result = await onConfirmDoorClosed(eq.id);
            if (result === 'confirmed') {
              setDoorConfirmed((prev) => ({
                ...prev,
                [eq.id]: {
                  by: userName ?? '—',
                  at: new Date().toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' }),
                },
              }));
            }
            return result;
          }
        : undefined,
      confirmBlocked: onConfirmDoorClosed ? undefined : t('door.blocked'),
    };
  }, [objectCard, doc, robotNames, zones, alarms, nowMs, inRewind, doorConfirmed, onConfirmDoorClosed, userName, t]);

  /**
   * Popup anchor for a robot whose position is unknown.
   *
   * Unlocalized robots have no marker, since there is nothing to draw. A popup attached only to
   * markers would make initial pose placement unreachable for exactly the robots that need a seed
   * most. Anchoring at the site center lets the popup appear, and the popup itself says "position
   * unknown".
   *
   * The site **extent center** is used rather than the view center: the initial view fits the site,
   * so it is effectively the screen center, and the popup does not slide with pan and zoom.
   */
  const popupAnchor = useMemo<[number, number] | null>(() => {
    // A picked object places the popup on itself; it competes with the robot, so only one applies.
    if (objectCard) return objectCard.at;
    if (selectedMarker) return [selectedMarker.x, selectedMarker.y];
    if (!selectedRobot) return null;
    const [minX, minY, maxX, maxY] = background?.extent ?? DEFAULT_SITE_EXTENT;
    return [(minX + maxX) / 2, (minY + maxY) / 2];
  }, [objectCard, selectedMarker, selectedRobot, background]);

  /**
   * Display name of what an override row points at, for the "disabled right now" list.
   *
   * It lives here because the list carries only `{kind, object_id}` and names exist only in the
   * overlay. Robots are not in the overlay and are named by `robotName`. Returns `null` when nothing
   * matches so the list shows the id instead; orphan rows carried across a promotion look like that,
   * and the operator can delete them. See ADR-068.
   */
  const overrideName = useCallback(
    (kind: OverrideKind, objectId: string): string | null => {
      if (kind === 'robot') return robotName(objectId);
      if (!doc) return null;
      switch (kind) {
        case 'zone':
          return doc.zones.find((z) => z.id === objectId)?.name ?? null;
        case 'node':
          return doc.nodes.find((n) => n.id === objectId)?.label ?? null;
        case 'link': {
          const link = doc.links.find((l) => l.id === objectId);
          if (!link) return null;
          const from = doc.nodes.find((n) => n.id === link.from);
          const to = doc.nodes.find((n) => n.id === link.to);
          return `${from?.label ?? link.from} → ${to?.label ?? link.to}`;
        }
        case 'port':
          return doc.ports.find((pt) => pt.id === objectId)?.label ?? null;
        case 'equipment': {
          const eq = doc.equipments.find((e) => e.id === objectId);
          return eq ? (eq.label ?? equipmentTypeName(ts, eq)) : null;
        }
        default:
          return null;
      }
    },
    [doc, ts, robotName],
  );

  const zoneLabel = useMemo(() => {
    if (!selectedMarker || !doc) return null;
    const zone = doc.zones.find((z) => outlineContains(z.polygon, selectedMarker.x, selectedMarker.y));
    return zone ? zone.name : null;
  }, [selectedMarker, doc]);

  /**
   * Where the selected robot's drive began and where it goes, for its popup and the follow card: the
   * first and last route nodes, a port's node by the port (see {@link routeEnds}). Unlike the map's
   * destination chip it does not wait for the route layer to be on.
   */
  const popupRoute = useMemo(
    () => (selectedRobot && doc ? routeEnds(doc, selectedRobot.route) : { from: null, to: null }),
    [selectedRobot, doc],
  );
  const popupDestination = popupRoute.to;

  /** The redirect the selected robot carries out, named for its popup. */
  const popupRedirect = useMemo((): PopupRedirect | null => {
    const redirect = selectedRobot?.redirect;
    if (!redirect) return null;
    // A frame recorded before the word existed was a person's.
    return { place: placeLabel(doc, redirect.place), by: redirect.by ?? null, putAway: redirect.put_away ?? false };
  }, [selectedRobot?.redirect, doc]);

  // Planned route and trail: selected robot only, and only while the route toggle is on. The route is
  // derived anew on every frame but keeps its identity while it runs through the same points, so the
  // map rebuilds it only when the robot moves or the route changes.
  const routeLineNow = useMemo(() => {
    if (!visibility.paths || !selectedMarker || !selectedRobot || !doc) return null;
    if (selectedRobot.route.length === 0) return null;
    return remainingRoute(selectedRobot.route, doc.nodes, selectedMarker);
  }, [visibility.paths, selectedMarker, selectedRobot, doc]);
  const routeLine = useStableValue(routeLineNow, sameLine);

  /** Destination chip text: the last route node's name, or its id when unnamed. */
  const routeDestLabel = useMemo(() => {
    if (!routeLine || !selectedRobot || !doc) return null;
    const lastId = selectedRobot.route[selectedRobot.route.length - 1];
    const node = doc.nodes.find((n) => n.id === lastId);
    return t('map.destination', { name: node?.label ?? lastId });
  }, [routeLine, selectedRobot, doc, t]);

  const trailLine = useMemo(() => {
    if (!visibility.paths || !selectedMarker || !selectedRobot) return null;
    return selectedRobot.trail.length > 1 ? selectedRobot.trail : null;
  }, [visibility.paths, selectedMarker, selectedRobot]);

  const toggleLayer = useCallback(
    (key: FleetLayerKey) => setVisibility((prev) => ({ ...prev, [key]: !prev[key] })),
    [],
  );

  /**
   * After a pick: (1) the map moves there, (2) it is selected exactly as if clicked on the map
   * (robot popup for robots, object popup plus canvas highlight for the rest), (3) the popover closes.
   */
  const pickHit = useCallback(
    (hit: SearchHit) => {
      setSearchAt(null);
      setQuery('');
      if (hit.at) view?.centerOn(hit.at[0], hit.at[1]);
      if (hit.kind === 'robot') {
        pickObject(null);
        onSelectRobot(hit.id);
        return;
      }
      onSelectRobot(null);
      pickObject({ kind: hit.kind, id: hit.id });
    },
    [view, pickObject, onSelectRobot],
  );

  // Legend glyphs. They use theme colors to match what the canvas actually draws; static constants
  // would drift when switching to dark mode.
  const MAP_LEGEND = useMemo(() => {
    const primary = theme.palette.primary.main;
    const secondary = theme.palette.secondary.main;
    const success = theme.palette.success.main;
    const warn = theme.palette.probe.fillWarning;
    const graph = alpha(theme.palette.info.main, 0.5);
    const off = theme.palette.text.disabled;
    const svg = (children: ReactNode) => (
      <svg width={24} height={12} viewBox="0 0 24 12" fill="none" aria-hidden>
        {children}
      </svg>
    );
    return [
      {
        key: 'graph' as const,
        glyph: svg(
          <>
            <line x1={1} y1={6} x2={23} y2={6} stroke={graph} strokeWidth={2} />
            <circle cx={7} cy={6} r={2.4} fill={theme.palette.background.paper} stroke={graph} strokeWidth={1.6} />
            <circle cx={17} cy={6} r={2.4} fill={theme.palette.background.paper} stroke={graph} strokeWidth={1.6} />
          </>,
        ),
      },
      {
        key: 'trail' as const,
        glyph: svg(<line x1={1} y1={6} x2={23} y2={6} stroke={primary} strokeWidth={3.2} strokeLinecap="round" opacity={0.95} />),
      },
      {
        key: 'planned' as const,
        glyph: svg(
          <>
            <line x1={1} y1={6} x2={19} y2={6} stroke={primary} strokeWidth={2.2} strokeDasharray="5 4" strokeLinecap="round" />
            <path d="M18 3.5 21.5 6 18 8.5" stroke={primary} strokeWidth={1.8} strokeLinecap="round" fill="none" />
          </>,
        ),
      },
      {
        key: 'zoneOccupied' as const,
        glyph: svg(
          <>
            <rect x={1.2} y={1.7} width={21.6} height={8.6} rx={1.5} fill={alpha(primary, 0.18)} stroke={primary} strokeWidth={1.6} />
            <path d="M5 10 9 2M10 10 14 2M15 10 19 2" stroke={primary} strokeWidth={1} opacity={0.8} />
          </>,
        ),
      },
      {
        key: 'zoneReserved' as const,
        glyph: svg(
          <rect x={1.2} y={1.7} width={21.6} height={8.6} rx={1.5} fill="none" stroke={warn} strokeWidth={1.6} strokeDasharray="3 2.5" />,
        ),
      },
      {
        // Disabled vocabulary in one line (ADR-068): grey plus dashes. One glyph covers three forms: zones
        // (outline), links (line) and point objects (circle). The map writes the label text alongside.
        key: 'disabled' as const,
        glyph: svg(
          <>
            <rect x={0.8} y={1.8} width={12} height={8.4} rx={1.5} fill={alpha(off, 0.1)} stroke={off} strokeWidth={1.6} strokeDasharray="5 4" />
            <line x1={14.4} y1={6} x2={23.2} y2={6} stroke={off} strokeWidth={2} strokeDasharray="5 4" />
            <circle cx={18.8} cy={6} r={2.4} fill={theme.palette.background.paper} stroke={off} strokeWidth={1.6} strokeDasharray="2 2" />
          </>,
        ),
      },
      {
        key: 'equipment' as const,
        glyph: svg(
          <>
            <rect x={0.8} y={2.2} width={6.4} height={7} rx={1.6} fill={secondary} stroke={secondary} strokeWidth={1.4} />
            <rect x={8.8} y={2.2} width={6.4} height={7} rx={1.6} fill="none" stroke={success} strokeWidth={1.4} />
            <rect x={16.8} y={2.2} width={6.4} height={7} rx={1.6} fill="none" stroke={warn} strokeWidth={1.4} strokeDasharray="2.4 2" />
          </>,
        ),
      },
    ];
  }, [theme]);

  if (!solutionId) {
    return (
      <Box sx={{ height: '100%', p: 2 }}>
        <EmptyState title={t('empty.liveTitle')} description={t('empty.liveDescription')} />
      </Box>
    );
  }

  return (
    // `LayoutCanvas` is `position: absolute; inset: 0`: **without a positioned ancestor it spreads over
    // the viewport** and covers the whole screen, header included. Whoever places the canvas must
    // provide that ancestor.
    <Box
      sx={{
        position: 'relative',
        width: '100%',
        height: '100%',
        // The banner alone does not signal the mode: the user's eyes are on the map, not the banner. The
        // cursor has to change so it is noticed right before clicking.
        ...(seeding && seeding.stage !== 'review' ? { cursor: 'crosshair' } : null),
        // A popup opened on the map covers the notices standing on it: under one, its head and the button
        // that closes it would be out of reach. OL sets this layer's own z-index inline. Navigation mode
        // keeps its panels on top.
        ...(following ? null : { '& .ol-overlaycontainer-stopevent': { zIndex: '2 !important' } }),
      }}
    >
      <LayoutCanvas
        doc={doc ?? EMPTY_OVERLAY}
        selection={picked}
        renderKey={docKey.key}
        tool="select"
        readOnly
        visibility={visibility}
        signal={signalMarks}
        extent={background?.extent}
        backgroundTiles={backgroundTiles}
        enabledOf={enabledOf}
        offLabel={t('map.disabledTag')}
        robots={robots}
        selectedRobotId={selectedRobotId}
        subdued
        bottomClearance={REWIND_BAR_PX}
        minimapLabels={{
          tip: tc('minimap.tip'),
          collapse: tc('minimap.collapse'),
          expand: tc('minimap.expand'),
        }}
        zoneStates={zoneStates}
        equipmentStates={equipmentStates}
        equipmentStateLabels={equipmentStateLabels}
        liveZones={liveZones}
        routeLine={routeLine}
        routeDestLabel={routeDestLabel}
        trailLine={trailLine}
        // While following, a tap on the map is not a pick: on a touch screen held beside the robot a
        // stray tap, on an empty spot or on another robot, would end the follow. Following another
        // robot goes through its menu.
        onSelect={(sel) => {
          if (following) return;
          // Competes with the robot: picking an object drops the robot selection.
          pickObject(sel);
          if (sel) onSelectRobot(null);
        }}
        onSelectRobot={(robotId) => {
          if (following) return;
          if (robotId) pickObject(null);
          onSelectRobot(robotId);
        }}
        pickPoint={Boolean(seeding)}
        onPickPoint={onSeedPoint}
        onViewReady={setView}
        follow={mapFollow}
        followBottomClearance={navigationBottom}
        onFollowBreak={onFollowPause}
        // Not while placing a pose: there a press on the map is the position being set.
        onRobotMenu={seeding ? undefined : (robotId, x, y) => setRobotMenu({ robotId, x, y })}
        // While following, the navigation chrome shows the robot; a popup on it would cover the way ahead.
        // While placing a pose, the banner names the robot and the popup would cover where to click.
        popupAt={following || seeding ? null : popupAnchor}
        popupKey={objectCard ? `${objectCard.kind}:${objectCard.id}` : selectedRobotId}
        popup={
          objectCard ? (
            <MapObjectPopup
              kind={objectCard.kind}
              objectId={objectCard.id}
              name={objectCard.name}
              detail={objectCard.detail}
              enabled={enabledOf(objectCard.kind, objectCard.id, objectCard.design)}
              design={objectCard.design}
              override={overrideOf(shownOverrides, objectCard.kind, objectCard.id)}
              canWrite={objectBlock === null}
              blockedReason={objectBlock ? t(objectBlock) : undefined}
              busy={isOverridePending(overrides.pending, objectCard.kind, objectCard.id)}
              door={doorCard}
              onClose={() => pickObject(null)}
              onToggle={(next) => void overrides.set(objectCard.kind, objectCard.id, next)}
              onSetReason={(reason) =>
                void overrides.set(
                  objectCard.kind,
                  objectCard.id,
                  enabledOf(objectCard.kind, objectCard.id, objectCard.design),
                  reason,
                )
              }
              onRevert={() => void overrides.clear(objectCard.kind, objectCard.id)}
            />
          ) : selectedRobot && !following ? (
            // Another robot is a new popup: its fold and a payload confirmation under way start afresh.
            <RobotPopup
              key={selectedRobot.robotId}
              robot={selectedRobot}
              zoneLabel={zoneLabel}
              destinationLabel={popupDestination}
              redirect={popupRedirect}
              poseKnown={selectedMarker !== null}
              kind={selectedMarker?.kind}
              alarm={selectedRobotAlarm}
              alarms={alarms}
              robotName={robotName}
              onOpenAlarms={onOpenAlarms}
              held={selectedRobotHeld}
              onOpenHeld={onOpenHeld}
              payload={selectedRobotPayload}
              onSettlePayload={onSettlePayload}
              payloadBlockedReason={payloadBlockedReason}
              onReleaseBreaker={onReleaseBreaker}
              breakerBlockedReason={breakerBlockedReason}
              loadDriveLimits={loadDriveLimits}
              loadSettings={loadSettings}
              onOpenOrders={onOpenOrders}
              onFollow={onFollow ? () => onFollow(selectedRobot.robotId) : undefined}
              followBlockedReason={selectedMarker ? undefined : t('nav.noPose')}
              onClose={() => onSelectRobot(null)}
              onSendPose={onSendPose ? () => onSendPose(selectedRobot.robotId) : undefined}
              sendPoseBlockedReason={sendPoseBlocked?.(selectedRobot.robotId)}
              wallNowMs={wallNowMs}
              onEmergencyStop={onEmergencyStop ? () => onEmergencyStop(selectedRobot.robotId) : undefined}
              emergencyStopBlockedReason={emergencyStopBlocked}
              stopAnswer={stopAnswerOf?.(selectedRobot.robotId)}
              onStartSeeding={onStartSeeding ? () => onStartSeeding(selectedRobot.robotId) : undefined}
              onClearSeed={onClearSeed}
              hasSeed={hasSeed}
              seedBusy={seedBusy}
              seedBlockedReason={inRewind ? t('seed.rewindBlocked') : undefined}
              // Any robot can be switched, one without a serial too: the key is its id (ADR-068). One
              // that is not in master data is refused by the server, and the toast says so.
              override={overrideOf(shownOverrides, 'robot', selectedRobot.robotId)}
              canOverride={robotBlock === null}
              overrideBlockedReason={robotBlock ? t(robotBlock) : undefined}
              overrideBusy={isOverridePending(overrides.pending, 'robot', selectedRobot.robotId)}
              onToggleOverride={(next) => void overrides.set('robot', selectedRobot.robotId, next)}
              onSetOverrideReason={(reason) =>
                void overrides.set('robot', selectedRobot.robotId, enabledOf('robot', selectedRobot.robotId, true), reason)
              }
              onRevertOverride={() => void overrides.clear('robot', selectedRobot.robotId)}
            />
          ) : null
        }
      />
      {/*
       * "Disabled right now" (ADR-068): a pill beside the live badge in the rewind bar, via a portal.
       * Overrides must be read paired with map objects, so the state lives here and only the slot is
       * borrowed from the bar.
       */}
      {!inRewind && (
        <OffObjectsBadge
          rows={overrides.rows}
          delivery={overrides.delivery}
          deliveryUnknown={overrides.deliveryUnknown}
          deliveryError={overrides.deliveryError}
          canWrite={canOverride}
          waitingReason={
            overrideBlock === 'override.waitingForFleet' ? t('override.waitingForFleet') : undefined
          }
          nameOf={overrideName}
          onRevert={(kind, objectId) => void overrides.clear(kind, objectId)}
          onPick={(kind, objectId) => {
            // Robots are not world objects and go to their own popup; opening it on the map from the list keeps
            // the "read paired" rule.
            if (kind === 'robot') {
              const match = robots.find((r) => r.robotId === objectId);
              pickObject(null);
              onSelectRobot(match ? match.robotId : null);
              return;
            }
            onSelectRobot(null);
            pickObject({ kind, id: objectId });
          }}
        />
      )}
      {/*
       * Initial pose placement hint, only during the mode. Top center over the map, so it is read while
       * looking at the map (clear of the top-left toolbar and bottom-left minimap).
       */}
      {seeding && (
        <Paper
          elevation={0}
          data-seed-banner
          sx={{
            ...mapNotice((th) => th.palette.primary.main),
            position: 'absolute',
            top: MAP_INSET,
            left: '50%',
            transform: 'translateX(-50%)',
            px: 2,
            py: 1,
            zIndex: 3,
            display: 'flex',
            alignItems: 'center',
            flexWrap: 'wrap',
            width: 'max-content',
            maxWidth: 'calc(100% - 128px)',
            columnGap: 1.5,
            rowGap: 0.75,
          }}
        >
          <Typography variant="body2">
            {t(`seed.hint.${seeding.stage}`, { robot: seeding.label })}
          </Typography>
          {seeding.stage === 'review' && (
            <>
              <Button variant="contained" onClick={onSeedSend} disabled={seeding.busy} data-pose-send>
                {t('poseSend.send')}
              </Button>
              <Button variant="outlined" color="inherit" onClick={onSeedRetake} disabled={seeding.busy}>
                {t('poseSend.retake')}
              </Button>
            </>
          )}
          <Button variant="outlined" color="inherit" onClick={onSeedCancel} disabled={seeding.busy}>
            {t('seed.cancel')}
          </Button>
          {seeding.moving && (
            <Typography sx={{ flexBasis: '100%', fontSize: fs.caption, color: 'probe.warningText' }}>
              {t('poseSend.moving')}
            </Typography>
          )}
          {seeding.error && (
            <Typography role="alert" sx={{ flexBasis: '100%', fontSize: fs.caption, color: 'error.main' }}>
              {t('poseSend.failed', { reason: seeding.error })}
            </Typography>
          )}
        </Paper>
      )}
      {following && selectedRobot && (
        <RobotNavigation
          robot={selectedRobot}
          poseKnown={selectedMarker !== null}
          alarm={selectedRobotAlarm}
          robotName={robotName}
          payload={selectedRobotPayload}
          loadDriveLimits={loadDriveLimits}
          headingUp={followHeadingUp}
          onHeadingUp={(next) => onFollowHeadingUp?.(next)}
          onEnd={() => onFollowEnd?.()}
          paused={followPaused}
          onResume={onFollowResume}
          onZoomIn={view ? () => view.zoomIn() : undefined}
          onZoomOut={view ? () => view.zoomOut() : undefined}
          bottomClearance={REWIND_BAR_PX}
          near={near}
          origin={popupRoute.from}
          destination={popupDestination}
          redirectPlace={popupRedirect?.place ?? null}
          putAway={popupRedirect?.putAway ?? false}
          onBottomHeight={setNavigationBottom}
        />
      )}
      {/*
       * Map toolbar, vertical at the top left. Wheel and drag work too, but touch and trackpads need a
       * way to zoom exactly one step, and "fit to screen" is the only way back when lost.
       */}
      <Paper
        elevation={0}
        sx={{
          ...mapSurface,
          position: 'absolute',
          top: MAP_INSET,
          left: MAP_INSET,
          p: 0.75,
          // Navigation mode brings its own way out and zoom; "fit" here would pull the view off the robot.
          display: following ? 'none' : 'flex',
          flexDirection: 'column',
          gap: 0.5,
        }}
      >
        <Tooltip title={t('map.zoomIn')} placement="right">
          <span>
            <IconButton disabled={!view} onClick={() => view?.zoomIn()} aria-label={t('map.zoomIn')}>
              <ZoomInIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Tooltip title={t('map.zoomOut')} placement="right">
          <span>
            <IconButton disabled={!view} onClick={() => view?.zoomOut()} aria-label={t('map.zoomOut')}>
              <ZoomOutIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Tooltip title={t('map.fit')} placement="right">
          <span>
            <IconButton disabled={!view} onClick={() => view?.fit()} aria-label={t('map.fit')}>
              <FitIcon fontSize="small" />
            </IconButton>
          </span>
        </Tooltip>
        <Divider flexItem />
        <Tooltip title={t('map.layers')} placement="right">
          <IconButton
            onClick={(e) => {
              setSearchAt(null);
              setLayerMenuAt(e.currentTarget);
            }}
            aria-label={t('map.layers')}
          >
            <LayersIcon fontSize="small" />
          </IconButton>
        </Tooltip>
        <Tooltip title={t('map.search')} placement="right">
          <IconButton
            color={searchAt ? 'primary' : 'default'}
            onClick={(e) => {
              setLayerMenuAt(null);
              setSearchAt(e.currentTarget);
            }}
            aria-label={t('map.search')}
            data-testid="map-search-button"
          >
            <SearchIcon fontSize="small" />
          </IconButton>
        </Tooltip>
      </Paper>
      {/* Toolbar search: a popover in the same place and width as display options. */}
      <Popover
        {...NON_MODAL}
        container={searchHost}
        open={searchAt !== null}
        anchorEl={searchAt}
        onClose={closeSearch}
        anchorOrigin={{ vertical: 'top', horizontal: 'right' }}
        transformOrigin={{ vertical: 'top', horizontal: 'left' }}
        slotProps={{
          paper: {
            ref: searchPanelRef,
            sx: { width: SEARCH_WIDTH, ml: 1, pointerEvents: 'auto' },
            'data-testid': 'map-search-popover',
          } as never,
        }}
      >
        <Box sx={{ px: 1.5, py: 1, borderBottom: 1, borderColor: 'divider' }}>
          <InputBase
            autoFocus
            fullWidth
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={t('map.searchPlaceholder')}
            inputProps={{ 'aria-label': t('map.search') }}
            sx={{ fontSize: fs.body }}
          />
        </Box>
        <SearchResults
          query={query}
          robots={robots}
          doc={doc}
          equipmentStates={equipmentStates}
          onPick={pickHit}
        />
      </Popover>
      {/*
       * A robot's menu: what a person beside a robot does with another one, without picking it first.
       * The rows are a finger's height, for the screen held beside the robot.
       */}
      <Menu
        open={robotMenu !== null && menuRobot !== null}
        onClose={() => setRobotMenu(null)}
        anchorReference="anchorPosition"
        anchorPosition={robotMenu ? { top: robotMenu.y, left: robotMenu.x } : undefined}
        slotProps={{
          paper: { 'data-robot-menu': menuRobot?.robotId, sx: { minWidth: 200, maxWidth: 300 } } as object,
          list: { 'aria-label': menuRobot?.label },
        }}
      >
        {/* The name heads the menu for the eye; a screen reader has it as the menu's own name. */}
        <Typography
          aria-hidden
          variant="caption"
          color="text.secondary"
          sx={{ display: 'block', px: 2, pt: 0.5, pb: 0.75, fontWeight: 700 }}
        >
          {menuRobot?.label}
        </Typography>
        {onFollow && (
          <MenuItem
            sx={ROBOT_MENU_ROW}
            onClick={() => {
              if (menuRobot) {
                pickObject(null);
                onFollow(menuRobot.robotId);
              }
              setRobotMenu(null);
            }}
          >
            {t('nav.follow')}
          </MenuItem>
        )}
        <MenuItem
          sx={ROBOT_MENU_ROW}
          onClick={() => {
            if (menuRobot) {
              pickObject(null);
              onSelectRobot(menuRobot.robotId);
            }
            setRobotMenu(null);
          }}
        >
          {t('nav.openDashboard')}
        </MenuItem>
        {onSendPose && (
          <MenuItem
            sx={ROBOT_MENU_ROW}
            disabled={menuRobot ? sendPoseBlocked?.(menuRobot.robotId) !== undefined : true}
            onClick={() => {
              if (menuRobot) {
                pickObject(null);
                onSendPose(menuRobot.robotId);
              }
              setRobotMenu(null);
            }}
          >
            {/* A disabled row takes no pointer for a tooltip, so its reason is written under it. */}
            <ListItemText
              primary={t('poseSend.action')}
              secondary={menuRobot ? sendPoseBlocked?.(menuRobot.robotId) : undefined}
              slotProps={{ primary: { fontSize: fs.body }, secondary: { fontSize: fs.help, whiteSpace: 'normal' } }}
            />
          </MenuItem>
        )}
      </Menu>
      {signalOn && !following && (
        <SignalCard
          map={signalMap}
          media={signalMedia}
          medium={mediumNow}
          onMedium={setSignalMedium}
          days={signalDays}
          onDays={setSignalDays}
          showDrops={signalDrops}
          onShowDrops={setSignalDrops}
          zones={signalZones}
          picked={signalZone}
          onPick={(zone: SignalZone) => {
            setSignalZone(zoneKey(zone));
            view?.centerOn(zone.x, zone.y);
          }}
          placeOf={(zone) => nodeNear(doc, zone.x, zone.y)}
          bottomClearance={REWIND_BAR_PX}
          onClose={() => setSignalOn(false)}
        />
      )}
      <Menu
        {...NON_MODAL}
        container={layerMenuHost}
        anchorEl={layerMenuAt}
        open={layerMenuAt !== null}
        onClose={() => setLayerMenuAt(null)}
        slotProps={{ paper: { ref: layerPanelRef, sx: { pointerEvents: 'auto' } } }}
      >
        {FLEET_LAYER_KEYS.map((key) => (
          <CheckMenuItem
            key={key}
            dense
            checked={visibility[key]}
            onToggle={() => toggleLayer(key)}
            label={t(`map.layer.${key}`)}
          />
        ))}
        <CheckMenuItem
          dense
          checked={signalOn}
          onToggle={() => setSignalOn((on) => !on)}
          label={t('signalMap.title')}
          data-signal-toggle
        />
        {/*
         * Rewind timeline event markers: not a map layer, but the same "what to display" question, so it
         * lives in the same menu.
         */}
        {onToggleEventMarks && (
          <CheckMenuItem dense checked={showEventMarks} onToggle={onToggleEventMarks} label={t('rewind.eventMarks')} />
        )}
        {/*
         * Legend, together with display options: toggling things and "what does this mark mean" are two
         * sides of the same question.
         */}
        <Divider sx={{ my: 0.5 }} />
        <Typography variant="caption" color="text.secondary" sx={{ px: 2, fontWeight: 700 }}>
          {t('map.legendTitle')}
        </Typography>
        <Box sx={{ display: 'grid', gridTemplateColumns: 'auto auto', columnGap: 1.5, px: 2, py: 0.4 }}>
          {STATUS_LEGEND.map((status) => (
            <Stack key={status} direction="row" spacing={1} alignItems="center" data-status-legend={status} sx={{ py: 0.2 }}>
              <Box component="img" alt="" src={statusLegendSrc(theme, status)} sx={{ width: 24, height: 24 }} />
              <Typography variant="caption" color="text.secondary">
                {t(`status.${status}`)}
              </Typography>
            </Stack>
          ))}
        </Box>
        {MAP_LEGEND.map((item) => (
          <Stack
            key={item.key}
            direction="row"
            spacing={1}
            alignItems="center"
            sx={{ px: 2, py: 0.4 }}
          >
            {item.glyph}
            <Typography variant="caption" color="text.secondary">
              {t(`map.legend.${item.key}`)}
            </Typography>
          </Stack>
        ))}
      </Menu>
    </Box>
  );
}
