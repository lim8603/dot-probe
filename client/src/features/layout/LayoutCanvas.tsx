/**
 * OpenLayers canvas that renders and edits the solution overlay on top of the read-only background.
 *
 * Coordinates are a non-geographic metre plane (no reprojection), and zoom steps are the resolution
 * array of the background tile pyramid; see `mapProjection.ts`. Editing uses OL's built-in `Draw` /
 * `Modify` / `Snap` (no external plugins, ADR-023).
 *
 * The background is the server tiles of the published background version (ADR-028). A background
 * not imported yet falls back to placeholder vectors (site boundary and a few walls), so the editor
 * still opens before import.
 *
 * Features and the document are two copies, so rebuild timing matters: zone, node, port and
 * equipment features are rebuilt only on a render where `renderKey` changed. Right after a drag OL
 * has already updated the features, so they are not rebuilt (that would cut the interaction in
 * progress). Links are the exception: link lines derive from node positions and are redrawn on
 * every document change, so a dragged node's lines follow at once.
 */
import { useCallback, useEffect, useRef, type ReactNode } from 'react';
import type { components } from '../../api/generatedFleet';
import { Box, useTheme } from '@mui/material';
import { alpha, type Theme } from '@mui/material/styles';
import { common } from '@mui/material/colors';
import OlMap from 'ol/Map';
import View from 'ol/View';
import Feature from 'ol/Feature';
import { LineString, Point, Polygon } from 'ol/geom';
import VectorLayer from 'ol/layer/Vector';
import TileLayer from 'ol/layer/Tile';
import VectorSource from 'ol/source/Vector';
import TileImage from 'ol/source/TileImage';
import TileState from 'ol/TileState';
import type ImageTile from 'ol/ImageTile';
import Draw from 'ol/interaction/Draw';
import Modify from 'ol/interaction/Modify';
import Snap from 'ol/interaction/Snap';
import DragBox from 'ol/interaction/DragBox';
import DragZoom from 'ol/interaction/DragZoom';
import Translate from 'ol/interaction/Translate';
import Collection from 'ol/Collection';
import { shiftKeyOnly } from 'ol/events/condition';
import MouseWheelZoom from 'ol/interaction/MouseWheelZoom';
import { defaults as defaultInteractions } from 'ol/interaction/defaults';
import OverviewMap from 'ol/control/OverviewMap';
import Overlay, { type Positioning } from 'ol/Overlay';
import { unByKey } from 'ol/Observable';
import { Circle as CircleStyle, Fill, Icon, RegularShape, Stroke, Style, Text } from 'ol/style';
import { checkedFonts, measureTextHeight, measureTextWidth } from 'ol/render/canvas';
import type { Extent } from 'ol/extent';
import 'ol/ol.css';

import { apiClient } from '../../api/client';
import {
  DEFAULT_SITE_EXTENT,
  createMapProjection,
  createMapTileGrid,
  extentCenter,
  framedExtent,
  paddedExtent,
  planFit,
  pyramidResolutions,
} from './mapProjection';
import { nodeMarkerScale, robotMarkerScale } from './markerScale';
import { ALARM_TILE_PX, alarmMarkOf, alarmTileSrc, type AlarmMark } from './alarmMark';
import {
  ROBOT_ARROW_BAR_SRC,
  ROBOT_ARROW_SRC,
  ROBOT_ICON_INTRINSIC,
  robotGlyphSrc,
  robotMarkOf,
  robotMarkParts,
  robotNotchSrc,
} from './robotMark';
import type { OverlayLayerKey } from './editorTools';
import { readMinimapCollapsed, writeMinimapCollapsed } from './minimapPreference';
import type {
  OverlayDocument,
  OverlayPose,
  Vertex,
  ZoneTaxonomy,
} from './overlayTypes';
import { type EditorSelection, type SelectionKind, selectionHas } from './editorSelection';
import { portEnabled } from './overlayTypes';
import { curveFactsOf, curvePoints } from './linkCurves';
import type { OverlayTrajectory } from './overlayTypes';
import { ARROW_RADIUS_PX, arrowRadius, linkDrawing } from './linkGeometry';
import { layoutIndex } from './layoutIndex';
import { sharedLabelHead } from './mapLabels';
import { MAP_INSET, MAP_POPUP_MAX_HEIGHT_VAR, mapSurface } from './mapChrome';
import { color, fs } from '../../theme/tokens';
import { attachMapPerf } from '../perf/framePerf';

export type CanvasTool =
  | 'select'
  | 'zone'
  | 'node'
  | 'link'
  | 'port'
  | 'equipment'
  | 'measure';

/**
 * Breathing margin (px) left by fit and maximum zoom-out. An exact fit puts the site outline on the
 * edge of the screen (or occluded area) and clips labels and marker glyphs that stick a few px
 * outside the extent. It goes in as view padding, so the margin is the same at any map size.
 */
const FIT_MARGIN_PX = 28;
/** Gap kept between a popup panned into view and the map's edge. */
const POPUP_PAN_MARGIN_PX = 16;
/** Least popup height kept clear of the bottom band; below it the popup takes the band's height too. */
const POPUP_MIN_ROOM_PX = 160;

/**
 * Pans the view by the least that brings the popup `overlay` inside the map, clear of the band
 * `bottomClearance` covers. Where it cannot fit, its top and left edges win: that is where a popup
 * names what it shows. `Overlay.panIntoView` keeps one margin on every side, which either leaves the
 * popup under the band or wastes that much at the top.
 *
 * The popup is measured where the current frame puts it beside its target: on the side the target
 * now calls for, without the slide that keeps a moving popup on the map. Both the overlay's place
 * and that slide are the previous frame's until the frame's `postrender` and the next animation
 * frame (OL sends `moveend` before `postrender`). Just after a view animation the last step can be
 * hundreds of pixels at a close zoom, and a pan measured on that stale box carries the target off
 * the map.
 */
function panIntoView(map: OlMap, overlay: Overlay | null | undefined, bottomClearance: number) {
  const element = overlay?.getElement();
  const at = overlay?.getPosition();
  const target = map.getTargetElement();
  const size = map.getSize();
  const center = map.getView().getCenter();
  if (!overlay || !element || !at || !target || !size || !center) return;
  const side = popupSide(map.getPixelFromCoordinate(at), size);
  overlay.setPositioning(side.positioning);
  // A new offset re-places the overlay at once against the current frame, dropping the slide.
  overlay.setOffset(side.offset);
  const box = target.getBoundingClientRect();
  const pop = element.getBoundingClientRect();
  const m = POPUP_PAN_MARGIN_PX;
  // How far the content must move toward the top-left (negative = bottom-right) on one axis.
  const shift = (lo: number, hi: number, min: number, max: number) =>
    lo < min ? lo - min : hi > max ? Math.min(hi - max, lo - min) : 0;
  const dx = shift(pop.left, pop.right, box.left + m, box.right - m);
  const dy = shift(pop.top, pop.bottom, box.top + m, box.bottom - m - bottomClearance);
  if (dx === 0 && dy === 0) return;
  const pixel = map.getPixelFromCoordinate(center);
  const next = map.getCoordinateFromPixel([pixel[0] + dx, pixel[1] + dy]);
  map.getView().animate({ center: next, duration: 200 });
}

/** Gap between a popup's corner and its target. */
const POPUP_TARGET_GAP_PX = 14;

/**
 * The side a popup attaches to, flipped by where its target sits on the map: a fixed side would put
 * the popup off the canvas for targets near an edge, and the edges (origin, wall docks) are where
 * people look often.
 */
function popupSide(pixel: number[], size: number[]): { positioning: Positioning; offset: [number, number] } {
  const right = pixel[0] > size[0] * 0.6;
  const bottom = pixel[1] > size[1] * 0.5;
  const g = POPUP_TARGET_GAP_PX;
  return {
    positioning: bottom ? (right ? 'bottom-right' : 'bottom-left') : right ? 'top-right' : 'top-left',
    offset: [right ? -g : g, bottom ? -g : g],
  };
}

/**
 * How far an edge range `lo..hi` must move to sit inside `min..max`; where it cannot fit, `lo`
 * (the top or left, where a popup names what it shows) wins.
 */
function nudgeInto(lo: number, hi: number, min: number, max: number): number {
  if (lo < min) return min - lo;
  if (hi > max) return Math.max(max - hi, min - lo);
  return 0;
}

/** Minimap box size; the CSS and the overview resolution calculation read the same constant. */
const MINIMAP_SIZE = { width: 168, height: 126 };
const MINIMAP_INSET = 8;

/**
 * Glyph for the minimap toggle button. The arrow (`«` / `»`) cannot serve as an accessible name: a
 * screen reader announcing "left double angle" says nothing about what collapses. So the arrow is an
 * `aria-hidden` decoration and the name is given as text.
 */
function minimapChevron(glyph: string): HTMLElement {
  const span = document.createElement('span');
  span.textContent = glyph;
  span.setAttribute('aria-hidden', 'true');
  return span;
}

export type { EditorSelection, SelectionKind } from './editorSelection';

export type PlaceKind = 'node' | 'equipment';

/** Which background version's tiles to draw, and how deep. */
export interface BackgroundTileSource {
  mapId: string;
  versionId: string;
  /** Deepest level the server actually rendered; OL upscales it for deeper zooms. */
  maxZoom: number;
}

/**
 * Roster status: the server's `RobotStatus` itself (the server decides it).
 *
 * Pointing at the generated type lets the codegen drift guard cover this spot too; a hand-written
 * copy fell behind when the server vocabulary changed. The contract is not mirrored.
 */
export type RobotMarkerStatus = components['schemas']['RobotStatus'];

/**
 * Live zone occupancy (fleet view). `occupied` = solid border + diagonal hatching, `reserved` =
 * dashed border + light fill, so colour is never the only cue. `label` is the occupancy chip next
 * to the zone label (e.g. the occupying robot).
 */
export interface ZoneOccupancy {
  kind: 'occupied' | 'reserved';
  label: string;
}

/**
 * Live equipment state: filled (in use), outlined (available), dashed (reserved), plus fault and
 * offline. `leftOpen` = a door a robot left open: warning outline, a corner badge and a label word.
 */
export type EquipmentLiveState = 'inUse' | 'available' | 'reserved' | 'fault' | 'offline' | 'leftOpen';

/**
 * A zone the fleet draws itself rather than the overlay, such as a door's traffic zone (fleet view
 * only): its outline and who holds it, in the same words as an overlay zone's occupancy (hatched and
 * solid while a robot is in it, dashed while only reserved, a chip per robot). Never selectable: it
 * belongs to no overlay object.
 */
export interface LiveZoneShape {
  id: string;
  polygon: Array<[number, number]>;
  occupied: boolean;
  /** One chip per robot, the occupant first; drawn below the outline so the symbol stays clear. */
  chips: Array<{ kind: 'occupied' | 'reserved'; label: string }>;
}

/**
 * Live robot marker (fleet view).
 *
 * The editor and the fleet view share this canvas: background tiles, zones and routes are already
 * here, and the fleet view needs only a robot layer on top. A separate renderer would implement
 * the same coordinate system, tile pyramid and minimap twice.
 */
export interface RobotMarker {
  robotId: string;
  /** Marker text: the serial when there is one, else a short id. */
  label: string;
  x: number;
  y: number;
  /** Radians; the direction the marker arrow points. */
  theta: number;
  /** live = measured (opaque), seed = manual seed (translucent: no measurement yet). */
  source: 'live' | 'seed';
  status: RobotMarkerStatus | null;
  /**
   * Whether the site has this robot in service (ADR-068). In service by default.
   *
   * This is a different axis from `status`: a robot taken out of service mid-task still carries
   * what it holds, so it can be `Working` and out of service at once. The status itself is kept
   * (the roster still shows it); the map draws the marker grey with a dashed border, the same
   * vocabulary as the five overlay kinds.
   */
  inService?: boolean;
  /**
   * The robot may carry the payload of a held mission and takes no other work until a person
   * resumes or settles it (TASK-169). Drawn as a corner badge; the popup says it in words.
   */
  payloadHold?: boolean;
  /**
   * What the fleet remembers aboard between orders (ADR-035): `laden` a payload,
   * `mismatch` the robot's sensor disagrees with that memory. Drawn as a corner badge, which a payload
   * hold outranks: the hold already says the robot carries something and is the one to act on.
   */
  payload?: 'laden' | 'mismatch' | null;
  /**
   * The robot's master data `robot_kind`, which picks the marker's shape (`robotMarkOf`). `null` or
   * absent for a robot not in master data: it draws the plain arrow.
   */
  kind?: string | null;
  /**
   * The fleet's flow cap the robot holds: `slowed` while it drives under it, `stood` while a cap of
   * zero holds it. A corner badge opposite the payload's, as the two say different things; the popup
   * says it in words.
   */
  speedCap?: 'slowed' | 'stood' | null;
  /**
   * Grade of the robot's highest standing alarm. It rings the marker and, from `Warning` up, puts the
   * name in a tag above it (`alarmMarkOf`): the status colour does not change for most alarms.
   */
  alarmGrade?: string | null;
}

/** Whether two markers draw the same, field by field. */
function sameMarker(a: RobotMarker, b: RobotMarker): boolean {
  const keys = Object.keys(b) as Array<keyof RobotMarker>;
  return keys.length === Object.keys(a).length && keys.every((key) => Object.is(a[key], b[key]));
}

/**
 * The heading a marker is drawn at, in whole degrees. Half a degree does not show on an arrow this
 * size, and a driving robot's heading differs by less than that between most frames.
 */
function drawnHeading(marker: RobotMarker): number {
  return 90 - Math.round((marker.theta * 180) / Math.PI);
}

/** Whether two markers of one robot are drawn alike, wherever each stands. */
function looksSame(a: RobotMarker, b: RobotMarker): boolean {
  return (
    drawnHeading(a) === drawnHeading(b) &&
    sameMarker({ ...a, x: 0, y: 0, theta: 0 }, { ...b, x: 0, y: 0, theta: 0 })
  );
}

/**
 * Whether this object is in use now (ADR-068); `design` is the design value the overlay carries.
 *
 * The editor does not pass this prop, so the design value is the answer. The fleet view passes a
 * function returning the effective value with the live layer applied. The canvas does not know
 * about overrides itself: that would tie a pure renderer to one feature's data model, while taking
 * only the verdict keeps the layers apart.
 */
export type EnabledResolver = (kind: SelectionKind, id: string, design: boolean) => boolean;

/** Minimap toggle texts: the tooltip, and the button's accessible name in each state. */
export interface MinimapLabels {
  tip: string;
  collapse: string;
  expand: string;
}

/**
 * Canvas props.
 *
 * The parent's duty: the root is `position: absolute; inset: 0`. Without `position: relative` on
 * the wrapping element it spreads over the viewport and covers the whole screen.
 */
