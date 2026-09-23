/**
 * 아이콘 단일 출처 — 변형(채움/선) 선택은 **여기서만** 한다.
 *
 * 시안은 선 아이콘이라 기본은 `Outlined`. 채움 예외는 **두 갈래**다 (대응표 §7):
 *   ⓐ **지금 도는 것** — 되감기 재생/정지, 솔루션 실행/중지.
 *   ⓑ **맵 마커와 같은 도형이어야 하는 것** — 「가상 로봇」의 `Navigation`.
 *      맵이 로봇을 채워진 화살촉으로 그리므로(`FleetMap` 범례) 메뉴도 채운다.
 *      ⓐ 와 근거가 다르니 ⓐ 의 규칙으로 이걸 판단하면 안 된다.
 *
 * 같은 뜻에 이름이 둘이면 언젠가 갈리므로 개념당 이름은 하나다 —
 * 삭제는 `DeleteOutline`, 복사는 `ContentCopy`, 잠금은 `Lock`, 고정은 `PushPin`.
 *
 * 규칙 = `design/icon-map.md`.
 * `@mui/icons-material` 을 직접 임포트하는 파일이 생기면 그 순간 혼용이 돌아온다.
 */
import { createSvgIcon } from '@mui/material/utils';
import { createElement } from 'react';

export type { SvgIconComponent } from '@mui/icons-material';

export {
  // ── 채움 ⓐ 지금 도는 것 ────────────────────────────────────────────
  FastRewind as Rewind, // 되감기 글리프 (icon-map §3·§7 ⓐ — 채움)
  Pause,
  PlayArrow,
  Stop,

  // ── 채움 ⓑ 맵 마커와 같은 도형 ────────────────────────────────────
  Navigation,

  // ── 선 ───────────────────────────────────────────────────────────
  AccountCircleOutlined as AccountCircle,
  AddOutlined as Add,
  AdjustOutlined as Adjust,
  // 노드 정렬 여섯 중 넷 (icon-map §16 `align-*`) — 편집기 여러 노드 고르기의 「정렬」 행.
  // `distribute-*` 둘은 이 MUI 판에 없어 아래에서 인라인 SVG 로 든다(§18-a).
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
  CheckCircleOutlined as CheckCircle,
  ChevronLeftOutlined as ChevronLeft,
  ChevronRightOutlined as ChevronRight,
  CloseOutlined as Close,
  CompareOutlined as Compare,
  ContentCopyOutlined as ContentCopy,
  CropFreeOutlined as CropFree,
  DarkModeOutlined as DarkMode,
  DeleteOutlineOutlined as DeleteOutline,
  DnsOutlined as Dns, // 「소프트웨어에서 관리」 아이콘 버튼 (icon-map §10 `server`)
  DoDisturbOnOutlined as DoDisturbOn,
  DoneAllOutlined as DoneAll,
  EditOutlined,
  EditOutlined as Edit,
  ErrorOutlineOutlined as ErrorOutline,
  // 배경 편집기 스냅 토글 `snap`(icon-map §4-b) — §3 `grid`(카드 격자)와 다른 도형: 이쪽은 모눈이다.
  GridOnOutlined as GridOn,
  ExpandMoreOutlined as ExpandMore,
  FormatListBulletedOutlined as FormatListBulleted,
  GroupOutlined as Group,
  HistoryOutlined as History,
  HourglassEmptyOutlined as HourglassEmpty,
  InfoOutlined as Info,
  InputOutlined as Input,
  HelpOutlineOutlined as HelpOutline, // 페이지 안내 「?」 (icon-map §12 = §4 help)
  InsertDriveFileOutlined,
  Inventory2Outlined as Inventory2,
  LanguageOutlined as Language, // 앱바 언어 선택 (icon-map §2 `globe`)
  LayersOutlined as Layers,
  LightModeOutlined as LightMode,
  LinearScaleOutlined as LinearScale,
  LocalOfferOutlined as LocalOffer, // 소프트웨어 릴리즈 탭 · 드릴 (icon-map §10 `tag`)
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
  PentagonOutlined as Pentagon,
  // SW 개체 상태 표시(icon-map §19) — 선 글리프. §10 의 채움 `play` · `stop`(조작 버튼)과 다른 자리다.
  PlayCircleOutlineOutlined as PlayCircle,
  PowerOffOutlined as PowerOff,
  PublicOutlined as Public,
  PushPinOutlined as PushPin,
  RadioButtonUncheckedOutlined as RadioButtonUnchecked,
  RedoOutlined as Redo,
  RemoveOutlined as Remove,
  RepeatOutlined as Repeat,
  RestoreOutlined as Restore,
  RocketLaunchOutlined as RocketLaunch,
  ScheduleOutlined as Schedule,
  SearchOutlined as Search,
  SensorsOutlined as Sensors,
  SettingsOutlined as Settings,
  SmartToyOutlined as SmartToy,
  StopCircleOutlined as StopCircle,
  StraightenOutlined as Straighten,
  // 포트 방향 `dir-in` · `dir-out`(icon-map §4) — `dir-both` 는 `SwapHoriz` 를 쓴다.
  LoginOutlined as DirIn,
  LogoutOutlined as DirOut,
  SwapHorizOutlined as SwapHoriz,
  // 배경 편집기 선분 도구 `segment`(icon-map §4-b) — 끝점 둘 + 그 사이 선. 노드 링크의 `link` 와 가른다.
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

// icon-map §18-a — `distribute-h` · `distribute-v` 는 `HorizontalDistribute` · `VerticalDistribute`
// 기본형도 이 MUI 판(7.3.9)에 없다. 디자인 답대로 시안 `LayoutEditor` 의 path 를 그대로 든다
// (막대 둘 + 가운데 사각 · 선 2 · 둥근 끝). 뜻이 다른 글리프로 대신하지 않는다(#203).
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

// icon-map §10 — OS 셋은 브랜드 마크라 MUI 에 대응이 없다. 시안 `SwPackageMasterDetail` 의 채움 path 를 그대로 든다.
function fillIcon(name: string, ...shapes: ReturnType<typeof createElement>[]) {
  return createSvgIcon(createElement('g', { fill: 'currentColor' }, ...shapes), name);
}

export const OsLinux = fillIcon(
  'OsLinux',
  createElement('path', {
    key: 'body',
    d: 'M12 2.2c2.1 0 3.4 1.6 3.4 3.9 0 1.4.4 2.2 1.4 3.4 1.3 1.6 2 3.2 2 5 0 3.3-2.9 6.1-6.8 6.1S5.2 17.8 5.2 14.5c0-1.8.7-3.4 2-5 1-1.2 1.4-2 1.4-3.4 0-2.3 1.3-3.9 3.4-3.9Z',
  }),
  createElement('circle', { key: 'e1', cx: 10.3, cy: 7.4, r: 1.05, fill: '#fff' }),
  createElement('circle', { key: 'e2', cx: 13.7, cy: 7.4, r: 1.05, fill: '#fff' }),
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
