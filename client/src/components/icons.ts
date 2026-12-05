/**
 * Single source of icons; the filled/outlined variant is chosen **here only**.
 *
 * The design uses outlined icons, so `Outlined` is the default. Filled icons are an exception
 * for **two separate reasons**:
 *   (a) **Something running now**: rewind play/pause, solution start/stop.
 *   (b) **Must match the map marker shape**: `Navigation` for virtual robots. The map draws a
 *       robot as a filled arrowhead (`FleetMap` legend), so the menu uses the filled glyph too.
 *       The reason differs from (a), so do not judge it by (a)'s rule.
 *
 * One name per concept, because two names for one meaning eventually diverge: delete is
 * `DeleteOutline`, copy is `ContentCopy`, lock is `Lock`, pin is `PushPin`.
 *
 * The rules live in `design/icon-map.md`. The moment a file imports `@mui/icons-material`
 * directly, mixed variants come back.
 */
import { createSvgIcon } from '@mui/material/utils';
import { common } from '@mui/material/colors';
import { createElement } from 'react';

export type { SvgIconComponent } from '@mui/icons-material';

export {
  // ── Filled (a): running now ──────────────────────────────────────────
  FastRewind as Rewind, // Rewind glyph (filled, reason (a)).
  Pause,
  PlayArrow,
  Stop,

  // ── Filled (b): same shape as the map marker ──────────────────────────
  Navigation,

  // ── Outlined ───────────────────────────────────────────────────────
  AccountCircleOutlined as AccountCircle,
  AddOutlined as Add,
  AdjustOutlined as Adjust,
  // Four of the six node alignments (icon-map `align-*`), for the editor's multi-node align row.
  // The two `distribute-*` glyphs are missing from this MUI version and are inline SVGs below.
  AlignHorizontalLeftOutlined as AlignLeft,
  AlignHorizontalRightOutlined as AlignRight,
  AlignVerticalTopOutlined as AlignTop,
  AlignVerticalBottomOutlined as AlignBottom,
  AltRouteOutlined as AltRoute,
  ApartmentOutlined as Apartment,
  ArrowBackOutlined as ArrowBack,
  ArrowDownwardOutlined as ArrowDownward,
  ArrowForwardOutlined as ArrowForward,
  ArrowUpwardOutlined as ArrowUpward,
  AssignmentOutlined as Assignment,
  AttachFileOutlined as AttachFile,
  BarChartOutlined as BarChart,
  BatteryStdOutlined as BatteryStd,
  BoltOutlined as Bolt,
  BookmarksOutlined as Bookmarks,
  BuildOutlined as Build,
  FactCheckOutlined as Protocol,
  CancelOutlined as Cancel,
  CheckOutlined as Check,
  CheckCircleOutlined as CheckCircle,
  ChevronLeftOutlined as ChevronLeft,
  ChevronRightOutlined as ChevronRight,
  CloseOutlined as Close,
  CompareOutlined as Compare,
  ContentCopyOutlined as ContentCopy,
  CropFreeOutlined as CropFree,
  DarkModeOutlined as DarkMode,
  DeleteOutlineOutlined as DeleteOutline,
  DnsOutlined as Dns, // "Manage in software" icon button (icon-map `server`).
  DoDisturbOnOutlined as DoDisturbOn,
  DoneAllOutlined as DoneAll,
  EditOutlined,
  EditOutlined as Edit,
  ErrorOutlineOutlined as ErrorOutline,
  // Background editor snap toggle (icon-map `snap`): a ruled grid, a different shape from the card
  // grid icon `grid`.
  GridOnOutlined as GridOn,
  ExpandMoreOutlined as ExpandMore,
  FormatListBulletedOutlined as FormatListBulleted,
  // A robot's own localization: fixed, a person's seed only, none (icon-map `pose-*`).
  GpsFixedOutlined as GpsFixed,
  GpsNotFixedOutlined as GpsNotFixed,
  GpsOffOutlined as GpsOff,
  GroupOutlined as Group,
  HistoryOutlined as History,
  HourglassEmptyOutlined as HourglassEmpty,
  InfoOutlined as Info,
  InputOutlined as Input,
  HelpOutlineOutlined as HelpOutline, // Page guide "?" (icon-map `help`).
  InsertDriveFileOutlined,
  Inventory2Outlined as Inventory2,
  LabelOutlined as Label, // Payload tags (icon-map `label`); `tag` is a software release's.
  LanguageOutlined as Language, // App bar language picker (icon-map `globe`).
  LayersOutlined as Layers,
  LightModeOutlined as LightMode,
  LinearScaleOutlined as LinearScale,
  LocalOfferOutlined as LocalOffer, // Software release tab and drill-down (icon-map `tag`).
  ListAltOutlined as ListAlt,
  LockOpenOutlined as LockOpen,
  LockOutlined as Lock,
  MapOutlined as Map,
  MemoryOutlined as Memory,
  MenuOutlined as Menu,
  MonitorOutlined as Monitor,
  MoreHorizOutlined as MoreHoriz,
  MyLocationOutlined as MyLocation,
  NearMeOutlined as NearMe,
  NotificationsActiveOutlined as NotificationsActive,
  NotificationsNoneOutlined as NotificationsNone,
  OpenInNewOutlined as OpenInNew,
  // Layout editor dock: move and turn the picked nodes or the whole layout (icon-map `move-rotate`).
  OpenWithOutlined as OpenWith,
  PentagonOutlined as Pentagon,
  // Software instance state (icon-map): an outlined glyph, distinct from the filled `play` / `stop`
  // control buttons.
  PlayCircleOutlineOutlined as PlayCircle,
  PowerOffOutlined as PowerOff,
  PublicOutlined as Public,
  PushPinOutlined as PushPin,
  RadioButtonUncheckedOutlined as RadioButtonUnchecked,
  RedoOutlined as Redo,
  RefreshOutlined as Refresh, // icon-map `refresh`.
  RemoveOutlined as Remove,
  RepeatOutlined as Repeat,
  RestoreOutlined as Restore,
  RocketLaunchOutlined as RocketLaunch,
  ScheduleOutlined as Schedule,
  SearchOutlined as Search,
  SensorsOutlined as Sensors,
  SettingsOutlined as Settings,
  SmartToyOutlined as SmartToy,
  SpeedOutlined as Speed,
  StopCircleOutlined as StopCircle,
  StraightenOutlined as Straighten,
  // Port direction `dir-in` / `dir-out` (icon-map); `dir-both` uses `SwapHoriz`.
  LoginOutlined as DirIn,
  LogoutOutlined as DirOut,
  SwapHorizOutlined as SwapHoriz,
  // Install state "crash loop" (icon-map `sync-problem`): a loop with an exclamation, apart from
  // the triangle of "unresponsive" and the single arrow of the "observe" button.
  SyncProblemOutlined as SyncProblem,
  SystemUpdateAltOutlined as SystemUpdateAlt,
  // Background editor segment tool (icon-map `segment`): two endpoints and the line between,
  // distinct from the node `link`.
  TimelineOutlined as Timeline,
  UndoOutlined as Undo,
  UploadFileOutlined as UploadFile,
  VerifiedUserOutlined as VerifiedUser,
  ViewSidebarOutlined as ViewSidebar,
  VisibilityOffOutlined as VisibilityOff,
  VisibilityOutlined as Visibility,
  WarningAmberOutlined as WarningAmber,
  WarningOutlined as Warning,
  WifiOffOutlined as WifiOff,
  WifiOutlined as Wifi,
} from '@mui/icons-material';