export interface LayoutCanvasProps {
  doc: OverlayDocument;
  selection: EditorSelection | null;
  renderKey: number;
  tool: CanvasTool;
  readOnly: boolean;
  /**
   * Stops placed nodes and equipment from being dragged (the editor toolbar's move lock). Placing
   * new items and editing zone vertices stay allowed; only moving is locked.
   */
  moveLocked?: boolean;
  visibility: Record<OverlayLayerKey, boolean>;
  extent?: Extent;
  /**
   * Tile source of the published background version (ADR-028). Without it the canvas falls back to
   * placeholder vectors, since the editor must open for a background not imported yet.
   */
  backgroundTiles?: BackgroundTileSource;
  /** Live robot markers; only the fleet view passes them (undefined in the editor). */
  robots?: RobotMarker[];
  /** Selected robot; its marker is highlighted. */
  selectedRobotId?: string | null;
  /**
   * Subdued route graph tone (fleet view only). There nodes and links are not edit targets but the
   * floor under routes; in the editor tone they would read louder than robots and routes.
   */
  subdued?: boolean;
  /**
   * Gap (px) that lifts the minimap off the canvas bottom. The fleet view puts a rewind bar at the
   * bottom, so the minimap must sit above it. Overlap is generally not solved by moving the
   * minimap, but an always-present bar is the exception: that space is simply not available.
   */
  bottomClearance?: number;
  /** Minimap toggle texts, translated by the caller like `offLabel`. */
  minimapLabels: MinimapLabels;
  /**
   * Effective enabled verdict (ADR-068). Without it the design value is the answer, as in the
   * editor.
   *
   * A disabled object is not removed but switched off: it stays in place, and grey, a dashed line
   * and a label word say it is unusable, so colour is never the only cue.
   */
  enabledOf?: EnabledResolver;
  /**
   * Word appended to disabled objects' labels, translated by the caller (the canvas is a pure
   * renderer without i18n). Without it only the shapes say so.
   */
  offLabel?: string;
  /** Zone id → occupancy (fleet view only). Zones without an entry keep the neutral look. */
  zoneStates?: Record<string, ZoneOccupancy>;
  /** Equipment id → live state (fleet view only). Equipment without an entry keeps the default look. */
  equipmentStates?: Record<string, EquipmentLiveState>;
  /** Word appended to a door left open's label, translated by the caller like `offLabel`. */
  leftOpenLabel?: string;
  /** Zones the fleet draws itself, such as doors' (fleet view only); see {@link LiveZoneShape}. */
  liveZones?: LiveZoneShape[];
  /**
   * Planned route polyline of the selected robot (site metres), drawn as a dashed line with
   * direction marks and a destination ring. `null` or empty = hidden (nothing selected, or toggled
   * off).
   */
  routeLine?: Array<[number, number]> | null;
  /**
   * Name of the destination cell. The ring shows where, not what the place is called, and nothing
   * else in the fleet view shows that name (the robot popup does not either).
   */
  routeDestLabel?: string | null;
  /** Travelled trail of the selected robot; a solid line fading toward the tail. */
  trailLine?: Array<[number, number]> | null;
  /** Robot marker click; `null` for a click on empty space. */
  onSelectRobot?: (robotId: string | null) => void;
  /**
   * Point picking mode (setting a robot's initial position in the fleet view).
   *
   * When on, selection and robot hit tests are skipped and the clicked site coordinate is passed as
   * is. Unlike the editor's place tools it does not touch the overlay document, so it is not in
   * `CanvasTool`; it is a one-off fleet gesture.
   */
  pickPoint?: boolean;
  onPickPoint?: (x: number, y: number) => void;
  /**
   * Clicked target (null on empty space). `additive` = a click with Ctrl, ⌘ or Shift, the gesture for
   * picking several of the same kind; the editor decides whether to merge (the canvas knows one
   * item).
   */
  onSelect?: (selection: EditorSelection | null, options: { additive: boolean }) => void;
  onDrawZone?: (polygon: Vertex[]) => void;
  onReshapeZone?: (id: string, polygon: Vertex[]) => void;
  /** A control point of the selected curved link was dragged: the link's curve with it moved. */
  onReshapeCurve?: (linkId: string, trajectory: OverlayTrajectory) => void;
  onPlace?: (kind: PlaceKind, pose: OverlayPose) => void;
  onMove?: (kind: PlaceKind, id: string, pose: OverlayPose) => void;
  /** Shift + drag with the select tool drew a box: the nodes inside it, to add to the selection. */
  onSelectMany?: (kind: SelectionKind, ids: string[]) => void;
  /** Several picked items were dragged together, each by `dx`, `dy` metres. */
  onMoveMany?: (kind: PlaceKind, ids: string[], dx: number, dy: number) => void;
  onLink?: (from: string, to: string) => void;
  /** Port tool clicked a node: add one level to that node's stack. */
  onAddPort?: (nodeId: string) => void;
  onMeasure?: (meters: number | null) => void;
  onPointerMove?: (coordinate: number[] | undefined) => void;
  onResolutionChange?: (resolution: number | undefined) => void;
  /**
   * Map control handle: the minimal surface for drawing the toolbar outside the canvas. Called again
   * with a new handle when the map is rebuilt, and with `null` on unmount.
   */
  onViewReady?: (api: MapViewApi | null) => void;
  /**
   * Popup shown on the map (e.g. selected robot info). OL `Overlay` positions it, so it follows its
   * target through pan and zoom without React re-renders; pulling coordinates into React state on a
   * 5 Hz stream would itself be load.
   */
  popup?: ReactNode;
  /** Site coordinate the popup attaches to. `null` hides it. */
  popupAt?: number[] | null;
  /**
   * What the popup shows. When it changes, or the popup opens again, the map pans once so the whole
   * popup is in view: a popup taller than half the map clips off its edge whichever side it
   * attaches to. Only then, so a moving target never pulls the view back from where a person panned
   * it.
   */
  popupKey?: string | null;
  /**
   * Keeps the view on one robot (navigation mode): centred on it, lower than the middle so more of
   * the way ahead shows, and with `headingUp` turned so the robot faces up. Leaving it turns the map
   * north-up again and gives the toolbar's own view back.
   */
  follow?: MapFollow | null;
  /** Px the caller's own chrome covers at the bottom while following, on top of `bottomClearance`. */
  followBottomClearance?: number;
  /** A person dragged the map with one finger or the mouse while following: the caller pauses it. */
  onFollowBreak?: () => void;
  /**
   * A robot's menu was asked for on its marker: a right click, or a long press on a touch screen.
   * Gives the page point to open it at; without the handler both keep their usual meaning.
   */
  onRobotMenu?: (robotId: string, clientX: number, clientY: number) => void;
}

/** Milliseconds a finger rests on a robot before its menu opens, as a touch screen's own long press. */
const LONG_PRESS_MS = 500;

/** Px a finger may wander during a long press before it counts as a drag. */
const LONG_PRESS_SLOP_PX = 10;

/** The robot the view follows, as the canvas needs it. */
export interface MapFollow {
  /** The robot's position; `null` while it has none, and the view then stays where it was. */
  at: [number, number] | null;
  /** Radians, counterclockwise (math convention), like the robot marker's. */
  theta: number;
  /** Turn the map so the robot faces up; otherwise north stays up. */
  headingUp: boolean;
  /**
   * A person moved the map to look elsewhere: the view stays where they left it, turned as it was,
   * until the follow resumes and glides back to the robot.
   */
  paused?: boolean;
}

/**
 * Px a pointer may move and still be a tap. A finger on a touch screen trembles more than a mouse,
 * and a tap read as a drag would pause a follow or drop a pick; a mouse keeps OpenLayers' one pixel.
 */
const TAP_TOLERANCE_PX =
  typeof window !== 'undefined' && window.matchMedia?.('(pointer: coarse)').matches ? 8 : 1;

/** Metres per pixel a follow starts at: node numbers and link arrows read at this scale. */
const FOLLOW_RESOLUTION = 0.01;

/**
 * A heading change larger than this (radians, about 2°) turns the map at once. A smaller one is a
 * robot's reported heading wobbling by a degree or so while it drives straight, and a map that wobbles
 * with it is hard to read; the map takes only {@link FOLLOW_SETTLE_SHARE} of it per update, so a wobble
 * all but cancels out while a robot that settled on a heading after a turn is faced exactly, not left
 * up to 2° askew.
 */
const FOLLOW_ROTATION_DEADBAND = (2 * Math.PI) / 180;
const FOLLOW_SETTLE_SHARE = 0.2;

/** Ms without a new pose after which a robot counts as settled and the map turns the rest at once. */
const FOLLOW_SETTLE_MS = 600;

/** A turn left smaller than this (radians) is done: the map stops easing toward it. */
const FOLLOW_ROTATION_DONE = 1e-4;

/**
 * Top padding while following, as a share of the map height above the bottom chrome. The view centres
 * in what padding leaves, so 0.3 puts the robot at 65% of that height and the way ahead takes most
 * of the screen.
 */
const FOLLOW_TOP_SHARE = 0.3;

/** Map control handle for the map toolbar. */
export interface MapViewApi {
  zoomIn: () => void;
  zoomOut: () => void;
  /** Resets the view so the whole site fits. */
  fit: () => void;
  /**
   * Centres the view on one site coordinate, keeping the zoom (brings a target chosen in the toolbar
   * search into view).
   */
  centerOn: (x: number, y: number) => void;
}

/**
 * Colour per taxonomy, matching the mockup: five from theme tokens, the wait zone from its own
 * constant.
 */
function taxonomyColors(theme: Theme): Record<ZoneTaxonomy, string> {
  return {
    work: theme.palette.primary.main,
    route: theme.palette.secondary.main,
    restricted: theme.palette.error.main,
    charge: theme.palette.warning.main,
    wait: theme.palette.probe.zoneWait,
    safety: theme.palette.success.main,
  };
}

/** OL rings close on their first point; the document model does not store the closing point. */
function ringToPolygon(ring: number[][]): Vertex[] {
  const points = ring.map((p) => [p[0], p[1]] as Vertex);
  if (points.length > 1) {
    const [first] = points;
    const last = points[points.length - 1];
    if (first[0] === last[0] && first[1] === last[1]) points.pop();
  }
  return points;
}

const LABEL_FONT = '700 13px Pretendard, Roboto, sans-serif';
const SMALL_LABEL_FONT = '600 11px Pretendard, Roboto, sans-serif';

/**
 * Reserved (zone, equipment) colour: an orange apart from the theme warning, which the charge zone
 * already uses.
 */
const ZONE_RESERVED_COLOR = color['fill-warning'].light;

/**
 * Roster status → colour. Marker, route and trail share the mapping so they read as one.
 *
 * Operating mode is not on this axis: map markers do not show the mode; the list and popup do.
 */
function statusColor(theme: Theme, status: RobotMarkerStatus | null): string {
  const map: Record<RobotMarkerStatus, string> = {
    Ready: theme.palette.success.main,
    Working: theme.palette.primary.main,
    Charging: theme.palette.warning.main,
    Fault: theme.palette.error.main,
    Offline: theme.palette.text.disabled,
    Starting: theme.palette.text.disabled,
  };
  return status ? map[status] : theme.palette.text.disabled;
}

/**
 * 45° hatch fill pattern, a non-colour cue for occupancy; `barred` = thin lines leaning the other way,
 * for a zone nobody may enter, so the two never read as one another. One `CanvasPattern` per
 * colour string is cached, because style functions run every frame.
 */
const hatchCache = new Map<string, CanvasPattern>();
function hatchFill(color: string, barred = false): CanvasPattern | string {
  const key = `${color}|${barred ? 'b' : ''}`;
  const cached = hatchCache.get(key);
  if (cached) return cached;
  const tile = document.createElement('canvas');
  tile.width = 9;
  tile.height = 9;
  const ctx = tile.getContext('2d');
  if (!ctx) return color;
  ctx.strokeStyle = color;
  ctx.lineWidth = barred ? 2 : 4;
  for (const offset of [-9, 0, 9]) {
    ctx.beginPath();
    ctx.moveTo(offset - 4.5, barred ? -4.5 : 13.5);
    ctx.lineTo(offset + 13.5, barred ? 13.5 : -4.5);
    ctx.stroke();
  }
  const pattern = ctx.createPattern(tile, 'repeat');
  if (!pattern) return color;
  hatchCache.set(key, pattern);
  return pattern;
}

/**
 * Shape vocabulary of a disabled object (ADR-068): grey + dashed + a label word.
 *
 * The editor's design-time off and the fleet view's temporary off share one shape: what the site
 * must read is whether this link is in use now, and two shapes for one meaning make both
 * unreadable. That it is temporary is told by where it appears: the popup's revert-to-design
 * action and the list of what is off now, with who and when.
 *
 * No clash with live state colours: a disabled object cannot have live state. A zone without its
 * rules cannot be occupied, and equipment without its ports cannot be in use, so off takes
 * precedence over the live branches.
 */
const OFF_DASH = [5, 4];

/** Label of a disabled object: the name followed by a word, so colour is not the only cue. */
function offText(name: string | undefined, offLabel: string | undefined): string | undefined {
  if (!offLabel) return name;
  return name ? `${name} (${offLabel})` : `(${offLabel})`;
}

/**
 * Monitor density thresholds. Above this many metres per pixel a node is a small dot without its
 * label: a site of a thousand nodes a metre or two apart would otherwise draw rings touching rings.
 */
const NODE_DOT_RESOLUTION = 0.125;
/** On the monitor a zone narrower than this on screen drops its name, which would spill past it. */
const ZONE_LABEL_MIN_PX = 56;

/**
 * Halo around a zone name, in the map canvas colour: links and arrows pass under names, and without
 * it a line through the letters leaves the name unreadable at any zoom.
 */
function labelHalo(color: string): Stroke {
  return new Stroke({ color, width: 3 });
}

/**
 * Point label, placed below the marker. Overlapping labels drop out (see the declutter effect);
 * `keep` exempts one, for what is picked: the label of the thing being worked on never disappears.
 *
 * The label sits on a plate of the map canvas colour (`plate`). Point labels sit where links meet
 * at a node, and a halo alone leaves the gaps between words open, so a link or arrowhead running
 * through a gap still cuts the name in two.
 */
function pointLabel(
  text: string | undefined,
  color: string,
  plate: string,
  offsetY = 16,
  keep = false,
): Text | undefined {
  return text
    ? new Text({
        text,
        font: SMALL_LABEL_FONT,
        fill: new Fill({ color }),
        backgroundFill: new Fill({ color: alpha(plate, 0.85) }),
        padding: [1, 3, 0, 3],
        offsetY,
        ...(keep ? { declutterMode: 'none' as const } : {}),
      })
    : undefined;
}

/** Steps outward from a robot's disc to its alarm ring, and to the second one, at full size, px. */
const ALARM_RING_GAP = 3.5;
/** Line of an alarm ring at full size, px. It still reads on the smallest marker. */
const ALARM_RING_LINE = 2.5;
/** Least share of full size for a robot with a named alarm, which stays findable on a whole-site view. */
const ALARM_MIN_SCALE = 0.8;
/** Draw order of a robot's disc: above the alarm tags, whose order is their grade's rank (1 – 5). */
const ROBOT_DISC_Z = 10;
/**
 * Free space between a robot's outline and its own name, px. The outline keeps every name off the
 * robot, its own included, so a name that touched it would never be drawn.
 */
const ROBOT_NAME_GAP = 2;
/**
 * An unseen disc that keeps names off a robot. One per size is shared by every robot and frame: OL
 * draws a hit canvas for each unseen shape made, and 300 of those a frame slowed the whole map.
 */
const outlineCache = new Map<number, CircleStyle>();
function robotOutline(radius: number): CircleStyle {
  const cached = outlineCache.get(radius);
  if (cached) return cached;
  const made = new CircleStyle({ radius, fill: new Fill({ color: [0, 0, 0, 0] }), declutterMode: 'obstacle' });
  outlineCache.set(radius, made);
  return made;
}
/** Side padding of the alarm tag's name plate, px. */
const ALARM_TAG_PAD = 4;

/**
 * Name tag of a robot with an alarm: a glyph tile and the name, above the disc where the usual names
 * do not go, its lower edge `clear` px over the robot's centre. Tile and name share one style, so they
 * are kept or dropped together.
 */
function alarmTag(theme: Theme, mark: AlarmMark, name: string, clear: number, zIndex: number, keep: boolean): Style {
  const tone = theme.palette[mark.tone];
  const canvas = theme.palette.probe.mapCanvas;
  const ground = mark.filled ? tone.main : canvas;
  const ink = mark.filled ? tone.contrastText : tone.main;
  const plate = measureTextWidth(SMALL_LABEL_FONT, name) + 2 * ALARM_TAG_PAD;
  // As tall as the plate: the line, its padding and its outline.
  const tile = Math.round(measureTextHeight(SMALL_LABEL_FONT)) + 3;
  const lift = clear + tile / 2;
  const declutterMode = keep ? ('none' as const) : ('declutter' as const);
  return new Style({
    zIndex,
    image: new Icon({
      src: alarmTileSrc(mark.tone, ink, ground, tone.main),
      scale: tile / ALARM_TILE_PX / 2,
      displacement: [-plate / 2, lift],
      declutterMode,
    }),
    text: new Text({
      text: name,
      font: SMALL_LABEL_FONT,
      fill: new Fill({ color: ink }),
      backgroundFill: new Fill({ color: ground }),
      backgroundStroke: new Stroke({ color: tone.main, width: 1 }),
      padding: [1, ALARM_TAG_PAD, 1, ALARM_TAG_PAD],
      offsetX: tile / 2,
      offsetY: -lift,
      declutterMode,
    }),
  });
}

/**
 * Disc icon: status-colour fill, white edge and shadow, plus an outer halo ring when selected.
 * Shadow and ring cannot be drawn with `CircleStyle`, so this is SVG. The grid is fixed at 44 and
 * only the radius changes: one scale keeps the anchor aligned. An alarm's rings are part of the icon,
 * on a grid that holds them, so a ring is no image of its own when every robot has an alarm.
 */
