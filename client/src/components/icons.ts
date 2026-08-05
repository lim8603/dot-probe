/**
 * 아이콘 단일 출처 — 변형(채움/선) 선택은 **여기서만** 한다.
 *
 * 시안은 선 아이콘이라 기본은 `Outlined`. 채움은 **실행을 시작·정지시키는
 * 컨트롤**뿐이다 — 대응표 §4 가 되감기 바에 대해 정한 예외를 솔루션 실행/중지
 * 버튼까지 같은 근거로 넓혔다(채움이 "지금 도는 것"을 진다).
 *
 * 같은 뜻에 이름이 둘이면 언젠가 갈리므로 개념당 이름은 하나다 —
 * 삭제는 `DeleteOutline`, 복사는 `ContentCopy`, 잠금은 `Lock`, 고정은 `PushPin`.
 *
 * 규칙 = `.cowork/03_design_artifacts/icon-map.md`.
 * `@mui/icons-material` 을 직접 임포트하는 파일이 생기면 그 순간 혼용이 돌아온다.
 */
export type { SvgIconComponent } from '@mui/icons-material';

export {
  // ── 채움 — 실행을 시작·정지시키는 컨트롤만 (대응표 §4 예외) ───────
  Pause,
  PlayArrow,
  Stop,

  // ── 선 ───────────────────────────────────────────────────────────
  AccountCircleOutlined as AccountCircle,
  AddOutlined as Add,
  AdjustOutlined as Adjust,
  AltRouteOutlined as AltRoute,
  AnalyticsOutlined as Analytics,
  AppsOutlined as Apps,
  ArrowBackOutlined as ArrowBack,
  ArrowDownwardOutlined as ArrowDownward,
  ArrowForwardOutlined as ArrowForward,
  ArrowUpwardOutlined as ArrowUpward,
  AttachFileOutlined as AttachFile,
  BadgeOutlined as Badge,
  BatteryStdOutlined as BatteryStd,
  BoltOutlined as Bolt,
  CancelOutlined as Cancel,
  CheckCircleOutlined as CheckCircle,
  ChevronLeftOutlined as ChevronLeft,
  ChevronRightOutlined as ChevronRight,
  CloseOutlined as Close,
  CompareArrowsOutlined as CompareArrows,
  ContentCopyOutlined as ContentCopy,
  CorporateFareOutlined as CorporateFare,
  CropFreeOutlined as CropFree,
  DarkModeOutlined as DarkMode,
  DeleteOutlineOutlined as DeleteOutline,
  DescriptionOutlined as Description,
  DoDisturbOnOutlined as DoDisturbOn,
  DoneAllOutlined as DoneAll,
  EditOutlined,
  EditOutlined as Edit,
  ErrorOutlineOutlined as ErrorOutline,
  ExpandMoreOutlined as ExpandMore,
  HistoryOutlined as History,
  HourglassEmptyOutlined as HourglassEmpty,
  HubOutlined as Hub,
  InfoOutlined as Info,
  InputOutlined as Input,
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
  MoreHorizOutlined as MoreHoriz,
  MyLocationOutlined as MyLocation,
  NearMeOutlined as NearMe,
  NotificationsActiveOutlined as NotificationsActive,
  NotificationsNoneOutlined as NotificationsNone,
  OpenInNewOutlined as OpenInNew,
  PentagonOutlined as Pentagon,
  PrecisionManufacturingOutlined as PrecisionManufacturing,
  PublicOutlined as Public,
  PublishOutlined as Publish,
  PushPinOutlined as PushPin,
  RadioButtonUncheckedOutlined as RadioButtonUnchecked,
  RedoOutlined as Redo,
  RemoveOutlined as Remove,
  RestoreOutlined as Restore,
  RocketLaunchOutlined as RocketLaunch,
  RuleOutlined as Rule,
  ScheduleOutlined as Schedule,
  SchemaOutlined as Schema,
  SensorsOutlined as Sensors,
  SettingsOutlined as Settings,
  SmartToyOutlined as SmartToy,
  StraightenOutlined as Straighten,
  SwapHorizOutlined as SwapHoriz,
  UndoOutlined as Undo,
  UploadFileOutlined as UploadFile,
  ViewSidebarOutlined as ViewSidebar,
  VisibilityOffOutlined as VisibilityOff,
  VisibilityOutlined as Visibility,
  WarningAmberOutlined as WarningAmber,
  WarningOutlined as Warning,
  WifiOffOutlined as WifiOff,
  WifiOutlined as Wifi,
} from '@mui/icons-material';
