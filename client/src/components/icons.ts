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
  // 노드 정렬 여섯 (icon-map §16 `align-*` · `distribute-*`) — 편집기 여러 노드 고르기의 「정렬」 행.
  // §16 이 적은 `HorizontalDistributeOutlined` · `VerticalDistributeOutlined` 는 이 MUI 판에 없다 —
  // 세 기둥 · 세 줄 글리프로 대신하고 표 정정은 디자인 창구에 청한다(#202).
  AlignHorizontalLeftOutlined as AlignLeft,
  AlignHorizontalRightOutlined as AlignRight,
  AlignVerticalTopOutlined as AlignTop,
  AlignVerticalBottomOutlined as AlignBottom,
  ViewColumnOutlined as DistributeH,
  ViewStreamOutlined as DistributeV,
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
  LayersOutlined as Layers,
  LightModeOutlined as LightMode,
  LinearScaleOutlined as LinearScale,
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
  PublicOutlined as Public,
  PushPinOutlined as PushPin,
  RadioButtonUncheckedOutlined as RadioButtonUnchecked,
  RedoOutlined as Redo,
  RemoveOutlined as Remove,
  RepeatOutlined as Repeat,
  RestoreOutlined as Restore,
  RocketLaunchOutlined as RocketLaunch,
  ScheduleOutlined as Schedule,
  SensorsOutlined as Sensors,
  SettingsOutlined as Settings,
  SmartToyOutlined as SmartToy,
  StraightenOutlined as Straighten,
  // 포트 방향 `dir-in` · `dir-out`(icon-map §4) — `dir-both` 는 `SwapHoriz` 를 쓴다.
  LoginOutlined as DirIn,
  LogoutOutlined as DirOut,
  SwapHorizOutlined as SwapHoriz,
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