const ROBOT_DISC_GRID = 44;
const ALARMED_DISC_GRID = 52;
interface AlarmRings {
  tone: string;
  /** Radius of the inner ring. */
  radius: number;
  filled: boolean;
  doubled: boolean;
}
const discSrcCache = new Map<string, string>();
function robotDiscSrc(
  fill: string,
  edge: string,
  ring: string | null,
  radius: number,
  /** Dashed edge for an out-of-service robot (ADR-068), a cue besides colour. */
  dashed = false,
  alarm: AlarmRings | null = null,
): string {
  const key = `${fill}|${edge}|${ring ?? ''}|${radius}|${dashed ? 'd' : ''}|${alarm ? Object.values(alarm).join() : ''}`;
  const cached = discSrcCache.get(key);
  if (cached) return cached;
  const grid = alarm ? ALARMED_DISC_GRID : ROBOT_DISC_GRID;
  const c = grid / 2;
  const rings = alarm
    ? `<circle cx="${c}" cy="${c}" r="${alarm.radius}" fill="${alarm.filled ? alpha(alarm.tone, 0.3) : 'none'}" ` +
      `stroke="${alarm.tone}" stroke-width="${ALARM_RING_LINE}"/>` +
      (alarm.doubled
        ? `<circle cx="${c}" cy="${c}" r="${alarm.radius + ALARM_RING_GAP}" fill="none" ` +
          `stroke="${alpha(alarm.tone, 0.55)}" stroke-width="${ALARM_RING_LINE}"/>`
        : '')
    : '';
  const halo = ring
    ? `<circle cx="${c}" cy="${c}" r="${radius + 2.5}" fill="none" stroke="${ring}" stroke-width="3"/>`
    : '';
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${grid * 2}" height="${grid * 2}" ` +
    `viewBox="0 0 ${grid} ${grid}">` +
    `<defs><filter id="d" x="-50%" y="-50%" width="200%" height="200%">` +
    `<feDropShadow dx="0" dy="1" stdDeviation="2" flood-color="${common.black}" flood-opacity="0.28"/>` +
    `</filter></defs>${rings}${halo}` +
    `<circle cx="${c}" cy="${c}" r="${radius}" fill="${fill}" stroke="${edge}" stroke-width="2"` +
    `${dashed ? ' stroke-dasharray="3 2.5"' : ''} filter="url(#d)"/>` +
    `</svg>`;
  const src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  discSrcCache.set(key, src);
  return src;
}

/** Glyph of `package` (`Inventory2Outlined`), the payload icon. */
const PACKAGE_PATHS = [
  'M20 2H4c-1 0-2 .9-2 2v3.01c0 .72.43 1.34 1 1.69V20c0 1.1 1.1 2 2 2h14c.9 0 2-.9 2-2V8.7c.57-.35 1-.97 1-1.69V4c0-1.1-1-2-2-2m-1 18H5V9h14zm1-13H4V4h16z',
  'M9 12h6v2H9z',
];
/** Glyph of `alert-triangle` (`WarningAmberOutlined`), the mismatch mark. */
const ALERT_PATHS = ['M12 5.99 19.53 19H4.47zM12 2 1 21h22zm1 14h-2v2h2zm0-6h-2v4h2z'];
/** Glyph of `speed` (`SpeedOutlined`), the fleet's flow cap mark. */
const SPEED_PATHS = [
  'm20.38 8.57-1.23 1.85a8 8 0 0 1-.22 7.58H5.07A8 8 0 0 1 15.58 6.85l1.85-1.23A10 10 0 0 0 3.35 19a2 2 0 0 0 1.72 1h13.85a2 2 0 0 0 1.74-1 10 10 0 0 0-.27-10.44z',
  'M10.59 15.41a2 2 0 0 0 2.83 0l5.66-8.49-8.49 5.66a2 2 0 0 0 0 2.83',
];
const CORNER_BADGE_GRID = 30;
const cornerBadgeCache = new Map<string, string>();

/**
 * A robot's corner badge: a glyph on a rounded square. A payload hold is `package` on warning, a
 * remembered payload `package` on blue-grey, a payload mismatch `alert-triangle` outlined in warning.
 * The flow cap is `speed` outlined in info while it slows the robot and filled while it stands it.
 */
function cornerBadgeSrc(
  fill: string,
  edge: string,
  glyph: readonly string[] = PACKAGE_PATHS,
  ink: string = common.white,
): string {
  const key = `${fill}|${edge}|${glyph[0]}|${ink}`;
  const cached = cornerBadgeCache.get(key);
  if (cached) return cached;
  const g = CORNER_BADGE_GRID;
  const svg =
    `<svg xmlns="http://www.w3.org/2000/svg" width="${g}" height="${g}" viewBox="0 0 ${g} ${g}">` +
    `<rect x="1.5" y="1.5" width="${g - 3}" height="${g - 3}" rx="8" fill="${fill}" stroke="${edge}" stroke-width="3"/>` +
    `<g transform="translate(6 6) scale(0.75)">${glyph.map((d) => `<path d="${d}" fill="${ink}"/>`).join('')}</g>` +
    `</svg>`;
  const src = `data:image/svg+xml;charset=utf-8,${encodeURIComponent(svg)}`;
  cornerBadgeCache.set(key, src);
  return src;
}

/** `featureKind` of a curve control point handle: not a selectable item. */
const CURVE_HANDLE = 'curve-handle';

