# 아이콘 대응표 — 시안(AppShell.dc.html) → @mui/icons-material

시안의 아이콘은 설치된 패키지가 아니라 `AppShell.dc.html`의 `iconEl(name, size)` 안에
직접 그린 SVG다(형태 기준 Lucide, 굵기 2px, viewBox 0 0 24 24).
구현은 아래 MUI 컴포넌트로 갈아 끼우면 된다. 기본은 **Outlined 변형**(시안이 선 아이콘) —
채움으로 명시된 두 개만 예외.

## 1. 사이드바 (19항목, 순서 = 시안 순서)

| 섹션 | 라벨 | 시안 icon | MUI |
| --- | --- | --- | --- |
| 운영 | 관제 | `monitor` | `MonitorOutlined` |
| 운영 | 규칙 | `repeat` | `RepeatOutlined` |
| 운영 | 분석 | `chart` | `BarChartOutlined` |
| 솔루션 | 관리 | `list` | `FormatListBulletedOutlined` |
| 솔루션 | 비교 | `compare` | `CompareOutlined` |
| 솔루션 | 승격 | `verified` | `VerifiedUserOutlined` |
| 솔루션 | 배포 | `rocket` | `RocketLaunchOutlined` |
| 시뮬레이션 | 가상 오더 | `bolt` | `BoltOutlined` |
| 시뮬레이션 | 가상 로봇 | `near-me` | `NearMeOutlined` |
| 시뮬레이션 | 가상 환경 | `globe` | `PublicOutlined` |
| 기준정보 | 조직 | `org` | `ApartmentOutlined` |
| 기준정보 | 사용자 | `users` | `GroupOutlined` |
| 기준정보 | 배경 | `map` | `MapOutlined` |
| 기준정보 | 로봇 | `bot` | `SmartToyOutlined` |
| 기준정보 | 설비 | `wrench` | `BuildOutlined` |
| 기준정보 | 운반물 | `package` | `Inventory2Outlined` |
| 기준정보 | 작업지시서 | `assignment` | `AssignmentOutlined` |
| 기준정보 | 작업양식 | `bookmarks` | `BookmarksOutlined` |
| 기준정보 | 소프트웨어 | `layers` | `LayersOutlined` |

「가상 로봇」이 `NearMe`인 이유 — 관제 맵에서 로봇 개체를 그리는 화살촉과 같은 형태라
맵과 메뉴가 같은 기호를 공유한다. 기준정보 「로봇」(`SmartToy`, 원장)과 실루엣도 갈린다.

## 2. 셸 · 헤더 · 툴바

| 시안 icon | 쓰이는 곳 | MUI |
| --- | --- | --- |
| `sidebar-toggle` | 메뉴 접기/펼치기 | `ViewSidebarOutlined` |
| `arrow-left` / `arrow-right` | 뒤로/앞으로 | `ArrowBackOutlined` / `ArrowForwardOutlined` |
| `sun` / `moon` | 테마 전환 | `LightModeOutlined` / `DarkModeOutlined` |
| `bell` | 알림 | `NotificationsNoneOutlined` |
| `globe` | 언어 | `LanguageOutlined` |
| `chevron-down` / `chevron-right` / `chevron-left` | 셀렉트·브레드크럼 | `ExpandMore` / `ChevronRight` / `ChevronLeft` |
| `plus` / `minus` | 맵 확대·축소 | `Add` / `Remove` |
| `maximize` | 화면 맞춤 | `CropFreeOutlined` |
| `eye` | 표시 옵션 | `VisibilityOutlined` |
| `search` | 검색 | `SearchOutlined` |
| `dots` | 더 보기 | `MoreHorizOutlined` |
| `x` / `x-circle` | 닫기 / 취소 | `CloseOutlined` / `CancelOutlined` |
| `check` | 확인·완료 | `CheckOutlined` |
| `trash` | 삭제 | `DeleteOutlineOutlined` |

## 3. 관제 · 되감기 · 상태

| 시안 icon | 쓰이는 곳 | MUI |
| --- | --- | --- |
| `play` / `pause` | 되감기 재생·정지 | `PlayArrow` (채움) / `Pause` (채움) |
| `rewind` | 되감기 | `FastRewind` (채움) |
| `live` | 실시간 표시 | `SensorsOutlined` |
| `history` | 되감기 진입 | `HistoryOutlined` |
| `battery` | 최저 배터리 KPI | `BatteryStdOutlined` |
| `wifi` / `wifi-off` | 연결 상태 | `WifiOutlined` / `WifiOffOutlined` |
| `alert-triangle` | 경고 알람 | `WarningAmberOutlined` |
| `info` | 정보 알람 | `InfoOutlined` |
| `bolt` | 충전소 | `BoltOutlined` |
| `door` | 도어 | `SensorDoorOutlined` |
| `elevator` | 엘리베이터 | `ElevatorOutlined` |
| `route` | 라우트 그래프 | `RouteOutlined` |
| `grid` | 존·레이아웃 | `GridViewOutlined` |
| (default) | 미지정 | `CircleOutlined` |

## 4. 주의

- 채움/선 혼용 금지 — 위 표에서 채움으로 적힌 것(`PlayArrow`, `Pause`, `FastRewind`)만 채움.
  나머지는 Outlined로 통일해야 사이드바 결이 유지된다.
- 크기는 사이드바 18px, 맵 배지 13px, 헤더 16~18px. MUI 기본 `fontSize="small"`(20px)은
  사이드바에서 약간 크므로 `sx={{ fontSize: 18 }}`로 맞춘다.
- 다른 시안 파일(`LayoutEditorFrame`, `OrderSimulation`, `BackgroundImportWizard` 등)은
  각자 로컬 `icon()` 헬퍼를 갖고 있고, 이름 규칙은 위와 같다. 표에 없는 이름이 나오면
  같은 형태를 Lucide에서 찾아 대응 MUI를 고르면 된다.