// icon-map `distribute-h` / `distribute-v`: this MUI version (7.3.9) has no
// `HorizontalDistribute` / `VerticalDistribute` even in the base set. The paths are taken as-is
// from the `LayoutEditor` design (two bars and a centre rectangle, stroke 2, round caps). Never
// substitute a glyph with a different meaning.
const STROKE = {
  fill: 'none',
  stroke: 'currentColor',
  strokeWidth: 2,
  strokeLinecap: 'round',
  strokeLinejoin: 'round',
} as const;

function strokeIcon(name: string, ...shapes: ReturnType<typeof createElement>[]) {
  return createSvgIcon(createElement('g', STROKE, ...shapes), name);
}

export const DistributeH = strokeIcon(
  'DistributeH',
  createElement('path', { key: 'a', d: 'M4 3v18' }),
  createElement('path', { key: 'b', d: 'M20 3v18' }),
  createElement('rect', { key: 'c', x: 9, y: 8, width: 6, height: 8, rx: 1 }),
);

export const DistributeV = strokeIcon(
  'DistributeV',
  createElement('path', { key: 'a', d: 'M3 4h18' }),
  createElement('path', { key: 'b', d: 'M3 20h18' }),
  createElement('rect', { key: 'c', x: 8, y: 9, width: 8, height: 6, rx: 1 }),
);