export default function LayoutCanvas({
  doc,
  selection,
  renderKey,
  tool,
  readOnly,
  moveLocked = false,
  visibility,
  extent = DEFAULT_SITE_EXTENT,
  backgroundTiles,
  robots,
  selectedRobotId = null,
  subdued = false,
  bottomClearance = 0,
  minimapLabels,
  enabledOf,
  offLabel,
  zoneStates,
  equipmentStates,
  leftOpenLabel,
  liveZones,
  routeLine = null,
  routeDestLabel = null,
  trailLine = null,
  onSelectRobot,
  pickPoint = false,
  onPickPoint,
  onSelect,
  onDrawZone,
  onReshapeZone,
  onReshapeCurve,
  onPlace,
  onMove,
  onSelectMany,
  onMoveMany,
  onLink,
  onAddPort,
  onMeasure,
  onPointerMove,
  onResolutionChange,
  onViewReady,
  popup,
  popupAt,
  popupKey = null,
  follow = null,
  followBottomClearance = 0,
  onFollowBreak,
  onRobotMenu,
}: LayoutCanvasProps) {
  const theme = useTheme();
  const containerRef = useRef<HTMLDivElement | null>(null);
  const mapRef = useRef<OlMap | null>(null);
  // Sources. The layer stack order is set where the map is built: background → zones → links →
  // nodes → ports → equipment → route → robots → handles → measure.
  const sourcesRef = useRef<{
    background: VectorSource;
    zones: VectorSource;
    links: VectorSource;
    nodes: VectorSource;
    ports: VectorSource;
    equipments: VectorSource;
    robots: VectorSource;
    route: VectorSource;
    /** Zones the fleet draws itself (doors'); over the overlay zones, under links and equipment. */
    liveZones: VectorSource;
    handles: VectorSource;
    /** The selected curved link's control polygon; apart from the handles so `Modify` drags only points. */
    curvePolygon: VectorSource;
    /** The selected curved link's inner control points, dragged to bend it. */
    curveHandles: VectorSource;
    measure: VectorSource;
  } | null>(null);
  const layersRef = useRef<Record<OverlayLayerKey, VectorLayer<VectorSource>> | null>(null);
  const tileLayerRef = useRef<TileLayer<TileImage> | null>(null);
  const placeholderLayerRef = useRef<VectorLayer<VectorSource> | null>(null);
  const robotLayerRef = useRef<VectorLayer<VectorSource> | null>(null);
  const handlesLayerRef = useRef<VectorLayer<VectorSource> | null>(null);
  /** Records the dragged curve on release; set where the handles are made. */
  const curveReleaseRef = useRef<(() => void) | null>(null);
  const curveLayersRef = useRef<{ polygon: VectorLayer<VectorSource>; handles: VectorLayer<VectorSource> } | null>(null);
  const overviewTileLayerRef = useRef<TileLayer<TileImage> | null>(null);
  const popupRef = useRef<HTMLDivElement | null>(null);
  const popupOverlayRef = useRef<Overlay | null>(null);
  const pannedForRef = useRef<string | null>(null);
  // Robot markers update at 5 Hz; clearing and re-adding every tick makes OL rebuild the features.
  // Keep them by id and move only the coordinates.
  const robotFeaturesRef = useRef<Map<string, Feature>>(new Map());
  // The source the cache belongs to; the source changes when the map is rebuilt.
  const robotSourceRef = useRef<VectorSource | null>(null);
  // Zone occupancy and equipment state also arrive at 5 Hz: style functions read them through refs,
  // and a change only requests a repaint (same reason as the robot markers).
  const zoneStatesRef = useRef<Record<string, ZoneOccupancy> | undefined>(zoneStates);
  const enabledOfRef = useRef<EnabledResolver | undefined>(enabledOf);
  const equipmentStatesRef = useRef<Record<string, EquipmentLiveState> | undefined>(
    equipmentStates,
  );
  const leftOpenLabelRef = useRef(leftOpenLabel);

  // The serial head all robots share, which monitor labels leave out (`sharedLabelHead`).
  const robotLabelHeadRef = useRef('');

  // Link tool progress (start node). A ref, not React state: only node styles depend on it, so a
  // change repaints just the node layer.
  const pendingLinkRef = useRef<string | null>(null);
  const setPendingLink = useCallback((id: string | null) => {
    if (pendingLinkRef.current === id) return;
    pendingLinkRef.current = id;
    layersRef.current?.nodes.changed();
  }, []);

  // The map is built once per mount (and per extent), and later changes are read through refs.
  // Writing refs during render tears under concurrent rendering, so all assignments happen in a
  // post-commit effect.
  const docRef = useRef(doc);
  const selectedRef = useRef(selection);
  const toolRef = useRef(tool);
  const pickPointRef = useRef(pickPoint);
  const minimapLabelsRef = useRef(minimapLabels);
  // Set while the map is built; relabels the minimap button when the locale changes.
  const syncMinimapButtonRef = useRef<(() => void) | null>(null);
  const handlersRef = useRef({ onSelect, onSelectRobot, onPickPoint, onDrawZone, onReshapeZone, onReshapeCurve, onPlace, onMove, onSelectMany, onMoveMany, onLink, onAddPort, onMeasure, onPointerMove, onResolutionChange, onViewReady, onFollowBreak, onRobotMenu });
  // Whether a follow is on, read by the map's drag listener, which is attached once.
  const followingRef = useRef(false);
  const followPausedRef = useRef(false);
  useEffect(() => {
    docRef.current = doc;
    selectedRef.current = selection;
    toolRef.current = tool;
    pickPointRef.current = pickPoint;
    minimapLabelsRef.current = minimapLabels;
    handlersRef.current = {
      onSelect,
      onSelectRobot,
      onPickPoint,
      onDrawZone,
      onReshapeZone,
      onReshapeCurve,
      onPlace,
      onMove,
      onSelectMany,
      onMoveMany,
      onLink,
      onAddPort,
      onMeasure,
      onPointerMove,
      onResolutionChange,
      onViewReady,
      onFollowBreak,
      onRobotMenu,
    };
  }, [
    doc,
    selection,
    tool,
    pickPoint,
    minimapLabels,

    onSelect,
    onSelectRobot,
    onPickPoint,
    onDrawZone,
    onReshapeZone,
    onReshapeCurve,
    onPlace,
    onMove,
    onSelectMany,
    onMoveMany,
    onLink,
    onAddPort,
    onMeasure,
    onPointerMove,
    onResolutionChange,
    onViewReady,
    onFollowBreak,
    onRobotMenu,
  ]);

  useEffect(() => {
    const container = containerRef.current;
    if (!container) return undefined;

    const projection = createMapProjection(extent);
    const sources = {
      background: new VectorSource(),
      zones: new VectorSource(),
      links: new VectorSource(),
      nodes: new VectorSource(),
      ports: new VectorSource(),
      equipments: new VectorSource(),
      robots: new VectorSource(),
      route: new VectorSource(),
      liveZones: new VectorSource(),
      handles: new VectorSource(),
      curvePolygon: new VectorSource(),
      curveHandles: new VectorSource(),
      measure: new VectorSource(),
    };
    sourcesRef.current = sources;

    const overlayLayers: Record<OverlayLayerKey, VectorLayer<VectorSource>> = {
      zones: new VectorLayer({ source: sources.zones }),
      links: new VectorLayer({ source: sources.links }),
      nodes: new VectorLayer({ source: sources.nodes }),
      ports: new VectorLayer({ source: sources.ports }),
      equipments: new VectorLayer({ source: sources.equipments }),
    };
    layersRef.current = overlayLayers;

    const resolutions = pyramidResolutions(extent);
    // The resolution steps and tile grid must stay tied to the real site extent or they drift from
    // the background. The margin goes only to the view constraint.
    const viewExtent = paddedExtent(extent);
    // Background tiles always sit at the bottom. The source is set only when a published version
    // exists.
    const tileLayer = new TileLayer<TileImage>({ className: 'probe-background-tiles' });
    tileLayerRef.current = tileLayer;
    const overviewTileLayer = new TileLayer<TileImage>();
    overviewTileLayerRef.current = overviewTileLayer;
    const placeholderLayer = new VectorLayer({ source: sources.background });
    placeholderLayerRef.current = placeholderLayer;
    // Robots above the overlay, below the edit handles, so they never hide handles while editing.
    const robotLayer = new VectorLayer({ source: sources.robots });
    robotLayerRef.current = robotLayer;
    // Planned route and trail: above equipment, below robots, since the route is the markers' context.
    const routeLayer = new VectorLayer({ source: sources.route });

    // Minimap, bottom-left; drag the viewport box to move.
    //
    // It has a collapse toggle: fixed bottom-left, it overlaps robots and popups near the origin, and
    // any other position would overlap something else. Following the usual map tool idiom, the user
    // can put it away and the choice is remembered.
    // The minimap always shows the whole site. By default OL keeps refitting the overview to about
    // 2.6× the main map's zoom (`validateExtent_` / `resetExtent_`), so it zooms in along with the
    // map. Rather than overriding private methods, the allowed resolutions are pinned to one value.
    const minimapFitResolution = Math.max(
      (viewExtent[2] - viewExtent[0]) / (MINIMAP_SIZE.width - MINIMAP_INSET * 2),
      (viewExtent[3] - viewExtent[1]) / (MINIMAP_SIZE.height - MINIMAP_INSET * 2),
    );
    const minimap = new OverviewMap({
      collapsed: readMinimapCollapsed(),
      collapsible: true,
      // The arrows are decoration; the button's accessible name is set below via `aria-label`.
      label: minimapChevron('»'),
      collapseLabel: minimapChevron('«'),
      tipLabel: minimapLabelsRef.current.tip,
      // The minimap draws the background too, so it shows where on the site the view is; with zones
      // only, a site without a drawing would be a blank box.
      layers: [
        overviewTileLayer,
        new VectorLayer({ source: sources.background }),
        new VectorLayer({ source: sources.zones }),
      ],
      view: new View({
        projection,
        resolutions: [minimapFitResolution],
        extent: viewExtent,
        showFullExtent: true,
      }),
    });

    const handlesLayer = new VectorLayer({ source: sources.handles });
    handlesLayerRef.current = handlesLayer;
    const curveLayers = {
      polygon: new VectorLayer({ source: sources.curvePolygon }),
      handles: new VectorLayer({ source: sources.curveHandles }),
    };
    curveLayersRef.current = curveLayers;
    const map = new OlMap({
      target: container,
      controls: [minimap],
      // Only the follow turns the map. A person's twist (two fingers, Alt+Shift drag) would tilt it with
      // nothing on screen to turn it back, and on a touch screen a pinch twists by accident.
      interactions: defaultInteractions({ altShiftDragRotate: false, pinchRotate: false }),
      moveTolerance: TAP_TOLERANCE_PX,
      layers: [
        tileLayer,
        placeholderLayer,
        overlayLayers.zones,
        new VectorLayer({ source: sources.liveZones }),
        overlayLayers.links,
        overlayLayers.nodes,
        overlayLayers.ports,
        overlayLayers.equipments,
        routeLayer,
        robotLayer,
        handlesLayer,
        curveLayers.polygon,
        curveLayers.handles,
        new VectorLayer({ source: sources.measure }),
      ],
      view: new View({
        projection,
        extent: viewExtent,
        // With only `extent`, OL assumes the viewport must always be filled by the site and caps the
        // resolution at the short side (on a 10×6 m site the cap became 6/height). The ends of the long
        // side are then unreachable at any zoom and a robot at the origin stays off screen. Allow a full
        // overview.
        showFullExtent: true,
        // Constrain only the centre to the extent. The default constraint's maximum zoom-out is "extent
        // exactly fills the viewport", and that calculation ignores the padding below: whatever fit set,
        // the clamp overrode it, treated the 88 px under the bottom overlay (rewind bar) as screen and put
        // the south of the site under the bar. With only the centre constrained, fit decides the
        // resolution.
        constrainOnlyCenter: true,
        // Centre correction for occlusion and margin: setCenter and the constraints put a coordinate at
        // the centre of the unoccluded area.
        padding: [
          FIT_MARGIN_PX,
          FIT_MARGIN_PX,
          FIT_MARGIN_PX + bottomClearance,
          FIT_MARGIN_PX,
        ],
        resolutions,
        center: extentCenter(extent),
        zoom: 2,
      }),
    });
    mapRef.current = map;
    // A new map starts with the resting view, so a follow still on is set up on it afresh.
    followingRef.current = false;
    const detachPerf = attachMapPerf(map);

    // E2E-only hook (present in the vite dev build, absent from production builds). Browser tests
    // need world-to-screen conversion and overlay geometry to verify that `Modify` is not attached
    // in read-only mode.
    if (import.meta.env.DEV) {
      (window as unknown as { __probeLayoutTest?: unknown }).__probeLayoutTest = {
        map,
        zones: sources.zones,
        // Lets editor E2E read where a node stands after a drag, a nudge or a turn.
        nodes: sources.nodes,
        // And whether a node's port badge went along with it.
        ports: sources.ports,
        // Lets fleet E2E count the route and robot features actually on the canvas.
        route: sources.route,
        robots: sources.robots,
      };
    }

    // Minimap toggle persistence and accessibility. OL emits no event for collapsing (`handleToggle_`
    // only flips a private field), so listen to the button click directly. OL's own click listener
    // was registered first, in the constructor, on the same target and phase, so it runs before ours:
    // `getCollapsed()` already returns the new state here.
    // The button is a direct child of the control element (OverviewMap constructor); `control.element`
    // is protected in OL's types, so it is found through the DOM.
    const minimapButton = container.querySelector<HTMLButtonElement>(
      '.ol-overviewmap > button',
    );
    const syncMinimapButton = () => {
      if (!minimapButton) return;
      const collapsed = minimap.getCollapsed();
      const labels = minimapLabelsRef.current;
      minimapButton.title = labels.tip;
      minimapButton.setAttribute('aria-expanded', String(!collapsed));
      minimapButton.setAttribute('aria-label', collapsed ? labels.expand : labels.collapse);
    };
    syncMinimapButtonRef.current = syncMinimapButton;
    const onMinimapToggle = () => {
      writeMinimapCollapsed(minimap.getCollapsed());
      syncMinimapButton();
    };
    minimapButton?.addEventListener('click', onMinimapToggle);
    syncMinimapButton();

    // Clicking empty space jumps there. OL by default only supports dragging the viewport box.
    const minimapCanvasArea = container.querySelector<HTMLElement>(
      '.ol-overviewmap .ol-overviewmap-map',
    );
    const onMinimapJump = (event: PointerEvent) => {
      // Clicks on the box go to OL's drag handling; intercepting them would turn a drag into a jump.
      if (!(event.target instanceof Element) || event.target.closest('.ol-overviewmap-box')) {
        return;
      }
      const ovmap = minimap.getOverviewMap();
      const rect = ovmap.getTargetElement()?.getBoundingClientRect();
      if (!rect) return;
      const coordinate = ovmap.getCoordinateFromPixel([
        event.clientX - rect.left,
        event.clientY - rect.top,
      ]);
      if (coordinate) map.getView().animate({ center: coordinate, duration: 250 });
    };
    minimapCanvasArea?.addEventListener('pointerdown', onMinimapJump);

    // OL `Overlay` positions the popup, so it stays on its target through pan, zoom and robot moves
    // without involving React. `stopEvent` keeps clicks inside the popup from leaking into a map click
    // (which would clear the selection).
    if (popupRef.current) {
      const overlay = new Overlay({
        element: popupRef.current,
        positioning: 'bottom-left',
        offset: [14, -14],
        stopEvent: true,
      });
      popupOverlayRef.current = overlay;
      map.addOverlay(overlay);
    }

    // A one-pointer drag while following means the person wants to look elsewhere: the caller pauses
    // the follow and the same drag pans on. A pinch (two pointers) only zooms and keeps the follow.
    map.on('pointerdrag', (event) => {
      if (followingRef.current && !followPausedRef.current && (event.activePointers?.length ?? 1) === 1) {
        handlersRef.current.onFollowBreak?.();
      }
    });
    map.on('pointermove', (event) => handlersRef.current.onPointerMove?.(event.coordinate));
    const leave = () => handlersRef.current.onPointerMove?.(undefined);
    container.addEventListener('mouseleave', leave);

    // A robot's menu: a right click on its marker, or a finger resting on it on a touch screen (which
    // has no right click). Some touch browsers also send a context menu for the long press, so the
    // second of the two within a moment is dropped. The release that ends a long press is no pick.
    const viewport = map.getViewport();
    let menuOpenedAt = -Infinity;
    let longPressed = false;
    const openRobotMenu = (clientX: number, clientY: number, hitTolerance: number): boolean => {
      const open = handlersRef.current.onRobotMenu;
      if (!open) return false;
      const pixel = map.getEventPixel({ clientX, clientY } as MouseEvent);
      const robotId = map.forEachFeatureAtPixel(
        pixel,
        (feature) => (feature.get('featureKind') === 'robot' ? (feature.get('featureId') as string) : undefined),
        { hitTolerance },
      );
      if (!robotId) return false;
      menuOpenedAt = performance.now();
      open(robotId, clientX, clientY);
      return true;
    };
    const onContextMenu = (event: MouseEvent) => {
      if (performance.now() - menuOpenedAt < 800) {
        event.preventDefault();
        return;
      }
      if (openRobotMenu(event.clientX, event.clientY, 6)) event.preventDefault();
    };
    let press: { pointerId: number; x: number; y: number; timer: number } | null = null;
    const cancelPress = () => {
      if (press) window.clearTimeout(press.timer);
      press = null;
    };
    const onPressDown = (event: PointerEvent) => {
      cancelPress();
      longPressed = false;
      if (event.pointerType === 'mouse' || !event.isPrimary) return;
      const { clientX, clientY, pointerId } = event;
      press = {
        pointerId,
        x: clientX,
        y: clientY,
        timer: window.setTimeout(() => {
          press = null;
          // A finger is wider than a cursor, so the marker is found with a wider margin.
          if (openRobotMenu(clientX, clientY, 12)) longPressed = true;
        }, LONG_PRESS_MS),
      };
    };
    const onPressMove = (event: PointerEvent) => {
      if (press && event.pointerId === press.pointerId && Math.hypot(event.clientX - press.x, event.clientY - press.y) > LONG_PRESS_SLOP_PX) {
        cancelPress();
      }
    };
    viewport.addEventListener('contextmenu', onContextMenu);
    viewport.addEventListener('pointerdown', onPressDown);
    viewport.addEventListener('pointermove', onPressMove);
    viewport.addEventListener('pointerup', cancelPress);
    viewport.addEventListener('pointercancel', cancelPress);
    const detachRobotMenu = () => {
      cancelPress();
      viewport.removeEventListener('contextmenu', onContextMenu);
      viewport.removeEventListener('pointerdown', onPressDown);
      viewport.removeEventListener('pointermove', onPressMove);
      viewport.removeEventListener('pointerup', cancelPress);
      viewport.removeEventListener('pointercancel', cancelPress);
    };

    // `singleclick`, not `click`: the double click that finishes a drawing leaves a trailing click; at
    // that moment the new feature does not exist yet, so it reads as an empty-space click and clears
    // the selection just made. `singleclick` does not fire when a double click follows, which removes
    // the race without a timer.
    map.on('singleclick', (event) => {
      if (longPressed) {
        longPressed = false;
        return;
      }
      // Point picking comes first. It must beat the robot hit test below: if robots crowded at (0,0)
      // overlap the spot being picked, that robot would be selected instead and the gesture silently
      // cancelled.
      if (pickPointRef.current) {
        const [x, y] = event.coordinate;
        handlersRef.current.onPickPoint?.(x, y);
        return;
      }
      const activeTool = toolRef.current;
      if (activeTool === 'port') {
        // Ports attach to a contact node, not a coordinate: clicking a node adds a level to its stack.
        // Clicking empty space does nothing (a coordinate-only port would be a place the router cannot
        // reach).
        const hit = map.forEachFeatureAtPixel(
          event.pixel,
          (feature) =>
            feature.get('featureKind') === 'node' ? (feature.get('featureId') as string) : undefined,
          { hitTolerance: 6 },
        );
        if (hit) handlersRef.current.onAddPort?.(hit);
        return;
      }
      if (activeTool === 'link') {
        // Node → node clicks make a link. A click off any node cancels the pending start.
        const hit = map.forEachFeatureAtPixel(
          event.pixel,
          (feature) => (feature.get('featureKind') === 'node' ? (feature.get('featureId') as string) : undefined),
          { hitTolerance: 6 },
        );
        const from = pendingLinkRef.current;
        if (!hit) setPendingLink(null);
        else if (!from) setPendingLink(hit);
        else if (from !== hit) {
          handlersRef.current.onLink?.(from, hit);
          setPendingLink(null);
        }
        return;
      }
      if (activeTool !== 'select') return;
      // Robots are checked first: clicking a robot standing on a zone must pick the robot (in the fleet
      // view the target is almost always a robot).
      const robotHit = map.forEachFeatureAtPixel(
        event.pixel,
        (feature) =>
          feature.get('featureKind') === 'robot'
            ? (feature.get('featureId') as string)
            : undefined,
        { hitTolerance: 6 },
      );
      if (robotHit) {
        handlersRef.current.onSelectRobot?.(robotHit);
        return;
      }
      const onHandle = map.forEachFeatureAtPixel(
        event.pixel,
        (feature) => (feature.get('featureKind') === CURVE_HANDLE ? true : undefined),
        { hitTolerance: 5 },
      );
      // A click on a curve's control point (often off the curve) keeps the link selected.
      if (onHandle) return;
      const hit = map.forEachFeatureAtPixel(
        event.pixel,
        (feature) => {
          const kind = feature.get('featureKind') as SelectionKind | undefined;
          const id = feature.get('featureId') as string | undefined;
          return kind && id ? { kind, id } : undefined;
        },
        { hitTolerance: 5 },
      );
      const pointer = event.originalEvent as MouseEvent | PointerEvent;
      const additive = !!(pointer.ctrlKey || pointer.metaKey || pointer.shiftKey);
      handlersRef.current.onSelect?.(hit ?? null, { additive });
      if (!hit) handlersRef.current.onSelectRobot?.(null);
    });

    // OL must be told when the container size changes. Otherwise the canvas keeps its old size while
    // stretched, and screen and site coordinates drift apart: clicking a visible spot hits another
    // (after a collapsible panel changed the map height, robot clicks stopped working).
    //
    // Fit the whole site as soon as the first size is known. A constant initial zoom lands anywhere
    // depending on site and window size (a 10 m site showed only 7.4 m, leaving the origin robot off
    // screen).
    let fitted = false;
    // Resolution and centre the last fit left, so a later fit can tell whether the user has moved
    // the view since.
    let fitState: { resolution: number; center: number[] } | null = null;
    // The open minimap's box in map px; a collapsed one leaves only its toggle and hides nothing.
    const minimapCover = () => {
      const box = container.querySelector('.ol-overviewmap');
      if (!box || minimap.getCollapsed()) return null;
      const outer = container.getBoundingClientRect();
      const inner = box.getBoundingClientRect();
      return {
        left: inner.left - outer.left,
        top: inner.top - outer.top,
        right: inner.right - outer.left,
        bottom: inner.bottom - outer.top,
      };
    };
    const fitToExtent = () => {
      const size = map.getSize();
      if (!size || size[0] === 0 || size[1] === 0) return false;
      const view = map.getView();
      // The fit plans an upright site; a view left turned by a follow is turned back first.
      view.setRotation(0);
      const robotPoints = sources.robots
        .getFeatures()
        .map((f) => (f.getGeometry() as Point).getCoordinates() as [number, number]);
      // Fit exactly into the area left after occlusion (rewind bar) and margins. Pyramid steps
      // are not used: they halve at each level, so landing on the next step can leave
      // the site using half the screen. The displayed resolution was never a pyramid step anyway (the
      // extent clamp picked it), so no tile sharpness is lost. The area is the one the view padding
      // leaves, so setCenter centres in it.
      const area = {
        left: FIT_MARGIN_PX,
        top: FIT_MARGIN_PX,
        right: size[0] - FIT_MARGIN_PX,
        bottom: size[1] - bottomClearance - FIT_MARGIN_PX,
      };
      const plan = planFit(
        framedExtent(extent, robotPoints),
        robotPoints,
        area,
        minimapCover(),
        FIT_MARGIN_PX,
      );
      view.setResolution(plan.resolution);
      view.setCenter(plan.center);
      fitState = {
        resolution: view.getResolution() ?? plan.resolution,
        center: view.getCenter() ?? [],
      };
      return true;
    };
    const resizeObserver = new ResizeObserver(() => {
      map.updateSize();
      if (!fitted) fitted = fitToExtent();
    });
    resizeObserver.observe(container);
    fitted = fitToExtent();

    // The first fit runs before the first robot frame, so a robot off the drawing is not in it yet.
    // When robots first arrive, fit once more, unless the user has already moved the view.
    const refitOnFirstRobots = () => {
      if (mapRef.current !== map) return;
      const view = map.getView();
      const center = view.getCenter();
      const untouched =
        fitState !== null &&
        view.getResolution() === fitState.resolution &&
        center?.[0] === fitState.center[0] &&
        center?.[1] === fitState.center[1];
      if (untouched) fitToExtent();
    };
    const robotsArrived = sources.robots.once('addfeature', () => {
      // A frame adds its robots one by one; fit after the whole frame is in.
      queueMicrotask(refitOnFirstRobots);
    });

    // Zoom moves in pyramid levels rather than by a factor. The current zoom may sit between steps
    // (squeezed by constraints), so round, then move one level.
    const stepZoom = (delta: number) => {
      const view = map.getView();
      const zoom = view.getZoom();
      if (zoom === undefined) return;
      view.setZoom(Math.round(zoom) + delta);
    };
    handlersRef.current.onViewReady?.({
      zoomIn: () => stepZoom(1),
      zoomOut: () => stepZoom(-1),
      fit: () => {
        fitToExtent();
      },
      centerOn: (x, y) => {
        map.getView().animate({ center: [x, y], duration: 250 });
      },
    });

    const view = map.getView();
    const emitResolution = () => handlersRef.current.onResolutionChange?.(view.getResolution());
    view.on('change:resolution', emitResolution);
    emitResolution();

    return () => {
      handlersRef.current.onViewReady?.(null);
      // Remove the Overlay first: otherwise `map.dispose()` takes the popup DOM with it and React later
      // crashes unmounting the same node.
      if (popupOverlayRef.current) {
        map.removeOverlay(popupOverlayRef.current);
        popupOverlayRef.current = null;
      }
      resizeObserver.disconnect();
      unByKey(robotsArrived);
      minimapButton?.removeEventListener('click', onMinimapToggle);
      syncMinimapButtonRef.current = null;
      minimapCanvasArea?.removeEventListener('pointerdown', onMinimapJump);
      container.removeEventListener('mouseleave', leave);
      detachRobotMenu();
      detachPerf();
      map.setTarget(undefined);
      map.dispose();
      mapRef.current = null;
      sourcesRef.current = null;
      layersRef.current = null;
      if (import.meta.env.DEV) {
        delete (window as unknown as { __probeLayoutTest?: unknown }).__probeLayoutTest;
      }
    };
    // `bottomClearance` is a per-view constant (88 in the fleet view, 0 in the editor), so it never
    // needs a map rebuild; as a dependency, one value change would reset the whole map.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [extent, setPendingLink]);

  // The ref sync effect above runs first, so the button reads the new labels.
  useEffect(() => {
    syncMinimapButtonRef.current?.();
  }, [minimapLabels.tip, minimapLabels.collapse, minimapLabels.expand]);

  // Tiles of the published background version (ADR-028).
  useEffect(() => {
    const layer = tileLayerRef.current;
    const overview = overviewTileLayerRef.current;
    if (!layer) return undefined;
    if (!backgroundTiles) {
      layer.setSource(null);
      overview?.setSource(null);
      return undefined;
    }

    const { mapId, versionId, maxZoom } = backgroundTiles;
    // The grid stops at the level the server actually rendered: deeper zooms upscale the last level
    // instead of requesting levels that do not exist (the server would answer those with transparent
    // tiles, a wasted round trip).
    const source = new TileImage({
      projection: createMapProjection(extent),
      tileGrid: createMapTileGrid(extent, maxZoom),
      tileUrlFunction: ([z, x, y]) =>
        `/maps/${mapId}/versions/${versionId}/tiles/${z}/${x}/${y}`,
      // Tiles are behind auth, and `<img src>` cannot carry a Bearer token. Fetch them directly, hand
      // over an object URL and revoke it once loaded.
      tileLoadFunction: (tile, src) => {
        const image = (tile as ImageTile).getImage() as HTMLImageElement;
        void apiClient
          .getBlob(src)
          .then((blob) => {
            const objectUrl = URL.createObjectURL(blob);
            image.onload = () => URL.revokeObjectURL(objectUrl);
            image.onerror = () => URL.revokeObjectURL(objectUrl);
            image.src = objectUrl;
          })
          .catch(() => tile.setState(TileState.ERROR));
      },
    });
    layer.setSource(source);
    // Both layers share one source, so the tile cache and requests stay single.
    overview?.setSource(source);
    return () => {
      layer.setSource(null);
      overview?.setSource(null);
      source.dispose();
    };
  }, [backgroundTiles, extent]);

  // Background placeholder, visible only for a background not imported yet.
  useEffect(() => {
    const map = mapRef.current;
    const source = sourcesRef.current?.background;
    const layer = placeholderLayerRef.current;
    if (!map || !source || !layer) return;
    layer.setVisible(!backgroundTiles);
    if (backgroundTiles) {
      source.clear();
      return;
    }

    const [minX, minY, maxX, maxY] = extent;
    const inset = 40;
    const midX = (minX + maxX) / 2;
    const midY = (minY + maxY) / 2;
    source.clear();
    source.addFeatures([
      new Feature(
        new Polygon([
          [
            [minX + inset, minY + inset],
            [maxX - inset, minY + inset],
            [maxX - inset, maxY - inset],
            [minX + inset, maxY - inset],
            [minX + inset, minY + inset],
          ],
        ]),
      ),
      new Feature(
        new LineString([
          [midX, maxY - inset],
          [midX, midY],
        ]),
      ),
      new Feature(
        new LineString([
          [minX + inset * 3, midY],
          [maxX - inset, midY],
        ]),
      ),
    ]);
    layer.setStyle(
      new Style({
        stroke: new Stroke({
          color: theme.palette.probe.mapPlaceholder,
          width: 2,
        }),
      }),
    );
  }, [backgroundTiles, extent, theme.palette.probe.mapPlaceholder]);

  // Live robot markers: updated at 5 Hz, so features are reused and only coordinates move.
  useEffect(() => {
    const source = sourcesRef.current?.robots;
    const layer = robotLayerRef.current;
    if (!source || !layer) return;
    const features = robotFeaturesRef.current;

    // When the background arrives the extent changes and the map is rebuilt with new sources. A stale
    // cache would make the reuse branch edit features of the old source, adding nothing to the new
    // map (all markers vanish).
    if (robotSourceRef.current !== source) {
      robotSourceRef.current = source;
      features.clear();
    }

    if (!robots) {
      source.clear();
      features.clear();
      layer.setVisible(false);
      return;
    }
    layer.setVisible(true);

    // A changed head must reach robots standing still too, which get no change of their own.
    const head = subdued ? sharedLabelHead(robots.map((r) => r.label)) : '';
    if (head !== robotLabelHeadRef.current) {
      robotLabelHeadRef.current = head;
      layer.changed();
    }

    const seen = new Set<string>();
    for (const robot of robots) {
      seen.add(robot.robotId);
      const existing = features.get(robot.robotId);
      if (existing) {
        const before = existing.get('marker') as RobotMarker | undefined;
        existing.set('marker', robot, /* silent */ true);
        // Moving the point already fires the feature's change; a robot standing still needs one only
        // when its status, heading or badge changed.
        const point = existing.getGeometry() as Point;
        const [x, y] = point.getCoordinates();
        if (x !== robot.x || y !== robot.y) point.setCoordinates([robot.x, robot.y]);
        else if (!before || !sameMarker(before, robot)) existing.changed();
        continue;
      }
      const feature = new Feature(new Point([robot.x, robot.y]));
      feature.set('featureKind', 'robot');
      feature.set('featureId', robot.robotId);
      feature.set('marker', robot);
      features.set(robot.robotId, feature);
      source.addFeature(feature);
    }
    // Remove robots that disappeared; otherwise a ghost stays at their last position.
    for (const [robotId, feature] of features) {
      if (seen.has(robotId)) continue;
      source.removeFeature(feature);
      features.delete(robotId);
    }
  // `extent` triggers a map rebuild: markers must be re-added right after it, even without a new WS
  // frame (robots with only a seed pose).
  }, [robots, extent, subdued]);

  // Robot marker style: the disc's colour says the status, the shape on it the kind (`robotMark`), and
  // the arrow or a notch the heading; selection shows as a ring.
  //
  // `extent` is a dependency because a new extent rebuilds the map and its layers are new objects.
  // The style was set on the old layer; without setting it again the new layer has no style and
  // OL's default (blue dot) is drawn, losing status colour, heading, label and the selection ring.
  // The visibility and overlay style effects below depend on `extent` for the same reason.
  useEffect(() => {
    const layer = robotLayerRef.current;
    if (!layer) return;
    // What each robot was last drawn with. Every robot is styled anew on every frame at 5 Hz, while most
    // look as they did the frame before and have only moved.
    let drawn = new WeakMap<object, { marker: RobotMarker; resolution: number; head: string; styles: Style[] }>();
    // A name is measured for its plate, so a font that arrives late asks for new ones.
    const forget = () => {
      drawn = new WeakMap();
    };
    checkedFonts.on('propertychange', forget);
    layer.setStyle((feature, resolution) => {
      const marker = feature.get('marker') as RobotMarker | undefined;
      if (!marker) return undefined;
      const head = robotLabelHeadRef.current;
      const last = drawn.get(feature);
      if (last && last.resolution === resolution && last.head === head && looksSame(last.marker, marker)) {
        return last.styles;
      }
      // An out-of-service robot is drawn grey (ADR-068). The status is not erased (the roster still says
      // Working); only the map puts "takes no new work now" first, because that is a judgement made on
      // the map.
      const offDuty = marker.inService === false;
      const base = offDuty ? theme.palette.text.disabled : statusColor(theme, marker.status);
      // A seed pose means "not measured yet", so it is drawn translucent.
      const color = marker.source === 'seed' ? alpha(base, 0.45) : base;
      const selected = selectedRobotId === marker.robotId;
      const dark = theme.palette.mode === 'dark';
      // Sizes and colours follow the mockup at full size; the drawing is scaled, never redrawn, so the
      // icon cache does not grow with every zoom step.
      const alarm = alarmMarkOf(marker.alarmGrade);
      const k = Math.max(robotMarkerScale(resolution), alarm?.named ? ALARM_MIN_SCALE : 0);
      const fullDisc = selected ? 26 : 21;
      const discSize = fullDisc * k;
      const arrowSize = (selected ? 15 : 12) * k;
      const edge = alpha(theme.palette.common.white, dark ? 0.92 : 1);
      // Outside the selection's own ring, so a picked robot shows both.
      const ringRadius = fullDisc / 2 + ALARM_RING_GAP * (selected ? 2 : 1);
      const discSrc = robotDiscSrc(
        color,
        edge,
        selected ? alpha(theme.palette.primary.main, dark ? 0.35 : 0.22) : null,
        fullDisc / 2,
        offDuty,
        alarm && {
          tone: theme.palette[alarm.tone].main,
          radius: ringRadius,
          filled: alarm.filled,
          doubled: alarm.doubled,
        },
      );
      const mark = robotMarkOf(marker.kind);
      const parts = robotMarkParts(mark, discSize);
      // `theta` is math CCW; Icon rotation is clockwise with the shape pointing north.
      const heading = (drawnHeading(marker) * Math.PI) / 180;
      const label = marker.label.slice(head.length);
      const name = offDuty ? (offText(label, offLabel) ?? label) : label;
      // Names are placed from the highest z-index down: first every disc and ring, which no name may
      // cover, then the alarm tags by grade, then the usual labels at 0. A tag with no room is dropped
      // and its robot keeps the ring. A robot with an alarm is drawn over the others, by grade.
      const discZ = ROBOT_DISC_Z + (alarm ? alarm.rank * 3 : 0);
      const markZ = discZ + 1;
      // How far the robot reaches from its centre, half the ring's line included; in half pixels, so
      // that zooming asks for few sizes.
      const reach = alarm ? ringRadius + (alarm.doubled ? ALARM_RING_GAP : 0) + ALARM_RING_LINE / 2 : fullDisc / 2;
      const outline = Math.ceil(reach * k * 2) / 2;
      const styles = [
        new Style({
          zIndex: discZ,
          // The grid was rasterised at 2×, so one grid unit = one CSS px at full size.
          image: new Icon({ src: discSrc, scale: 0.5 * k, declutterMode: 'none' }),
        }),
        // What names keep off. Not the disc's icon, whose square is twice as wide as the disc.
        new Style({ zIndex: discZ, image: robotOutline(outline) }),
      ];
      if (!alarm?.named) {
        // Just under the robot, whatever its size: half the line and the plate's upper padding.
        const drop = outline + ROBOT_NAME_GAP + measureTextHeight(SMALL_LABEL_FONT) / 2 + 1;
        const text = pointLabel(name, color, theme.palette.probe.mapCanvas, drop, selected);
        if (text) styles.push(new Style({ zIndex: 0, text }));
      }
      if (alarm?.named) styles.push(alarmTag(theme, alarm, name, outline + ROBOT_NAME_GAP, alarm.rank, selected));
      // What sits on a disc goes above every disc of its grade, so robots standing close still show
      // which way each one heads.
      if (parts.arrow) {
        styles.push(
          new Style({
            zIndex: markZ,
            image: new Icon({
              src: parts.arrow === 'bar' ? ROBOT_ARROW_BAR_SRC : ROBOT_ARROW_SRC,
              scale: arrowSize / ROBOT_ICON_INTRINSIC,
              rotation: heading,
              rotateWithView: true,
              declutterMode: 'none',
            }),
          }),
        );
      }
      if (parts.notch) {
        styles.push(
          new Style({
            zIndex: markZ,
            image: new Icon({
              src: robotNotchSrc(color, edge, fullDisc / 2, ROBOT_DISC_GRID),
              // Drawn on the disc's grid, so the disc's scale keeps it on the rim.
              scale: 0.5 * k,
              rotation: heading,
              rotateWithView: true,
              declutterMode: 'none',
            }),
          }),
        );
      }
      const glyphSrc = parts.glyph ? robotGlyphSrc(mark) : null;
      if (glyphSrc) {
        styles.push(
          new Style({
            zIndex: markZ,
            // Upright whatever the heading or the map's turn: a turned glyph reads on its side.
            image: new Icon({
              src: glyphSrc,
              scale: ((selected ? 16 : 13) * k) / ROBOT_ICON_INTRINSIC,
              declutterMode: 'none',
            }),
          }),
        );
      }
      const badgeSrc = marker.payloadHold
        ? cornerBadgeSrc(theme.palette.warning.main, theme.palette.background.paper)
        : marker.payload === 'mismatch'
          ? cornerBadgeSrc(
              theme.palette.background.paper,
              theme.palette.warning.dark,
              ALERT_PATHS,
              theme.palette.warning.dark,
            )
          : marker.payload === 'laden'
            ? cornerBadgeSrc(
                theme.palette.probe.mapPayload,
                theme.palette.background.paper,
                PACKAGE_PATHS,
                theme.palette.primary.contrastText,
              )
            : null;
      if (badgeSrc) {
        styles.push(
          new Style({
            image: new Icon({
              src: badgeSrc,
              // 15 px on screen at full size, at the disc's upper-right edge.
              scale: 0.5 * k,
              displacement: [discSize / 2, discSize / 2],
              declutterMode: 'none',
            }),
            zIndex: markZ,
          }),
        );
      }
      if (marker.speedCap) {
        const info = theme.palette.info;
        const paper = theme.palette.background.paper;
        styles.push(
          new Style({
            image: new Icon({
              src:
                marker.speedCap === 'stood'
                  ? cornerBadgeSrc(info.main, paper, SPEED_PATHS, info.contrastText)
                  : cornerBadgeSrc(paper, info.main, SPEED_PATHS, info.main),
              scale: 0.5 * k,
              // The disc's upper-left edge, clear of the payload badge on the right.
              displacement: [-discSize / 2, discSize / 2],
              declutterMode: 'none',
            }),
            zIndex: markZ,
          }),
        );
      }
      drawn.set(feature, { marker, resolution, head, styles });
      return styles;
    });
    layer.changed();
    return () => checkedFonts.un('propertychange', forget);
    // `offLabel`: when the locale changes, the label word of disabled robots must be redrawn.
  }, [selectedRobotId, theme, extent, offLabel]);

  // Overlapping point labels (nodes, equipment, robots) are decluttered, in the editor as on the
  // monitor: symbols are always drawn and only labels drop out, since labels piled on one another
  // read as none. A picked item's label is kept (`pointLabel`), and zooming in brings the rest back.
  // A robot's outline, alarm ring included, is an obstacle, so no label lands on it.
  //
  // Zone names join in the editor only. On the monitor a zone also carries its occupancy chip,
  // which must never drop, so there a zone name drops only when its zone is too narrow on screen
  // (the zone style).
  useEffect(() => {
    const layers = layersRef.current;
    const robotLayer = robotLayerRef.current;
    if (!layers || !robotLayer) return;
    for (const layer of [layers.nodes, layers.equipments, robotLayer]) layer.setDeclutter('map-labels');
    layers.zones.setDeclutter(subdued ? false : 'map-labels');
  }, [subdued, extent]);

  // Planned route (dashed + direction marks + destination ring) and trail (solid, fading tail), for
  // the selected robot only. Same status colour as its marker, so they read as one. The effect reads
  // that one colour rather than the robot list, which changes on every 5 Hz frame.
  const selectedStatus = robots?.find((r) => r.robotId === selectedRobotId)?.status ?? null;
  useEffect(() => {
    const source = sourcesRef.current?.route;
    if (!source) return;
    source.clear();
    const color = statusColor(theme, selectedStatus);

    if (trailLine && trailLine.length > 1) {
      // OL strokes have no gradients; per-segment opacity approximates the fade. The array runs past →
      // present, so opacity grows toward the end.
      const feature = new Feature(new LineString(trailLine));
      const segments = trailLine.length - 1;
      feature.setStyle(
        trailLine.slice(0, -1).map(
          (p, i) =>
            new Style({
              geometry: new LineString([p, trailLine[i + 1]]),
              stroke: new Stroke({
                color: alpha(color, 0.08 + 0.82 * ((i + 1) / segments)),
                width: 4,
                lineCap: 'round',
              }),
            }),
        ),
      );
      source.addFeature(feature);
    }

    if (routeLine && routeLine.length > 1) {
      const feature = new Feature(new LineString(routeLine));
      const styles: Style[] = [
        new Style({
          stroke: new Stroke({
            color,
            width: 2.5,
            lineDash: [6, 5],
            lineCap: 'round',
            lineJoin: 'round',
          }),
        }),
      ];
      // Direction marks at 55 % of each segment: an arrowhead on a light disc.
      routeLine.slice(0, -1).forEach((p, i) => {
        const q = routeLine[i + 1];
        const at: [number, number] = [p[0] + (q[0] - p[0]) * 0.55, p[1] + (q[1] - p[1]) * 0.55];
        const angle = Math.atan2(q[1] - p[1], q[0] - p[0]);
        styles.push(
          new Style({
            geometry: new Point(at),
            image: new CircleStyle({
              radius: 7,
              fill: new Fill({ color: alpha(theme.palette.background.paper, 0.9) }),
            }),
          }),
          new Style({
            geometry: new Point(at),
            image: new RegularShape({
              points: 3,
              radius: 4.5,
              rotation: Math.PI / 2 - angle,
              rotateWithView: true,
              fill: new Fill({ color }),
            }),
          }),
        );
      });
      // Destination ring, a dashed circle: where the route ends is what this layer is for.
      styles.push(
        new Style({
          geometry: new Point(routeLine[routeLine.length - 1]),
          image: new CircleStyle({
            radius: 11,
            stroke: new Stroke({ color, width: 2, lineDash: [4, 3] }),
          }),
        }),
      );
      // The ring's name tag (the mockup's `destChip`). Plain text is unreadable on the drawing, so it
      // gets a background in the route colour, which also ties the tag to its route.
      if (routeDestLabel) {
        styles.push(
          new Style({
            geometry: new Point(routeLine[routeLine.length - 1]),
            text: new Text({
              text: routeDestLabel,
              font: SMALL_LABEL_FONT,
              offsetY: 24,
              fill: new Fill({ color: theme.palette.common.white }),
              backgroundFill: new Fill({ color }),
              padding: [2, 5, 2, 5],
            }),
          }),
        );
      }
      feature.setStyle(styles);
      source.addFeature(feature);
    }
  }, [routeLine, routeDestLabel, trailLine, selectedStatus, theme, extent]);

  // Zone occupancy and equipment state arrive at 5 Hz: store them in refs and only request a repaint.
  useEffect(() => {
    zoneStatesRef.current = zoneStates;
    equipmentStatesRef.current = equipmentStates;
    leftOpenLabelRef.current = leftOpenLabel;
    layersRef.current?.zones.changed();
    layersRef.current?.equipments.changed();
  }, [zoneStates, equipmentStates, leftOpenLabel, extent]);

  // Zones the fleet draws itself (doors'): rebuilt when they change, which the caller keeps rare by
  // holding the list's identity while its content is the same.
  useEffect(() => {
    const source = sourcesRef.current?.liveZones;
    if (!source) return;
    source.clear();
    const paper = theme.palette.background.paper;
    for (const zone of liveZones ?? []) {
      if (zone.polygon.length < 3) continue;
      const color = zone.occupied ? theme.palette.primary.main : ZONE_RESERVED_COLOR;
      const feature = new Feature(new Polygon([[...zone.polygon, zone.polygon[0]]]));
      // Chips stand below the outline, one under the other, clear of the door symbol inside it.
      const lowest = zone.polygon.reduce((low, p) => (p[1] < low[1] ? p : low), zone.polygon[0]);
      const centreX = zone.polygon.reduce((sum, p) => sum + p[0], 0) / zone.polygon.length;
      const anchor = new Point([centreX, lowest[1]]);
      feature.setStyle([
        new Style({
          fill: new Fill({
            color: zone.occupied
              ? hatchFill(alpha(color, theme.palette.mode === 'dark' ? 0.26 : 0.16))
              : alpha(color, 0.07),
          }),
          stroke: new Stroke({ color, width: 2, ...(zone.occupied ? {} : { lineDash: [6, 4] }) }),
        }),
        ...zone.chips.map(
          (chip, i) =>
            new Style({
              geometry: anchor,
              text: new Text({
                text: chip.label,
                font: SMALL_LABEL_FONT,
                offsetY: 14 + i * 19,
                ...(chip.kind === 'occupied'
                  ? {
                      fill: new Fill({ color: theme.palette.common.white }),
                      backgroundFill: new Fill({ color: theme.palette.primary.main }),
                    }
                  : {
                      fill: new Fill({ color: ZONE_RESERVED_COLOR }),
                      backgroundFill: new Fill({ color: paper }),
                      backgroundStroke: new Stroke({
                        color: ZONE_RESERVED_COLOR,
                        width: 1.5,
                        lineDash: [3, 2],
                      }),
                    }),
                padding: [2, 5, 1, 5],
              }),
            }),
        ),
      ]);
      source.addFeature(feature);
    }
  }, [liveZones, theme, extent]);

  // The effective enabled verdict is held in a ref too (ADR-068), so style functions read the latest
  // one, and a repaint is requested only when the verdict function changes. Callers memoize it: a
  // new closure per render would repaint every layer on every 5 Hz frame.
  useEffect(() => {
    enabledOfRef.current = enabledOf;
    if (!layersRef.current) return;
    (Object.values(layersRef.current) as VectorLayer<VectorSource>[]).forEach((l) => l.changed());
  }, [enabledOf]);

  // Popup position; without a coordinate the Overlay hides (the content stays).
  //
  // The side it attaches to flips with where the target is on screen (the mockup's
  // `popupLeft/popupTop`). A fixed side clips the popup off the canvas for targets near the edge,
  // and the edges (origin, wall docks) are exactly where people look often.
  useEffect(() => {
    const overlay = popupOverlayRef.current;
    const map = mapRef.current;
    if (!overlay) return;
    if (!popupAt) {
      overlay.setPosition(undefined);
      // Shown again later, even for the same target, it is a new popup and pans again.
      pannedForRef.current = null;
      return;
    }
    const pixel = map?.getPixelFromCoordinate(popupAt);
    const size = map?.getSize();
    // A target that moves without changing sides keeps the slide that holds the popup on the map;
    // resetting it here would make the popup jump for a frame on every robot update.
    if (pixel && size) {
      const side = popupSide(pixel, size);
      if (overlay.getPositioning() !== side.positioning || pannedForRef.current !== popupKey) {
        overlay.setPositioning(side.positioning);
        overlay.setOffset(side.offset);
      }
    }
    overlay.setPosition(popupAt);
    if (popupKey !== pannedForRef.current) {
      pannedForRef.current = popupKey;
      // Measured after the next render: the overlay's pixel is the last frame's until then, and a
      // view still fitting the site would move it again.
      if (map) {
        // A drag or an animation under way would cancel the pan, so it waits until both are done.
        const settle = () => {
          const view = map.getView();
          if (view.getAnimating() || view.getInteracting()) map.once('postrender', settle);
          else panIntoView(map, overlay, bottomClearance);
        };
        map.once('postrender', settle);
        map.render();
      }
    }
  }, [popupAt, popupKey, extent, bottomClearance]);

  // The popup is held to the height that fits between the map's pan margins and the bottom band
  // (`mapPopover` reads it): taller, no pan could keep its head and its actions both on the map.
  // A resized map moves the popup only on its next render, so a shown popup pans after that render;
  // measured before it, the popup's old place gives the wrong pan.
  useEffect(() => {
    const element = popupRef.current;
    const map = mapRef.current;
    if (!element || !map) return;
    const hold = () => {
      const height = map.getSize()?.[1];
      if (height === undefined) return;
      const full = height - 2 * POPUP_PAN_MARGIN_PX;
      // On a low map the band would leave the popup almost no room, so it takes the band's height.
      const room = Math.max(0, Math.floor(full - bottomClearance < POPUP_MIN_ROOM_PX ? full : full - bottomClearance));
      element.style.setProperty(MAP_POPUP_MAX_HEIGHT_VAR, `${room}px`);
    };
    const settle = () => {
      if (pannedForRef.current === null) return;
      const view = map.getView();
      if (view.getAnimating() || view.getInteracting()) map.once('moveend', settle);
      else panIntoView(map, popupOverlayRef.current, bottomClearance);
    };
    const resized = () => {
      hold();
      map.once('postrender', settle);
    };
    hold();
    map.on('change:size', resized);
    return () => map.un('change:size', resized);
  }, [extent, bottomClearance]);

  // A shown popup that grows (a fold opened, a line added) pans again. A popup attached by its
  // bottom grows upward, so without this its head, and the close button on it, would leave the map.
  // Grown while the view moves, it pans once the move ends: a pan started then would cut it short.
  useEffect(() => {
    const element = popupRef.current;
    const map = mapRef.current;
    if (!element || !map || typeof ResizeObserver === 'undefined') return;
    let height = element.offsetHeight;
    let waiting = false;
    const pan = () => {
      if (pannedForRef.current !== null) panIntoView(map, popupOverlayRef.current, bottomClearance);
    };
    const observer = new ResizeObserver(() => {
      const grew = element.offsetHeight > height;
      height = element.offsetHeight;
      if (!grew || pannedForRef.current === null) return;
      const view = map.getView();
      if (!view.getAnimating() && !view.getInteracting()) {
        pan();
        return;
      }
      if (waiting) return;
      waiting = true;
      map.once('moveend', () => {
        waiting = false;
        pan();
      });
    });
    observer.observe(element);
    return () => observer.disconnect();
  }, [extent, bottomClearance]);

  // A shown popup stays on the map, clear of its margins and the bottom band, while the view moves
  // under it (a wheel zoom, a drag, a follow). The pans above happen only when it opens or grows, so
  // a zoom could carry it off the edge or under the rewind bar, out of reach of the pointer. On every
  // frame it takes the side its target now calls for and, if it still overruns, slides by the
  // overrun alone: the view itself never moves, so the person's zoom stands.
  useEffect(() => {
    const map = mapRef.current;
    const overlay = popupOverlayRef.current;
    if (!map || !overlay) return;
    let frame = 0;
    const keep = () => {
      frame = 0;
      const element = overlay.getElement();
      const at = overlay.getPosition();
      const target = map.getTargetElement();
      const size = map.getSize();
      if (!element || !at || !target || !size) return;
      const side = popupSide(map.getPixelFromCoordinate(at), size);
      if (overlay.getPositioning() !== side.positioning) {
        overlay.setPositioning(side.positioning);
        overlay.setOffset(side.offset);
        frame = requestAnimationFrame(keep);
        return;
      }
      // The slide already applied, read back from the offset, so the box is measured as if unslid.
      const [ox, oy] = overlay.getOffset();
      const slidX = ox - side.offset[0];
      const slidY = oy - side.offset[1];
      const box = target.getBoundingClientRect();
      const pop = element.getBoundingClientRect();
      const m = POPUP_PAN_MARGIN_PX;
      const dx = nudgeInto(pop.left - slidX, pop.right - slidX, box.left + m, box.right - m);
      const dy = nudgeInto(pop.top - slidY, pop.bottom - slidY, box.top + m, box.bottom - m - bottomClearance);
      if (dx !== slidX || dy !== slidY) overlay.setOffset([side.offset[0] + dx, side.offset[1] + dy]);
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(keep);
    };
    map.on('postrender', schedule);
    return () => {
      map.un('postrender', schedule);
      if (frame) cancelAnimationFrame(frame);
    };
  }, [extent, bottomClearance]);

  const followOn = follow !== null;
  const followX = follow?.at?.[0] ?? null;
  const followY = follow?.at?.[1] ?? null;
  const followTheta = follow?.theta ?? 0;
  const followHeadingUp = follow?.headingUp ?? false;
  const followPaused = follow?.paused ?? false;
  followPausedRef.current = followPaused;
  // The first update after a change of follow, heading or pause glides there; the 5 Hz updates after it jump.
  const followGlideRef = useRef(false);

  // Entering a follow: padding that puts the robot low on the screen, a scale at which node numbers
  // read, and a wheel that zooms about the robot rather than the pointer (the next update would pull
  // the pointer's spot away again). Leaving gives the resting padding back and turns the map upright.
  useEffect(() => {
    const map = mapRef.current;
    if (!map || followingRef.current === followOn) return;
    followingRef.current = followOn;
    const view = map.getView();
    const wheel = map
      .getInteractions()
      .getArray()
      .find((interaction): interaction is MouseWheelZoom => interaction instanceof MouseWheelZoom);
    if (!followOn) {
      view.padding = [FIT_MARGIN_PX, FIT_MARGIN_PX, FIT_MARGIN_PX + bottomClearance, FIT_MARGIN_PX];
      wheel?.setMouseAnchor(true);
      const upright = () => view.animate({ rotation: 0, duration: 250 });
      // A drag that ended the follow is still under way, and it would cancel the turn: turn after it.
      if (view.getInteracting()) map.once('moveend', upright);
      else upright();
      return;
    }
    const below = bottomClearance + followBottomClearance;
    const height = map.getSize()?.[1] ?? 0;
    view.padding = [Math.round(FOLLOW_TOP_SHARE * Math.max(0, height - below)), 0, below, 0];
    wheel?.setMouseAnchor(false);
    followGlideRef.current = true;
  }, [followOn, bottomClearance, followBottomClearance, extent]);

  useEffect(() => {
    followGlideRef.current = true;
  }, [followHeadingUp, followPaused]);

  // The latest robot pose and heading choice, and whether an update already waits for the view to
  // come to rest.
  const followLatestRef = useRef({ x: followX, y: followY, theta: followTheta, headingUp: followHeadingUp });
  const followWaitingRef = useRef(false);

  // Each update while following: the robot back in place and, heading up, the map turned so it faces
  // up. While a pinch, a drag or an animation moves the view, the update waits for it to end rather
  // than cutting it short, then applies the latest pose: a robot that stopped meanwhile sends no
  // change that would bring the view to it later.
  useEffect(() => {
    followLatestRef.current = { x: followX, y: followY, theta: followTheta, headingUp: followHeadingUp };
    const map = mapRef.current;
    if (!map || !followOn || followPaused) return;
    const apply = () => {
      if (!followingRef.current || followPausedRef.current || mapRef.current !== map) return;
      const view = map.getView();
      if (view.getAnimating() || view.getInteracting()) {
        if (!followWaitingRef.current) {
          followWaitingRef.current = true;
          map.once('moveend', () => {
            followWaitingRef.current = false;
            apply();
          });
        }
        return;
      }
      const { x, y, theta, headingUp } = followLatestRef.current;
      const current = view.getRotation();
      const target = headingUp ? theta - Math.PI / 2 : 0;
      // The shortest way round, so a heading crossing ±180° turns the map a little, not all the way.
      const turn = Math.atan2(Math.sin(target - current), Math.cos(target - current));
      const rotation =
        Math.abs(turn) > FOLLOW_ROTATION_DEADBAND || !headingUp
          ? current + turn
          : Math.abs(turn) > FOLLOW_ROTATION_DONE
            ? current + turn * FOLLOW_SETTLE_SHARE
            : current;
      // A robot that stopped sends nothing more to ease by: once updates pause, the rest is turned in one go.
      if (headingUp && Math.abs(turn - (rotation - current)) > FOLLOW_ROTATION_DONE) {
        settleTimer = window.setTimeout(() => {
          if (!followingRef.current || followPausedRef.current || mapRef.current !== map) return;
          if (view.getAnimating() || view.getInteracting() || !followLatestRef.current.headingUp) return;
          const now = view.getRotation();
          const exact = followLatestRef.current.theta - Math.PI / 2;
          view.animate({ rotation: now + Math.atan2(Math.sin(exact - now), Math.cos(exact - now)), duration: 300 });
        }, FOLLOW_SETTLE_MS);
      }
      const center = x !== null && y !== null ? [x, y] : view.getCenter();
      if (followGlideRef.current) {
        followGlideRef.current = false;
        const resolution = view.getResolution();
        view.animate({
          center,
          rotation,
          resolution:
            resolution !== undefined && resolution > FOLLOW_RESOLUTION ? FOLLOW_RESOLUTION : resolution,
          duration: 300,
        });
        return;
      }
      if (center) view.setCenter(center);
      if (rotation !== current) view.setRotation(rotation);
    };
    let settleTimer: number | undefined;
    apply();
    return () => window.clearTimeout(settleTimer);
  }, [followOn, followX, followY, followTheta, followHeadingUp, followPaused]);

  // Layer visibility mirrors the panel toggles.
  useEffect(() => {
    const layers = layersRef.current;
    if (!layers) return;
    (Object.keys(layers) as OverlayLayerKey[]).forEach((key) =>
      layers[key].setVisible(visibility[key]),
    );
  }, [visibility, extent]);

  // Styles read the document and selection through refs, so a change only requests a repaint.
  useEffect(() => {
    const layers = layersRef.current;
    if (!layers) return;
    const colors = taxonomyColors(theme);
    const selectedColor = theme.palette.primary.main;
    const isSelected = (kind: SelectionKind, id: string) => selectionHas(selectedRef.current, kind, id);

    /** Whether this object is in use now; without a verdict, the design value. */
    const inUse = (kind: SelectionKind, id: string, design: boolean | undefined) => {
      const designed = design ?? true;
      return enabledOfRef.current?.(kind, id, designed) ?? designed;
    };
    const offColor = theme.palette.text.disabled;
    // Seen whole, the monitor's site is the ground its robots stand on: zones and equipment turn
    // neutral there, the graph fades, and all take their colours back close in. Live states and
    // picks keep theirs. Never dashed, which says out of use.
    const neutral = theme.palette.text.secondary;
    const recedes = (resolution: number) => subdued && resolution > NODE_DOT_RESOLUTION;

    layers.zones.setStyle((feature, resolution) => {
      const zone = layoutIndex(docRef.current).zones.get(feature.get('featureId'));
      if (!zone) return undefined;
      const color = colors[zone.taxonomy];
      const selected = isSelected('zone', zone.id);
      const [minX, , maxX] = feature.getGeometry()?.getExtent() ?? [0, 0, 0, 0];
      const labelFits = !subdued || selected || (maxX - minX) / resolution >= ZONE_LABEL_MIN_PX;
      const name = labelFits ? zone.name : undefined;

      // A disabled zone keeps the area and drops only its rules (ADR-068), so it stays, grey and
      // dashed. It precedes occupancy and reservation because a zone without rules cannot be occupied.
      if (!inUse('zone', zone.id, zone.enabled)) {
        return new Style({
          fill: new Fill({ color: alpha(offColor, 0.08) }),
          stroke: new Stroke({
            color: selected ? selectedColor : offColor,
            width: selected ? 3.5 : 2,
            lineDash: OFF_DASH,
          }),
          text: (() => {
            const label = labelFits ? offText(zone.name, offLabel) : undefined;
            return label
              ? new Text({
                  text: label,
                  font: LABEL_FONT,
                  fill: new Fill({ color: offColor }),
                  stroke: labelHalo(theme.palette.probe.mapCanvas),
                  overflow: true,
                  ...(selected ? { declutterMode: 'none' as const } : {}),
                })
              : undefined;
          })(),
        });
      }

      // Live occupancy (fleet view): colour plus a non-colour cue (hatching, dashed border, chip).
      const live = zoneStatesRef.current?.[zone.id];
      if (live && !selected) {
        const occupied = live.kind === 'occupied';
        const liveColor = occupied ? theme.palette.primary.main : ZONE_RESERVED_COLOR;
        // Seen whole, a busy site has dozens of these at once. They keep their colour, hatching and
        // words, but only outlined, so that what is filled on the map is an alarm.
        const light = recedes(resolution);
        const styles = [
          new Style({
            fill: new Fill({
              color: occupied
                ? hatchFill(alpha(liveColor, theme.palette.mode === 'dark' ? 0.26 : 0.16))
                : alpha(liveColor, 0.07),
            }),
            stroke: new Stroke({
              color: light ? alpha(liveColor, 0.6) : liveColor,
              width: light ? 1.5 : 2.5,
              ...(occupied ? {} : { lineDash: [6, 4] }),
            }),
            text: name
              ? new Text({
                  text: name,
                  font: LABEL_FONT,
                  fill: new Fill({ color: liveColor }),
                  stroke: labelHalo(theme.palette.probe.mapCanvas),
                  overflow: true,
                  offsetY: -9,
                })
              : undefined,
          }),
        ];
        if (live.label) {
          styles.push(
            new Style({
              text: new Text({
                text: live.label,
                font: SMALL_LABEL_FONT,
                fill: new Fill({ color: light ? liveColor : theme.palette.common.white }),
                backgroundFill: new Fill({ color: light ? alpha(theme.palette.probe.mapCanvas, 0.85) : liveColor }),
                padding: [2, 5, 1, 5],
                offsetY: 10,
                overflow: true,
              }),
            }),
          );
        }
        return styles;
      }

      // On the monitor red is an alarm's, so a restricted zone says no entry by hatching instead.
      const dark = theme.palette.mode === 'dark';
      const barred = subdued && zone.taxonomy === 'restricted';
      const quiet = !selected && (barred || recedes(resolution));
      return new Style({
        fill: new Fill({
          color: barred
            ? hatchFill(alpha(neutral, dark ? 0.45 : 0.35), true)
            : quiet
              ? alpha(neutral, 0.05)
              : alpha(color, dark ? 0.16 : 0.12),
        }),
        stroke: quiet
          ? new Stroke({ color: alpha(neutral, barred ? 0.8 : 0.4), width: 1.5 })
          : new Stroke({ color: selected ? selectedColor : color, width: selected ? 3.5 : 2.5 }),
        text: name
          ? new Text({
              text: name,
              font: LABEL_FONT,
              fill: new Fill({ color: quiet || barred ? neutral : color }),
              stroke: labelHalo(theme.palette.probe.mapCanvas),
              overflow: true,
              ...(selected ? { declutterMode: 'none' as const } : {}),
            })
          : undefined,
      });
    });

    // Link: line plus direction arrowhead near the arrival end. One link = one direction (ADR-072);
    // with a reverse partner both lines shift to the right of their direction (`linkDrawing`). The
    // shifted line is also the hit line: OL hit detection uses the style geometry, so the two of a
    // pair are picked separately. A curved link's feature already holds the curve's points.
    layers.links.setStyle((feature, resolution) => {
      const index = layoutIndex(docRef.current);
      const link = index.links.get(feature.get('featureId'));
      if (!link) return undefined;
      const selected = isSelected('link', link.id);
      const geometry = feature.getGeometry() as LineString;
      const paired = index.paired.has(link.id);
      const drawing = linkDrawing(geometry.getCoordinates() as [number, number][], paired, resolution);
      const line = new LineString(drawing.line);

      // A disabled link only blocks traffic; both end nodes stay (ADR-068). No arrowhead: direction
      // means nothing on a road that cannot be used, and drawing one would read as passable.
      if (!inUse('link', link.id, link.enabled)) {
        return new Style({
          geometry: line,
          stroke: new Stroke({
            color: selected ? selectedColor : offColor,
            width: selected ? 4 : 2.5,
            lineDash: OFF_DASH,
          }),
        });
      }

      // In the fleet view (subdued) the graph is the floor under routes and must be fainter than robots
      // and routes.
      const base = subdued ? alpha(theme.palette.info.main, recedes(resolution) ? 0.2 : 0.3) : theme.palette.info.main;
      const color = selected ? selectedColor : base;
      const lineStyle = new Style({ geometry: line, stroke: new Stroke({ color, width: selected ? 4 : 2.5 }) });
      // The head follows the link's length on screen; a selected link always shows its direction.
      const radius = selected ? ARROW_RADIUS_PX : arrowRadius(drawing.screenLength);
      if (radius === null) return lineStyle;
      return [
        lineStyle,
        new Style({
          geometry: new Point(drawing.arrow),
          image: new RegularShape({
            points: 3,
            radius,
            // RegularShape rotation is clockwise and the coordinate angle counterclockwise; the triangle's tip
            // points up (+90°), so both are corrected together.
            rotation: Math.PI / 2 - drawing.angle,
            rotateWithView: true,
            fill: new Fill({ color }),
          }),
        }),
      ];
    });

    layers.nodes.setStyle((feature, resolution) => {
      const node = layoutIndex(docRef.current).nodes.get(feature.get('featureId'));
      if (!node) return undefined;
      const selected = isSelected('node', node.id);
      const pending = pendingLinkRef.current === node.id;
      // On the monitor a node without a name shows its id: alarms place a robot by node id, and the
      // operator has to find that node on the map. The editor shows the id in its card instead.
      const name = node.label || (subdued ? node.id : undefined);

      // Zoomed out on the monitor, a node is only a dot on its links; a picked node stays whole.
      if (subdued && resolution > NODE_DOT_RESOLUTION && !selected && !pending) {
        const on = inUse('node', node.id, node.enabled);
        return new Style({
          image: new CircleStyle({
            declutterMode: 'none',
            radius: 2,
            fill: new Fill({ color: on ? alpha(theme.palette.info.main, 0.35) : offColor }),
          }),
        });
      }

      // Circles shrink with the map; a picked node keeps enough size to stand out from the rest.
      const k = nodeMarkerScale(resolution);
      const radius = selected || pending ? Math.max(5, 8 * k) : (subdued ? 5 : 6) * k;
      const edge = k < 1 && !selected && !pending ? 1.5 : 2;

      // A disabled node is a place nobody can stand, so its links and ports are unusable too (ADR-068).
      // The map draws only the node grey and dashed; links and ports get their own verdicts.
      if (!inUse('node', node.id, node.enabled)) {
        const color = selected || pending ? selectedColor : offColor;
        return new Style({
          image: new CircleStyle({
            declutterMode: 'none',
            radius,
            fill: new Fill({ color: theme.palette.background.paper }),
            stroke: new Stroke({ color, width: edge, lineDash: [2, 2] }),
          }),
          text: pointLabel(offText(name, offLabel), offColor, theme.palette.probe.mapCanvas, undefined, selected || pending),
        });
      }

      const base = subdued ? alpha(theme.palette.info.main, 0.5) : theme.palette.info.main;
      const color = selected || pending ? selectedColor : base;
      return new Style({
        image: new CircleStyle({
          declutterMode: 'none',
          radius,
          // Fleet tone: canvas-colour fill with a light border (a small circle on the ring, per the mockup).
          fill: new Fill({
            color: subdued ? theme.palette.background.paper : alpha(color, 0.25),
          }),
          stroke: new Stroke({ color, width: pending ? 3 : edge }),
        }),
        text: pointLabel(name, color, theme.palette.probe.mapCanvas, undefined, selected || pending),
      });
    });

    // Ports are not drawn at their own coordinates. Levels 1 and 2 of a multi-level rack share x and
    // y, so separate marks would overlap, and spreading them would draw places that do not exist.
    // The map puts a count badge on the contact node and the property panel tells which level.
    layers.ports.setStyle((feature) => {
      const count = feature.get('portCount') as number | undefined;
      if (!count) return undefined;
      const nodeId = feature.get('featureId') as string;
      const index = layoutIndex(docRef.current);
      const stack = index.portsByNode.get(nodeId) ?? [];
      const selected = stack.some((p) => isSelected('port', p.id));

      // One badge counts several ports of a node. The badge stays live while any of them is usable and
      // turns off only when all are off. Which level is off is told by the popup and property panel
      // (the map does not draw levels apart).
      // When the contact node is off, none of its ports is usable: there is nowhere to stand.
      const contact = index.nodes.get(nodeId);
      const anyUsable =
        inUse('node', nodeId, contact?.enabled) &&
        stack.some((p) => inUse('port', p.id, portEnabled(p)));
      if (stack.length > 0 && !anyUsable) {
        return new Style({
          image: new CircleStyle({
            declutterMode: 'none',
            radius: 7,
            fill: new Fill({ color: alpha(offColor, 0.75) }),
            stroke: new Stroke({ color: theme.palette.background.paper, width: 1.5, lineDash: [2, 2] }),
            displacement: [10, 10],
          }),
          text: new Text({
            text: String(count),
            offsetX: 10,
            offsetY: -10,
            font: '600 10px sans-serif',
            fill: new Fill({ color: theme.palette.getContrastText(offColor) }),
          }),
        });
      }

      // The count badge is not an alarm: primary in the editor, grey in the fleet view.
      const color = selected ? selectedColor : subdued ? theme.palette.grey[500] : theme.palette.primary.main;
      // A red ring on the badge when any port has no owning equipment: a job template cannot target
      // that port (ADR-060). Editor only; it is not something to fix from the fleet view.
      const unowned = subdued ? 0 : (feature.get('unownedPorts') as number | undefined);
      return new Style({
        image: new CircleStyle({
          declutterMode: 'none',
          radius: 7,
          fill: new Fill({ color: alpha(color, 0.85) }),
          stroke: new Stroke({
            color: unowned ? theme.palette.error.main : theme.palette.background.paper,
            width: unowned ? 2.5 : 1.5,
          }),
          displacement: [10, 10],
        }),
        text: new Text({
          text: String(count),
          offsetX: 10,
          offsetY: -10,
          font: '600 10px sans-serif',
          fill: new Fill({ color: theme.palette.getContrastText(color) }),
        }),
      });
    });

    layers.equipments.setStyle((feature, resolution) => {
      const equipment = layoutIndex(docRef.current).equipments.get(feature.get('featureId'));
      if (!equipment) return undefined;
      const selected = isSelected('equipment', equipment.id);

      // Disabled equipment takes all its ports along (ADR-068). It precedes live state because
      // equipment without ports cannot be in use.
      if (!inUse('equipment', equipment.id, equipment.enabled)) {
        return new Style({
          image: new RegularShape({
            declutterMode: 'none',
            points: 4,
            radius: selected ? 10 : 8,
            angle: Math.PI / 4,
            rotation: -equipment.pose.theta,
            rotateWithView: true,
            fill: new Fill({ color: alpha(offColor, 0.14) }),
            stroke: new Stroke({
              color: selected ? selectedColor : offColor,
              width: 2,
              lineDash: OFF_DASH,
            }),
          }),
          text: pointLabel(
            offText(equipment.label ?? equipment.equipment_type, offLabel),
            offColor,
            theme.palette.probe.mapCanvas,
            undefined,
            selected,
          ),
        });
      }

      // Live equipment state (fleet view): filled (in use), outlined (available), dashed (reserved).
      const live = equipmentStatesRef.current?.[equipment.id];
      // A door left open: warning outline, a corner badge like a robot's payload mismatch, and the
      // word under the symbol, so colour is never the only cue.
      if (live === 'leftOpen' && !selected) {
        const warn = theme.palette.warning.main;
        return [
          new Style({
            image: new RegularShape({
              declutterMode: 'none',
              points: 4,
              radius: 9,
              angle: Math.PI / 4,
              rotation: -equipment.pose.theta,
              rotateWithView: true,
              fill: new Fill({ color: alpha(theme.palette.background.paper, 0.94) }),
              stroke: new Stroke({ color: warn, width: 2.5 }),
            }),
            text: pointLabel(
              offText(equipment.label ?? equipment.equipment_type, leftOpenLabelRef.current),
              warn,
              theme.palette.probe.mapCanvas,
            ),
          }),
          new Style({
            image: new RegularShape({
              declutterMode: 'none',
              points: 3,
              radius: 5,
              displacement: [9, 9],
              fill: new Fill({ color: warn }),
              stroke: new Stroke({ color: theme.palette.background.paper, width: 1 }),
            }),
          }),
        ];
      }
      if (live && live !== 'leftOpen' && !selected) {
        const liveColor = {
          inUse: theme.palette.secondary.main,
          available: theme.palette.success.main,
          reserved: ZONE_RESERVED_COLOR,
          fault: theme.palette.error.main,
          offline: theme.palette.text.disabled,
        }[live];
        const filled = live === 'inUse';
        return new Style({
          image: new RegularShape({
            declutterMode: 'none',
            points: 4,
            radius: 9,
            angle: Math.PI / 4,
            rotation: -equipment.pose.theta,
            rotateWithView: true,
            fill: new Fill({
              color: filled ? liveColor : alpha(theme.palette.background.paper, 0.94),
            }),
            stroke: new Stroke({
              color: liveColor,
              width: 2,
              ...(live === 'reserved' ? { lineDash: [3, 3] } : {}),
            }),
          }),
          text: pointLabel(equipment.label ?? equipment.equipment_type, liveColor, theme.palette.probe.mapCanvas),
        });
      }

      const quiet = !selected && recedes(resolution);
      const color = selected ? selectedColor : quiet ? neutral : theme.palette.secondary.main;
      return new Style({
        image: new RegularShape({
          declutterMode: 'none',
          points: 4,
          radius: selected ? 10 : 8,
          angle: Math.PI / 4,
          rotation: -equipment.pose.theta,
          rotateWithView: true,
          fill: new Fill({ color: alpha(color, quiet ? 0.15 : 0.3) }),
          stroke: new Stroke({ color: quiet ? alpha(color, 0.7) : color, width: quiet ? 1.5 : 2 }),
        }),
        text: pointLabel(equipment.label ?? equipment.equipment_type, color, theme.palette.probe.mapCanvas, undefined, selected),
      });
    });

    (Object.values(layers) as VectorLayer<VectorSource>[]).forEach((layer) => layer.changed());
    // `extent`: same reason as the robot style effect above (a rebuilt map has new layers).
  }, [theme, doc, selection, extent, subdued, offLabel]);

  // Rebuild zone, node and equipment features, only on renders where `renderKey` changed.
  useEffect(() => {
    const sources = sourcesRef.current;
    if (!sources) return;
    const current = docRef.current;

    const tag = (feature: Feature, kind: SelectionKind, id: string) => {
      feature.setId(id);
      feature.set('featureKind', kind);
      feature.set('featureId', id);
      return feature;
    };

    sources.zones.clear();
    sources.zones.addFeatures(
      current.zones.map((zone) =>
        tag(new Feature(new Polygon([[...zone.polygon, zone.polygon[0]]])), 'zone', zone.id),
      ),
    );
    sources.nodes.clear();
    sources.nodes.addFeatures(
      current.nodes.map((node) =>
        tag(new Feature(new Point([node.position.x, node.position.y])), 'node', node.id),
      ),
    );
    sources.equipments.clear();
    sources.equipments.addFeatures(
      current.equipments.map((equipment) =>
        tag(new Feature(new Point([equipment.pose.x, equipment.pose.y])), 'equipment', equipment.id),
      ),
    );
  // `extent`: a rebuilt map has new sources, so the features must be added again.
  }, [renderKey, extent]);

  // Port badges, one per node that has ports, not one per port. They sit on their node, so like the
  // link lines they are redrawn on every change of the nodes: a drag of several nodes that the
  // canvas already moved leaves `renderKey` as it was.
  useEffect(() => {
    const sources = sourcesRef.current;
    if (!sources) return;
    const byNode = new Map<string, OverlayDocument['ports']>();
    for (const port of doc.ports) {
      if (!port.node_id) continue;
      const onNode = byNode.get(port.node_id);
      if (onNode) onNode.push(port);
      else byNode.set(port.node_id, [port]);
    }
    sources.ports.clear();
    sources.ports.addFeatures(
      doc.nodes.flatMap((node) => {
        const onNode = byNode.get(node.id);
        if (!onNode) return [];
        const feature = new Feature(new Point([node.position.x, node.position.y]));
        feature.setId(node.id);
        feature.set('featureKind', 'port');
        feature.set('featureId', node.id);
        feature.set('portCount', onNode.length);
        feature.set('unownedPorts', onNode.filter((p) => !p.equip_id).length);
        return [feature];
      }),
    );
  }, [doc.nodes, doc.ports, extent]);

  // Link lines derive from node positions, so they are redrawn on every document change. This effect
  // is what makes a dragged node's lines follow while `renderKey` stays the same. A curved link is
  // drawn along its curve as the kernel evaluates it (ADR-096); one the kernel cannot read is drawn
  // straight, and its card says why.
  useEffect(() => {
    const sources = sourcesRef.current;
    if (!sources) return;
    const nodeAt = new Map(doc.nodes.map((n) => [n.id, n.position]));
    sources.links.clear();
    sources.links.addFeatures(
      doc.links.flatMap((link) => {
        const from = nodeAt.get(link.from);
        const to = nodeAt.get(link.to);
        if (!from || !to) return [];
        const curve = link.trajectory ? curvePoints(link.trajectory) : null;
        const feature = new Feature(new LineString(curve ?? [[from.x, from.y], [to.x, to.y]]));
        feature.setId(link.id);
        feature.set('featureKind', 'link');
        feature.set('featureId', link.id);
        return [feature];
      }),
    );
  }, [doc.nodes, doc.links, extent]);

  // Vertex handles of the selected zone (per the mockup; always shown, apart from Modify's hover
  // handle).
  useEffect(() => {
    const sources = sourcesRef.current;
    const map = mapRef.current;
    if (!sources || !map) return;
    const zone =
      selection?.kind === 'zone' ? doc.zones.find((z) => z.id === selection.id) : undefined;
    sources.handles.clear();
    if (!zone) return;
    sources.handles.addFeatures(zone.polygon.map((v) => new Feature(new Point(v))));
    // Styled through a ref: a positional index (`getLayers().item(n)`) styles the wrong layer as soon
    // as a layer is inserted.
    const layer = handlesLayerRef.current;
    if (!layer) return;
    layer.setStyle(
      new Style({
        image: new RegularShape({
          points: 4,
          radius: 5,
          angle: Math.PI / 4,
          fill: new Fill({ color: theme.palette.background.paper }),
          stroke: new Stroke({ color: theme.palette.primary.main, width: 1.5 }),
        }),
      }),
    );
  }, [doc.zones, selection, renderKey, extent, theme.palette.background.paper, theme.palette.primary.main]);

  // Control points of the selected curved link (ADR-096 D2: a free curve is bent by its control
  // points). The end points sit on the nodes and move with them, so only the inner ones get a handle.
  // While one is dragged the link is redrawn through the kernel and the handle reads the curve's
  // length and tightest radius, or why the kernel refuses it; the release records one edit.
  useEffect(() => {
    const sources = sourcesRef.current;
    const layers = curveLayersRef.current;
    if (!sources || !layers) return undefined;
    sources.curvePolygon.clear();
    sources.curveHandles.clear();
    const link =
      selection?.kind === 'link' && !selection.ids ? doc.links.find((l) => l.id === selection.id) : undefined;
    const trajectory = link?.trajectory;
    if (!link || !trajectory) return undefined;
    const points = trajectory.control_points.map((c): [number, number] => [c.x, c.y]);
    const polygon = new Feature(new LineString(points));
    sources.curvePolygon.addFeature(polygon);
    const handles = points.slice(1, -1).map((point, i) => {
      const handle = new Feature(new Point(point));
      handle.set('featureKind', CURVE_HANDLE);
      handle.set('controlIndex', i + 1);
      return handle;
    });
    sources.curveHandles.addFeatures(handles);

    const muted = theme.palette.text.secondary;
    layers.polygon.setStyle(new Style({ stroke: new Stroke({ color: muted, width: 1, lineDash: [4, 4] }) }));
    const handleImage = new CircleStyle({
      radius: 5,
      fill: new Fill({ color: theme.palette.background.paper }),
      stroke: new Stroke({ color: theme.palette.primary.main, width: 1.5 }),
    });
    layers.handles.setStyle((feature) => {
      const facts = feature.get('facts') as string | undefined;
      return new Style({
        image: handleImage,
        text: facts
          ? new Text({
              text: facts,
              font: SMALL_LABEL_FONT,
              offsetY: -16,
              fill: new Fill({ color: theme.palette.text.primary }),
              backgroundFill: new Fill({ color: alpha(theme.palette.background.paper, 0.9) }),
              padding: [2, 4, 2, 4],
            })
          : undefined,
      });
    });

    const reshaped = (): OverlayTrajectory => ({
      ...trajectory,
      control_points: trajectory.control_points.map((c, i) => {
        const handle = handles[i - 1];
        if (!handle) return c;
        const [x, y] = (handle.getGeometry() as Point).getCoordinates();
        return { ...c, x, y };
      }),
    });
    const onDrag = (event: { feature?: Feature }) => {
      const moved = event.feature;
      if (!moved || moved.get('featureKind') !== CURVE_HANDLE) return;
      const next = reshaped();
      polygon.setGeometry(new LineString(next.control_points.map((c) => [c.x, c.y])));
      const drawn = curvePoints(next);
      if (drawn) sources.links.getFeatureById(link.id)?.setGeometry(new LineString(drawn));
      const facts = curveFactsOf(next);
      const label = facts.ok
        ? `${facts.length.toFixed(2)} m · R ${facts.minRadius === null ? '∞' : `${facts.minRadius.toFixed(2)} m`}`
        : `✕ ${facts.reason}`;
      // Set silently and repaint through the layer: a change on the feature itself fires
      // `changefeature` again, and this handler with it, without end.
      moved.set('facts', label, true);
      layers.handles.changed();
    };
    sources.curveHandles.on('changefeature', onDrag);
    curveReleaseRef.current = () => handlersRef.current.onReshapeCurve?.(link.id, reshaped());
    return () => {
      sources.curveHandles.un('changefeature', onDrag);
      curveReleaseRef.current = null;
    };
  }, [doc.links, doc.nodes, selection, extent, theme]);

  // Leaving a tool clears the pending link and the measurement.
  useEffect(() => {
    if (tool !== 'link') setPendingLink(null);
    if (tool !== 'measure') {
      sourcesRef.current?.measure.clear();
      handlersRef.current.onMeasure?.(null);
    }
  }, [tool, setPendingLink]);

  // Edit interactions, attached and detached by tool and permission. Snap always goes last.
  useEffect(() => {
    const map = mapRef.current;
    const sources = sourcesRef.current;
    if (!map || !sources) return undefined;

    const interactions: (Draw | Modify | Snap | DragBox)[] = [];

    // Shift + drag with the select tool picks every node inside the box, adding to what is picked.
    // Picking changes nothing, so read-only mode has it too. OL's own Shift + drag zooms to a box, so
    // that steps aside while this tool is on.
    let boxZoom: DragZoom | undefined;
    if (tool === 'select') {
      const box = new DragBox({ condition: shiftKeyOnly });
      box.on('boxend', () => {
        const ids = sources.nodes
          .getFeaturesInExtent(box.getGeometry().getExtent())
          .map((feature) => feature.get('featureId') as string | undefined)
          .filter((id): id is string => !!id);
        if (ids.length > 0) handlersRef.current.onSelectMany?.('node', ids);
      });
      interactions.push(box);
      boxZoom = map
        .getInteractions()
        .getArray()
        .find((interaction): interaction is DragZoom => interaction instanceof DragZoom);
      boxZoom?.setActive(false);
    }

    const measureStyle = new Style({
      stroke: new Stroke({ color: theme.palette.text.secondary, width: 2, lineDash: [6, 6] }),
      text: new Text({
        font: SMALL_LABEL_FONT,
        fill: new Fill({ color: theme.palette.text.primary }),
        backgroundFill: new Fill({ color: alpha(theme.palette.background.paper, 0.85) }),
        padding: [2, 4, 2, 4],
        placement: 'line',
      }),
    });

    // Measuring is allowed in read-only mode too: it is an inspection tool that does not change the
    // document.
    if (tool === 'measure') {
      const draw = new Draw({ type: 'LineString', maxPoints: 2 });
      draw.on('drawend', (event) => {
        const geometry = event.feature.getGeometry() as LineString;
        const meters = geometry.getLength();
        sources.measure.clear();
        const feature = new Feature(geometry);
        const style = measureStyle.clone();
        style.getText()?.setText(`${meters.toFixed(2)} m`);
        feature.setStyle(style);
        sources.measure.addFeature(feature);
        handlersRef.current.onMeasure?.(meters);
      });
      interactions.push(draw);
    } else if (!readOnly) {
      if (tool === 'zone') {
        // No source: the finished feature is redrawn from the document.
        const draw = new Draw({ type: 'Polygon' });
        draw.on('drawend', (event) => {
          const geometry = event.feature.getGeometry() as Polygon;
          const polygon = ringToPolygon(geometry.getCoordinates()[0]);
          if (polygon.length >= 3) handlersRef.current.onDrawZone?.(polygon);
        });
        interactions.push(draw);
      } else if (tool === 'node' || tool === 'equipment') {
        const kind = tool;
        const draw = new Draw({ type: 'Point' });
        draw.on('drawend', (event) => {
          const [x, y] = (event.feature.getGeometry() as Point).getCoordinates();
          handlersRef.current.onPlace?.(kind, { x, y, theta: 0 });
        });
        interactions.push(draw);
      } else if (tool === 'select') {
        const modifyZones = new Modify({ source: sources.zones });
        modifyZones.on('modifyend', (event) => {
          event.features.forEach((feature) => {
            const id = feature.get('featureId') as string | undefined;
            const geometry = feature.getGeometry();
            if (!id || !(geometry instanceof Polygon)) return;
            handlersRef.current.onReshapeZone?.(id, ringToPolygon(geometry.getCoordinates()[0]));
          });
        });
        interactions.push(modifyZones);

        // Curve control points, like zone vertices, are shape edits of a selected item, so move lock
        // (which guards placed items against a stray drag) leaves them free. A release records the
        // reshaped curve, wired where the handles are made.
        const curveModify = new Modify({ source: sources.curveHandles });
        curveModify.on('modifyend', () => curveReleaseRef.current?.());
        interactions.push(curveModify);

        // Point moves for nodes and equipment keep theta and change only the position (ports are placed
        // by their contact node, so they are not here). With move lock on, nothing is attached.
        for (const kind of moveLocked ? [] : (['node', 'equipment'] as const)) {
          const source = sources[`${kind}s`];
          const modify = new Modify({ source });
          modify.on('modifyend', (event) => {
            event.features.forEach((feature) => {
              const id = feature.get('featureId') as string | undefined;
              const geometry = feature.getGeometry();
              if (!id || !(geometry instanceof Point)) return;
              const [x, y] = geometry.getCoordinates();
              const current = docRef.current;
              const theta =
                kind === 'node'
                  ? current.nodes.find((n) => n.id === id)?.position.theta
                  : current.equipments.find((e) => e.id === id)?.pose.theta;
              handlersRef.current.onMove?.(kind, id, { x, y, theta: theta ?? 0 });
            });
          });
          interactions.push(modify);
        }
      }
      // `link` and `port` use only `singleclick`, without Draw or Modify.

      // Vertex and edge snapping to both background walls and existing overlay items, so drawings follow
      // the plan. Snap only pairs with a drawing tool: attached alone, without Draw or Modify, it
      // swallows the click and `singleclick` never fires (the port tool silently ignored node clicks).
      // Tools that only point at existing items (link, port) have no geometry to snap, so they get none.
      if (tool !== 'link' && tool !== 'port') {
        interactions.push(new Snap({ source: sources.zones }));
        interactions.push(new Snap({ source: sources.nodes }));
        interactions.push(new Snap({ source: sources.background }));
      }
    }

    interactions.forEach((interaction) => map.addInteraction(interaction));

    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== 'Escape') return;
      const draw = interactions.find((i): i is Draw => i instanceof Draw);
      draw?.abortDrawing();
      setPendingLink(null);
    };
    window.addEventListener('keydown', onKeyDown);

    return () => {
      window.removeEventListener('keydown', onKeyDown);
      interactions.forEach((interaction) => map.removeInteraction(interaction));
      boxZoom?.setActive(true);
    };
  }, [tool, readOnly, moveLocked, theme, setPendingLink]);

  // Dragging one of several picked nodes (or pieces of equipment) moves them all by the same amount,
  // recorded as one step. Attached after the single-point moves above, so it sees a press on a picked
  // item first; a press on an item not picked falls through to the single move. It is rebuilt with
  // the features, since the collection holds the features themselves, and after the effect above so
  // it stays in front of the interactions that effect adds.
  useEffect(() => {
    const map = mapRef.current;
    const sources = sourcesRef.current;
    if (!map || !sources || readOnly || moveLocked || tool !== 'select') return undefined;
    if (!selection?.ids || selection.ids.length < 2) return undefined;
    if (selection.kind !== 'node' && selection.kind !== 'equipment') return undefined;
    const kind = selection.kind;
    const source = kind === 'node' ? sources.nodes : sources.equipments;
    const ids = selection.ids;
    const features = ids.map((id) => source.getFeatureById(id)).filter((f): f is Feature => f instanceof Feature);
    if (features.length < 2) return undefined;
    const translate = new Translate({ features: new Collection(features), hitTolerance: 5 });
    translate.on('translateend', (event) => {
      const [x0, y0] = event.startCoordinate;
      const [x1, y1] = event.coordinate;
      handlersRef.current.onMoveMany?.(kind, ids, x1 - x0, y1 - y0);
    });
    map.addInteraction(translate);
    return () => {
      map.removeInteraction(translate);
    };
  }, [tool, readOnly, moveLocked, theme, selection, renderKey]);

  const crosshair =
    tool === 'measure' || (!readOnly && tool !== 'select');

  return (
    <Box
      ref={containerRef}
      data-testid="layout-canvas"
      sx={{
        position: 'absolute',
        inset: 0,
        cursor: crosshair ? 'crosshair' : 'default',
        bgcolor: theme.palette.probe.mapCanvas,
        // Minimap (OverviewMap): fixed bottom-left, the same surface as everything else on the map.
        // While following, the minimap's place is the caller's dashboard, and an upright site box beside
        // a turned map would read as a second north.
        '& .ol-overviewmap': {
          ...mapSurface,
          left: MAP_INSET,
          bottom: `${MAP_INSET + bottomClearance}px`,
          overflow: 'hidden',
          ...(followOn ? { display: 'none' } : null),
        },
        '& .ol-overviewmap .ol-overviewmap-map': {
          width: MINIMAP_SIZE.width,
          height: MINIMAP_SIZE.height,
          // ol.css gives this a 1px border; left in, a square border with clipped corners remains inside the
          // rounded container.
          border: 0,
          cursor: 'pointer',
        },
        // Collapse toggle. Expanded, it overlaps the minimap's bottom-left corner (ol.css makes it
        // `position: absolute`); collapsed, only the button remains. Flush against the corner it would cut
        // into the rounding and break the frame, so it is inset with its own shadow.
        '& .ol-overviewmap button': {
          display: 'block',
          width: 22,
          height: 22,
          m: '6px',
          p: 0,
          border: 0,
          borderRadius: 1,
          cursor: 'pointer',
          font: 'inherit',
          fontSize: fs.body,
          lineHeight: '22px',
          color: 'text.secondary',
          bgcolor: alpha(theme.palette.background.paper, 0.92),
          boxShadow: 1,
          '&:hover': { bgcolor: 'action.hover', color: 'text.primary' },
          '&:focus-visible': {
            outline: `2px solid ${theme.palette.primary.main}`,
            outlineOffset: 1,
          },
        },
        // Collapsed, the minimap box disappears and only the button stays, so the button carries border and
        // shadow. Keeping the box decoration would leave an empty frame around the 22 px button.
        '& .ol-overviewmap.ol-collapsed': {
          border: 0,
          boxShadow: 'none',
          bgcolor: 'transparent',
        },
        '& .ol-overviewmap.ol-collapsed button': {
          ...mapSurface,
          m: 0,
        },
        // Popups sit above the minimap and toolbar: picking a bottom-left target (a robot at the origin)
        // otherwise hid the lower half of the popup under the minimap.
        '& .ol-overlay-container': { zIndex: 3 },
        // Viewport box: an outer white ring keeps its edge visible over dark drawing lines.
        '& .ol-overviewmap-box': {
          borderRadius: '4px',
          border: `1px solid ${alpha(theme.palette.primary.main, 0.9)}`,
          backgroundColor: alpha(theme.palette.primary.main, 0.12),
          boxShadow: `0 0 0 1px ${alpha(theme.palette.background.paper, 0.75)}, 0 2px 6px ${alpha(theme.palette.common.black, 0.3)}`,
          cursor: 'move',
          // Deep zoom shrinks it to a few px and it vanishes (min-* beats OL's inline size).
          minWidth: 14,
          minHeight: 14,
        },
        // Background tiles are rendered once (the content hash must not differ by theme). In the dark theme
        // that single set is inverted so it reads on a dark floor.
        ...(theme.palette.mode === 'dark' && {
          '& .probe-background-tiles': { filter: 'invert(1) hue-rotate(180deg)' },
        }),
      }}
    >
      {/*
       * Popup container positioned by OL `Overlay`; React fills the content. Position goes on the
       * container OL wraps it in: positioning this box itself would float it relative to that
       * container and `positioning` would be ignored.
       */}
      <Box ref={popupRef}>
        {popup}
      </Box>
    </Box>
  );
}