// icon-map OS icons: the three are brand marks with no MUI counterpart. The filled paths are
// taken as-is from the `SwPackageMasterDetail` design.
function fillIcon(name: string, ...shapes: ReturnType<typeof createElement>[]) {
  return createSvgIcon(createElement('g', { fill: 'currentColor' }, ...shapes), name);
}

export const OsLinux = fillIcon(
  'OsLinux',
  createElement('path', {
    key: 'body',
    d: 'M12 2.2c2.1 0 3.4 1.6 3.4 3.9 0 1.4.4 2.2 1.4 3.4 1.3 1.6 2 3.2 2 5 0 3.3-2.9 6.1-6.8 6.1S5.2 17.8 5.2 14.5c0-1.8.7-3.4 2-5 1-1.2 1.4-2 1.4-3.4 0-2.3 1.3-3.9 3.4-3.9Z',
  }),
  createElement('circle', { key: 'e1', cx: 10.3, cy: 7.4, r: 1.05, fill: common.white }),
  createElement('circle', { key: 'e2', cx: 13.7, cy: 7.4, r: 1.05, fill: common.white }),
  createElement('path', {
    key: 'beak',
    d: 'M12 8.6c.9 0 1.7.5 1.7 1.1s-.8 1.1-1.7 1.1-1.7-.5-1.7-1.1.8-1.1 1.7-1.1Z',
  }),
);

export const OsWindows = fillIcon(
  'OsWindows',
  createElement('path', { key: 'a', d: 'M3 5.6 10.6 4.5v7.1H3Z' }),
  createElement('path', { key: 'b', d: 'M11.8 4.3 21 3v8.6h-9.2Z' }),
  createElement('path', { key: 'c', d: 'M3 12.8h7.6v7.1L3 18.8Z' }),
  createElement('path', { key: 'd', d: 'M11.8 12.8H21V21l-9.2-1.3Z' }),
);

export const OsMacos = fillIcon(
  'OsMacos',
  createElement('path', {
    key: 'body',
    d: 'M12 7.1c1.6-1.5 4.1-1.4 5.5.3 1.5 1.8 1.3 5.2-.6 7.9-1 1.5-2.3 2.7-3.4 2.7-.6 0-1-.2-1.5-.4-.5.2-.9.4-1.5.4-1.1 0-2.4-1.2-3.4-2.7-1.9-2.7-2.1-6.1-.6-7.9 1.4-1.7 3.9-1.8 5.5-.3Z',
  }),
  createElement('path', { key: 'leaf', d: 'M12.4 5.9c-.2-1.4.7-2.7 2-3.1.3 1.4-.6 2.8-2 3.1Z' }),
);
