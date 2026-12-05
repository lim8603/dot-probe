# 아이콘 대응표 — 시안(AppShell.dc.html 등) → @mui/icons-material

시안의 아이콘은 설치된 패키지가 아니라 각 dc.html의 `icon(name, size)` 안에 직접 그린
SVG다(형태 기준 Lucide, 굵기 2px, viewBox 0 0 24 24). 구현은 아래 MUI 컴포넌트로 갈아
끼우면 된다. 기본은 **Outlined 변형**(시안이 선 아이콘) — §7에 정리한 채움 예외만 다르다.

## 1. 사이드바 (19항목, 순서 = 시안 순서)

| 섹션 | 라벨 | 시안 icon | MUI |
| --- | --- | --- | --- |
| 운영 | 관제 | `monitor` | `MonitorOutlined` |
| 운영 | 규칙 | `repeat` | `RepeatOutlined` |
| 운영 | 분석 | `chart` | `BarChartOutlined` |
| 솔루션 | 관리 | `list` | `FormatListBulletedOutlined` |
| 솔루션 | 비교 | `compare` | `CompareOutlined` |
| ~~솔루션~~ | ~~승격~~ | ~~`verified`~~ | **메뉴 항목 제거(2026-09-15 #201 · ADR-071)** — 승격의 입구는 솔루션 상세 「승격 게이트」 탭 하나다. 글리프 `VerifiedUserOutlined` 는 배럴에서 쓰는 자리가 없어진다 |
| 솔루션 | 배포 | `rocket` | `RocketLaunchOutlined` |
| 시뮬레이션 | 가상 주문 | `bolt` | `BoltOutlined` |
| 시뮬레이션 | 가상 로봇 | `navigation` | `Navigation` (채움) |
| 시뮬레이션 | 가상 환경 | `globe` | `PublicOutlined` |
| 기준정보 | 조직 | `org` | `ApartmentOutlined` |
| 기준정보 | 사용자 | `users` | `GroupOutlined` |
| 기준정보 | 배경 | `map` | `MapOutlined` |
| 기준정보 | 로봇 | `bot` | `SmartToyOutlined` |
| 기준정보 | 설비 | `wrench` | `BuildOutlined` |
| 기준정보 | 규약 | `protocol` | `FactCheckOutlined` |
| 기준정보 | 운반물 | `package` | `Inventory2Outlined` |
| 기준정보 | 운반물 태그 | `label` | `LabelOutlined` |
| 기준정보 | 작업지시서 | `assignment` | `AssignmentOutlined` |
| 기준정보 | 작업양식 | `bookmarks` | `BookmarksOutlined` |
| 기준정보 | 소프트웨어 | `layers` | `LayersOutlined` |
| 시스템 | 설정 | `settings` | `SettingsOutlined` |

「가상 로봇」은 `Navigation`(채움) — 예전엔 `NearMe`라 적었지만 실제 시안 두 곳의 SVG
경로를 대조하니 다른 도형이었다(§4 `cursor` 행 참고). 맵의 헤딩 화살촉과 진짜로 같은
도형을 쓰도록 `AppShell.dc.html`의 케이스 이름 자체를 `near-me` → `navigation`으로 바꾸고
맵 `navArrow`와 동일 path로 교체했다. 기준정보 「로봇」(`SmartToy`, 원장)과는 실루엣이 갈린다.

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
| `search` | 검색 · 노드 번호 점프(⌘K) 진입 버튼 + 오버레이 입력줄 | `SearchOutlined` |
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

## 4. 레이아웃 편집기 (`LayoutEditorFrame.dc.html`, `LayoutEditorPanel.dc.html`)

이 두 파일은 각자 로컬 `icon(name, size)`를 갖고 있고, 이름 규칙은 서로 독립적이다
(같은 개념에 다른 로컬 이름을 쓰는 경우가 있으니 아래 표의 MUI 열을 기준으로 통일할 것).

| 시안 icon | 파일 | 쓰이는 곳 | MUI |
| --- | --- | --- | --- |
| `pin` | 공통 | 배경 버전 핀 배지 | `PushPinOutlined` |
| `lock` | 공통 | RBAC 읽기전용/잠김 표시 | `LockOutlined` |
| `cursor` | Frame | 도구렉 · 선택(V) | `NearMeOutlined` — 사이드바 `navigation`과 같은 계열(화살촉형 커서)이지만 도형은 다름 |
| `zone` (Frame: 깃발 모양 / Panel: 사각형) | 공통 | 도구렉·팔레트 · 존 그리기(Z) | `PentagonOutlined` — 두 파일이 서로 다른 도형을 쓴다, MUI 한 종류로 통일 권장 |
| `trash` | Frame | 도구렉 · 삭제(Del) / 존 삭제 버튼 | `DeleteOutlineOutlined` (§2와 동일, 재사용) |
| `node` | Frame/Panel | 도구렉·팔레트 · 노드(N, 후속 제공) | `AdjustOutlined` |
| `link` | Frame/Panel | 도구렉·팔레트 · 링크(L, 후속 제공) | `LinearScaleOutlined` |
| `anchor` | Frame | 도구렉 · 앵커(A, 후속 제공) | `AnchorOutlined` |
| `equipment` | Frame/Panel | 도구렉·팔레트 · 설비(E) · **포트 소유 설비 칸 · 맵 설비 마커** | `MemoryOutlined` |
| `coordinate` | Frame/Panel | 도구렉 · 좌표계(C, 후속 제공) · **포트 「맵에서 집기」 버튼** | `MyLocationOutlined` |
| `measure` | Frame | 도구렉 · 측정(M, 후속 제공) | `StraightenOutlined` |
| `eye` / `eye-off` | Frame | 레이어 패널 표시/숨김 토글 | `VisibilityOutlined` / `VisibilityOffOutlined` (§2와 동일 짝) |
| `undo` / `redo` | Frame | 헤더 실행취소/다시실행 버튼 | `UndoOutlined` / `RedoOutlined` |
| `alert` | Frame/Panel | 충돌 배너 · 배경 업데이트 경고 다이얼로그 | `WarningAmberOutlined` (§3 `alert-triangle`와 같은 개념, 이름만 다름) |
| `layers` | Frame | 빈 속성 패널 플레이스홀더 · **레이어 레일 「배경 레이어」**(도면 · 벽·구조물을 한 아이콘으로) | `LayersOutlined` (사이드바 소프트웨어 항목과 동일) |
| `help` | Frame | **플로팅 도구바 맨 아래 단축키 설명 버튼** | `HelpOutlineOutlined` |
| `chevron-down` | Panel | 배경 핀 셀렉터 | `ExpandMore` (§2와 동일) |
| `refresh` | Panel | 배경 업데이트 가능 배지 | `RefreshOutlined` |
| `map` | Panel | 맵 핀 셀렉터 | `MapOutlined` (§1과 동일) |
| `x` | Panel | 다이얼로그 닫기 | `CloseOutlined` (§2와 동일) |
| `port` (팔레트 항목) | Panel | 포트 팔레트 아이콘 | `InputOutlined` |
| `dock` (포트 종류) | Panel | 도킹 포인트 마커 | `WorkOutlined` — 정확히 맞는 MUI 아이콘이 없어 근사치, 디자인 검토 권장 |
| `charge` (포트 종류) | Panel | 충전 포인트 마커 | `BoltOutlined` (§3과 동일) |
| `pick` (포트 종류) | Panel | 픽 포인트 마커 | `ArrowForwardOutlined` (§2 `arrow-right`와 동일) |
| `dir-in` (포트 방향) | Panel | 방향 세그먼트 「입고」 · 설비 판 셀 앞 글리프 | `LoginOutlined` |
| `dir-out` (포트 방향) | Panel | 방향 세그먼트 「출고」 · 설비 판 셀 앞 글리프 | `LogoutOutlined` — **틀에 든 화살표를 좌향으로 뒤집는다**(`dir-in`과 같은 우측 틀 + 반대 화살표). MUI 기본형은 틀이 좌측이라 `dir-in`과 짝이 안 맞는다 |
| `dir-both` (포트 방향) | Panel | 방향 세그먼트 「양방향」(기본) · 맵 포트 마커 방향 배지 | `SwapHorizOutlined` |

| `lock` / `lock-open` | Frame | **툴바 이동 잠금 토글**(열 때 잠김 기본) | `LockOutlined` / `LockOpenOutlined` — **재사용**: `lock` 은 §4 배경 레이어 배지 · §5 승격 게이트와 같은 도형, `lock-open` 은 §12(2026-09-05)에서 올린 것을 그대로 쓴다. 새 이름 없음 |

**포트 방향 3종은 이 표가 정본이다 (2026-09-06 #188 C 확정).** 요청의 `->]` `<-]` 표기를
**`dir-in` · `dir-out` · `dir-both`** 로 받는다 — 이미 §4 에 있고 세그먼트·맵 배지가 같은 글리프를 쓴다.
새로 올릴 이름이 없다.

**이동 잠금은 아이콘 + 글자 둘 다 든다** — 버튼 라벨이 「이동 잠김」 / 「이동 가능」으로 상태를 말한다
(색만으로 뜻을 싣지 않는다 · §공통 규칙).

**방향 3종을 새로 올렸다 (2026-08-31 #179).** 「입고/출고」에 `arrow-right` 계열을 회전시켜
쓰지 않는다 — 화살표만으로는 *어느 쪽이 설비 안쪽인가*가 안 읽힌다. `Login`/`Logout` 은
**문(벽) + 화살**이라 기준면이 도형에 들어 있다. 양방향은 `SwapHoriz`(양쪽 화살촉).
**방향은 색이 아니라 도형으로 말한다**(§공통 규칙 WCAG) — 맵 마커의 방향 배지는 종류 색과
무관한 중립 배경에 글리프만 얹는다.

## 4-a. 솔루션 관리 (`SolutionListView.dc.html`) — 2026-09-05 마스터 1차 · 2026-09-06 #188 C 1페이지

> **1페이지가 된 뒤에도 그대로다.** 좌 목록 452 + 우 상세 카드가 한 화면이지만 아이콘 액션은 늘지 않았다 —
> 상세 머리의 「연동 참조표 내보내기」도 **글자만** 든다.

**아이콘 액션을 두지 않는다.** 행의 액션은 **텍스트 버튼 「복제」 하나**다 —
「상세 열기」는 솔루션명 링크와 같은 일이라 지웠고, 남은 하나는 이 표에 없는 아이콘이었다.
**글자가 짧고 뜻이 하나면 아이콘보다 글자가 싸다**(추론하지 않는다 · §공통 규칙).

## 4-b. 배경 에디터 (`BackgroundEditor.dc.html`) — 2026-09-05 #187 신설

| 시안 icon | 쓰이는 곳 | MUI |
| --- | --- | --- |
| `cursor` | 도구 열 · 선택(끝점 이동) | `NearMeOutlined` (§4와 동일) |
| **`segment`** | 도구 열 · **선분 그리기·삭제** | `TimelineOutlined` — **새로 올렸다.** 선분은 「끝점 두 개 + 그 사이 선」이라 도형에 끝점이 들어 있어야 한다. §4 `link`(`LinearScale`)는 끝점이 없는 눈금선이라 노드 사이 링크에 남긴다 |
| `layers` | 도구 열 · 레이어 패널 | `LayersOutlined` (§4와 동일) |
| `coordinate` | 도구 열 · **보정**(원점·스케일·회전) · 「맵에서 집기」 버튼 | `MyLocationOutlined` (§4와 동일 — 좌표계를 고치는 도구라는 뜻이 같다) |
| **`snap`** | 도구 열 · **스냅 토글**(격자·끝점) | `GridOnOutlined` — **새로 올렸다.** §3 `grid`(`GridView`)는 존·레이아웃의 카드 격자이고, 이쪽은 **모눈**이다. 도형이 다르므로 이름을 가른다 |
| `measure` | 스케일·회전의 「두 점 집기」 버튼 | `StraightenOutlined` (§4와 동일) |
| `undo` / `redo` | 헤더 되돌리기/다시 실행 | `UndoOutlined` / `RedoOutlined` (§4와 동일) |

**두 이름만 새로 올렸다** — `segment` · `snap`. 나머지 다섯은 레이아웃 편집기(§4)에서 그대로 가져왔다.
**레이어 5종(벽 · 구조물 · 도어 · 통로 경계 · 주석)에는 아이콘을 두지 않는다** — 캔버스에서 **선 패턴**으로
가르고 패널 행에 **패턴 이름이 글자로** 선다(색 단독 구분 금지 · §공통 규칙 WCAG). 표시/숨김도 글자 버튼이다.

## 5. 솔루션 상세 (`SolutionDetailFrame.dc.html`)

| 시안 icon | 쓰이는 곳 | MUI |
| --- | --- | --- |
| `pin` | 매니페스트 「배경」 행 | `PushPinOutlined` (§4와 동일) — **헤더의 배경 핀 줄은 걷었다**(2026-09-05 마스터 1차 · 매니페스트와 중복) |
| ~~`lock`~~ | ~~정책 탭 읽기전용 안내~~ | **제거(2026-09-05 마스터 1차)** — 안내 줄을 걷고 **카드 머리의 「읽기 전용」 글자 칩**이 그 자리를 든다 |
| `up` | ~~승격 버튼~~ | **글리프 제거(2026-09-05)** — 버튼이 글자만 든다(`승격`) |
| ~~`copy`~~ | ~~복사 버튼~~ | **제거(2026-09-05 마스터 1차)** — 관리 페이지 행의 「복제」와 중복이라 버튼 자체를 걷었다 |
| ~~`stop`~~ / ~~`rollback`~~ | ~~정지 · 재활성화 버튼~~ | **글리프 제거(2026-09-05)** — 버튼이 글자만 든다(`정지` · `재활성화`) |
| ~~`edit`~~ | ~~「레이아웃 편집」 버튼~~ | **글리프 제거(2026-09-05)** — 버튼이 글자만 든다 |
| (참고) `edit` 확정 근거 | 「레이아웃 편집」 버튼(Draft 한정 · #183) | `EditOutlined` — 구현의 임시 지정을 그대로 확정한다. 도면이라는 뜻은 버튼 라벨이 지므로 글리프는 일반 연필로 둔다(편집기 도구의 `Memory`·`MyLocation`과 섞이지 않는다) |
| ~~`chevronR`~~ | ~~매니페스트 링크 화살표~~ | **제거(2026-09-05)** — 링크가 글자만 든다(`버전 계보` · `규칙 보기`). 원래 `ChevronRight` (§2 `chevron-right`와 같은 개념, 이름만 다름) |

이 파일의 라이프사이클(Draft/Live/Retired) 배지, 규칙 타입/활성화 칩, 트리거 유형, 탭은
시안에서 **텍스트+색상으로만** 표현되고 아이콘이 없다. 미니멀리즘 원칙상 텍스트/색상
배지로 충분한 곳엔 아이콘 추가를 권하지 않는다 — **이 방침은 유효하다.**

~~`Schedule` / `SwapHoriz` / `AttachFile` / `HourglassEmpty` / `DoDisturbOn` / `AltRoute` /
`ListAlt` / `DoneAll` 은 이 시안의 어느 요소에도 대응되지 않는다~~ **정정(2026-08-05)** —
그 8종은 이 파일이 아니라 **다른 네 시안**에 있다. §9 참조.

> **구현측 회신 (#138)** — 그 8종은 `SolutionDetailFrame` 이 아니라 **다른 네 시안**에
> 있다. 위치는 아래와 같다(§9 로 확장 요청):
>
> | 아이콘 | 구현 위치 | 대응 시안 |
> | --- | --- | --- |
> | `Schedule` · `SwapHoriz` | `PromotionGateDialog.tsx` — 승격 게이트 판정 행(대기 / 교체) | `PromotionGateDialog.dc.html` |
> | `AttachFile` | `InstructionStepEditor.tsx` — 작업지시 스텝의 첨부 | `InstructionStepEditor.dc.html` |
> | `HourglassEmpty` · `DoDisturbOn` | `OrderSimulationView.tsx` — 발행 저널 행 상태(in-flight / 철회) | `OrderSimulation.dc.html` |
> | `AltRoute` · `ListAlt` · `DoneAll` | `OperationsPanel.tsx` — 관제 운영 현황 탭(임무 / 주문 / 모두 읽음) | `AppShell.dc.html` 내부 |

## 6. OrderSimulation 파일 정리

`OrderSimulation v1.dc.html`, `OrderSimulation v2.dc.html`는 `OrderSimulation.dc.html`에
이미 통합된 이전 반복이라 삭제했다. `OrderSimulation.dc.html`(접미사 없는 이름)이 최종본.

## 7. 채움 규칙

채움 대상은 **두 갈래 근거**로 나뉜다. 하나로 묶어 재단하지 말 것.

- ⓐ *지금 진행 중인 단일 토글* — `PlayArrow`/`Pause`(되감기 재생·정지),
  `FastRewind`(되감기), `PlayArrow`/`Stop`(솔루션 실행·중지, §5)
- ⓑ *맵 마커와 시각적으로 동일해야 하는 것* — `Navigation`(가상 로봇, 헤딩 화살촉과
  동일 도형이 목적이지 '도는 중'이라서가 아님)

그 밖의 상태 표시(대기·완료 등 텍스트/칩 배지)는 채우지 말 것.

솔루션 상세의 실행/중지 확장은 ⓐ 와 같은 근거이므로 **승인** — 앞으로도 ⓐ 정의에 맞으면
예외에 포함된다.

> **반영 경위 (2026-08-05)** — 이 문구는 디자인이 `design-context.md` 답변에 적어 준
> 교체본이다. 답변에는 *"교체했다"* 고 되어 있었으나 **이 파일에는 반영되지 않아 구현이
> 옮겨 적었다.** 결정은 대화가 아니라 산출물에 있어야 한다.

## 8. 기타

- 크기는 사이드바 18px, 맵 배지 13px, 헤더 16~18px. MUI 기본 `fontSize="small"`(20px)은
  사이드바에서 약간 크므로 `sx={{ fontSize: 18 }}`로 맞춘다.
- 원본 캔버스(이 레포지토리의 각 dc.html)는 Lucide 형태를 그대로 유지한다 — Material로
  다시 그릴 가치가 없다고 본다. 구현은 어차피 이 표를 거쳐 MUI로 갈아끼우므로 시안이
  Lucide로 보이는 건 리뷰 편의상 문제가 아니다. 표에 없는 이름이 나오면 추론하지 말고
  이 문서를 먼저 확장해 달라 — 그때까지 다뤄지지 않은 다른 시안 파일(`BackgroundImportWizard`
  등)도 마찬가지.

## 9. §1~§5 가 아직 안 덮은 네 화면

§5 가 "대응 없음"으로 적었던 8종이 실제로 사는 곳이다.

**디자인 확정 (2026-08-05):** 구현이 고른 이름을 **전건 그대로 확정한다.** 넷 다 기본
규칙(§6 Outlined)을 지키고 있고, 글리프가 가리키는 뜻이 자리와 어긋나는 것이 없다
(`HourglassEmpty`=in-flight · `DoDisturbOn`=철회 · `AltRoute`=임무 · `ListAlt`=주문).
이 구간도 이제 표가 SSOT 다 — 바꿀 일이 생기면 여기를 먼저 고친다.

| 화면 (시안) | 구현 파일 | 아이콘 | 쓰이는 곳 |
| --- | --- | --- | --- |
| `PromotionGateDialog.dc.html` | `PromotionGateDialog.tsx` | `ScheduleOutlined` · `SwapHorizOutlined` · `CheckCircleOutlined` · `CancelOutlined` · `LockOpenOutlined` | 승격 게이트 판정 행(대기 / 교체 / 통과 / 불가 / 잠금해제) |
| `InstructionStepEditor.dc.html` | `InstructionStepEditor.tsx` | `AttachFileOutlined` · `AddOutlined` · `ArrowUpwardOutlined` · `ArrowDownwardOutlined` · `DeleteOutlineOutlined` | 작업지시 스텝 첨부 · 추가 · 순서 이동 · 삭제 |
| `OrderSimulation.dc.html` | `OrderSimulationView.tsx` | `HourglassEmptyOutlined` · `DoDisturbOnOutlined` · `EditOutlined` · `DeleteOutlineOutlined` | 발행 저널 행 상태(in-flight / 철회) · 예약 편집 |
| `AppShell.dc.html` (관제 운영 현황) | `OperationsPanel.tsx` | `AltRouteOutlined` · `ListAltOutlined` · `DoneAllOutlined` · `MoreHorizOutlined` · `ChevronLeftOutlined` / `ChevronRightOutlined` | 운영 현황 탭(임무 · 주문) · 모두 읽음 · 더 보기 · 패널 접기 |

**왜 이 넷은 아이콘을 쓰는가** — 미니멀리즘 방침(§5)에 동의하되, 위 넷은 **상태 배지
장식이 아니라 탭·행 식별자**다. 특히 운영 현황 탭은 좁은 패널에서 아이콘이 라벨 폭을
줄여 준다. 탭 넷 중 **아이콘이 붙는 것은 임무·주문 둘**이고 로봇·알람은 §1 의 사이드바
글리프(`SmartToy` · `NotificationsOutlined`)를 재사용한다 — 표에 둘만 적힌 이유다.

---

## 10. 소프트웨어 3층 · 원격 조작 (`SwPackageMasterDetail.dc.html`)

ADR-046 이 세운 세 층(패키지 · 릴리즈 · 인스턴스)과 #145 가 확정한 원격 조작이 쓰는
글리프다. **시안이 임의로 고른 것이 아니라 여기가 SSOT** — 구현은 이 이름으로 배럴에
넣는다.

| 시안 icon | 쓰이는 곳 | MUI |
| --- | --- | --- |
| `layers` | ① 패키지(계열) 탭 · 빈 상태 | `LayersOutlined` |
| `tag` | ② 릴리즈(버전) 탭 · 빈 상태 · 드릴 버튼 | `LocalOfferOutlined` |
| `server` | ③ 인스턴스(설치본) 탭 · 빈 상태 · 드릴 버튼 | `DnsOutlined` |
| `search` | 호스트 검색(브로드캐스트 발견) · 인스턴스 목록 검색 | `SearchOutlined` |
| `download` | 패키지 설치 (agent 인스턴스에서만) | `DownloadOutlined` |
| `play` | 기동 | `PlayArrowOutlined` — **채움 예외**(§7 ⓐ) |
| `stop` | 정지 | `StopOutlined` — **채움 예외**(§7 ⓐ) |
| `kill` | **강제 종료** (무응답일 때만 열린다) | `PowerSettingsNewOutlined` |
| `refresh` | **상태 확인** (「알 수 없음」에서 강조, 「연결 끊김」에서도 열어 둔다) | `RefreshOutlined` |
| `update` | 업데이트 | `SystemUpdateAltOutlined` |
| `trash` | 설치본 제거 (§2 와 동일 글리프) | `DeleteOutlineOutlined` |
| `chevron` | 셀렉트 화살표 | `ExpandMoreOutlined` |

**OS 아이콘 3종은 이 표에 넣지 않는다** — Linux · Windows · macOS 는 브랜드 마크라
MUI 에 대응이 없고, 시안이 인라인 SVG 로 직접 그린다. 구현도 같은 path 를 쓴다.

⚠ **`play`·`stop` 이 채움인 근거는 §7 ⓐ 가 아니라 「재생 컨트롤 관용구」다** —
미디어 컨트롤은 선으로 그리면 무엇인지 안 읽힌다. §7 에 세 번째 갈래를 만들지 말고
이 두 개는 여기 예외로 남긴다(늘어나면 그때 §7 을 넓힌다).

⚠ **`kill` 은 `stop` 과 다른 글리프여야 한다.** 둘이 닮으면 *"거부권을 존중하는 정지"*
와 *"질의를 건너뛰는 종료"* 가 같은 것으로 읽힌다 — 전원 기호를 쓰는 이유다.

**아직 화면이 없어 등재만 하는 것** — 대상 기계(로봇/설비 결속) 칸은 **글리프 없이 글자로**
쓴다(시리얼·설비 이름 자체가 식별자라 아이콘이 정보를 더하지 않는다).

⚠ **정정(2026-09-05 #188 A)** — 로봇/설비 상세의 「소프트웨어에서 관리」는 **텍스트 링크가 아니라
아이콘 버튼**이 됐다(Master 2차 요청). 인스턴스 행에 글자 버튼을 두면 액션 열이 넘초
시리얼 칸이 잘렸다. 글리프는 §12 `server` 재사용 — **가는 곳이 설치본(인스턴스) 탭이니
도착지의 이름을 그대로 쓴다.**

---

## 11. 규약 (`ProtocolMasterDetail.dc.html`, #183)

「규약」 사이드바 메뉴에 답한 아이콘 — 문서 + 체크(`FactCheckOutlined`). 작업지시서의
`assignment`(클립보드, `AssignmentOutlined`)와 실루엣이 갈리도록 골랐다(같은 "문서류"라도
작업지시서는 목록, 규약은 승인된 합의 문서라는 뜻차).

| 시안 icon | 쓰이는 곳 | MUI |
| --- | --- | --- |
| `protocol` | 사이드바 「규약」(§1에도 등재) | `FactCheckOutlined` |

---

---

## 12. 기준정보 10장 정합 (2026-09-05 #188 A)

| 시안 icon | 쓰이는 곳 | MUI |
| --- | --- | --- |
| `help` | **페이지 안내 「?」** — 열 장 머리의 같은 자리(제목 오른쪽) · 우측 드로어를 연다 | `HelpOutlineOutlined` — §4 편집기 단축키 버튼과 **같은 이름 · 같은 글리프**(「도움 본밎」 뜻이 하나다) |
| `server` | 로봇 · 설비 인스턴스의 **「소프트웨어에서 관리」 아이콘 버튼** | `DnsOutlined` (§10 인스턴스 탭과 동일) |
| `lock` / **`lock-open`** | 사용자 **계정 잠금 / 잠금 해제** 토글 버튼 | `LockOutlined` / `LockOpenOutlined` — **`lock-open` 을 새로 올렸다.** 잠금은 닫힌 상태와 열린 상태가 같이 있는 토글이라 도형이 둘이어야 한다(§9 사용과 같은 글리프) |

**새 이름은 `lock-open` 하나뿐이다.** 「페이지 안내」는 §4 `help` 를, 「소프트웨어에서 관리」는
§10 `server` 를 그대로 가져왔다 — **뜻이 같으면 이름을 늘리지 않는다.**

**포트 방향 3종(`dir-in` · `dir-out` · `dir-both`)은 이미 §4 에 있다** — 이번에 새로 올릴 것은 없다.

**「페이지 안내」의 점**은 아이콘이 아니라 7px 원이다 — 아직 보지 않은 공지가 있는 페이지에만 붙는다
(소프트웨어). 점은 색만으로 말하는 표지라 드로어를 열면 그 공지가 맨 위 절로 서서 글자로 다시 말한다.

**아이콘을 두지 않은 것** — 「원본 = 파일 / 빈 배경」 · 「팩 파일 임포트 / 빈 초안」 · 「JSON 임포트 / 빈
골격」 세그먼트, 셀 배열(적재 자리 · 포트 배열) 격자 미리보기, 참조 솔루션 표의 상태 칩은 **글자로만**
말한다. 로봇 인스턴스의 「배치 솔루션」도 글자 링크다(§4-a 와 같은 생겁 — 짧고 뜻이 하나면 글자가 싸다).

---

## 13. 셀 · 포트 사용 여부 + 설정 페이지 (2026-09-06 #190)

**새 이름 없음.** 이번 판에서 아이콘이 늘지 않았고, **두 이름이 자리에서 빠졌다.**

| 자리 | 무엇이 바뀌었나 |
| --- | --- |
| §4 편집기 포트 절 | ~~`plus`(포트 추가)~~ · ~~`trash`(선택 포트 제거)~~ **제거** — 배치는 포트를 더하거나 지우지 않는다(ADR-066 Amd 1). 그 자리는 **행마다 스위치 + 글자**(「사용」 / 「사용 안 함」)가 든다. `trash` 는 §4 존 삭제 · 도구렉에 그대로 남는다 |
| §4 편집기 포트 절(격자 설비) | ~~「＋단 · －단 · ＋열 · －열」 글자 버튼~~ **제거** — 배열 크기는 타입(기준정보)이 소유한다 |
| 기준정보 셀 배열 조각 | 가감은 **「－」 / 「＋」 글자 버튼**(행 · 열 · 단) — 아이콘을 두지 않는다. 뜻이 부호 하나다 |
| 비활성 셀 · 포트 | 아이콘이 아니라 **도형 + 글자** — 격자는 빗금 + 점선 테두리 + 취소선 키, 표는 흐림 + 「사용 안 함」, 편집기 매트릭스는 빗금 + 「✕」. 색만으로 말하지 않는다(WCAG) |
| `SettingsView`(신설) | 새 아이콘 없음 — 페이지 안내 `help`(§12) · 읽기 전용 배너 `lock`(§10) · 드로어 닫기 `close`(§2 `x`) 재사용. 내비 「설정」 행은 §1 `settings` 그대로 |

---

## 14. 포트 = 설비 개체 소유 + 객체 `enabled` · 관제 오버라이드 (2026-09-08 #194)

**새 이름 없음.** 사용 여부는 이번 판도 **도형 + 글자**로만 말하고, 늘어난 자리는 전부 기존 조각을 다시 쓴다.

| 자리 | 무엇이 섰나 |
| --- | --- |
| 개체 포트 절(`EquipMasterDetail` 신설) | 「＋ 포트」 = 글자 부호 + 글자 · 행 삭제 = **글자 「삭제」** · 사용 = 스위치 + 글자. 아이콘을 두지 않는다(§13 셀 배열과 같은 생김) |
| 편집기 포트 표(`LayoutEditor`) | §13 에서 넣은 **행마다 스위치를 걷었다** — 편집기는 읽기다. 그 자리는 글자 「사용 안 함」 + 빗금 + 점선 테두리 + 취소선 키 + **개체 화면 링크(글자)** |
| 편집기 매트릭스 「✕」 | **표시는 남긴다** — 꺼진 셀을 못 읽으면 배치를 판단할 수 없다. **눌러서 끄는 조작만** 개체 화면으로 갔다 |
| 네 객체 「사용」 스위치(존 · 노드 · 링크 · 설비) | 스위치 + 값 글자(「사용 중」 / 「사용 안 함」) · 라벨은 **「사용」**(#195 D11 — 화면 낱말은 하나다) · 「설계값」은 툴팁에만 남는다(관제의 임시 꺼짐과 가르는 말) |
| 맵의 꺼진 객체(편집기 · 관제 공용 어휘) | 존 = 점선 테두리 + 라벨 취소선 · 링크 = 점선 · 노드 = 점선 테두리 + 라벨 「✕」 · 설비 = 빗금 + 점선 + 이름 취소선 + 태그 「사용 안 함」. 새 아이콘 없다 |
| 관제 객체 · 로봇 팝업 「사용」 | 스위치 + 글자 · 로봇은 칩 둘이 나란하다 — **정비 태그(로봇 보고 · 읽기)** 와 **「비가용」 칩(사람 결정 · 쓰기 · 점선 테두리)** |
| 관제 「지금 꺼진 것」 | 맵 좌하단 **점선 배지 → 팝오버 목록** · 아이콘 없이 수와 글자로 말한다(비었으면 실선 배지 「설계값 그대로」) |

**`disabled` 라는 낱말은 쓰지 않는다** — 계약은 `enabled` 하나이고, 화면의 한국어는 「사용」 / 「사용 안 함」이다.

---

## 15. 개체 행 액션 「교체」 = 아이콘 (2026-09-12, 마스터 지시)

**새 이름 하나 — `swap`.** #195 A 판에서 「모델 교체」 · 「타입 교체」를 **글자 버튼**으로 낸 것을 되돌린다.
행 오른쪽 액션이 아이콘 세 개(소프트웨어 · 편집 · 삭제) 사이에 글자 버튼 하나만 섞여 줄이 흔들렸다 — **한 벌로 맞춘다.**

| 이름 | 쓰이는 곳 | 구현 글리프 |
| --- | --- | --- |
| `swap` | `RobotMasterDetail` 개체 행 「모델 교체」 · `PayloadMasterDetail` 개체 행 「타입 교체」 · 설비 개체 「타입 교체」(같은 자리를 쓰면) | `SwapHorizOutlined` — **재사용**(§4 포트 방향 `dir-both` · `PromotionGateDialog` 「교체」 판정 행이 이미 쓴다) |
| `edit` | `LayoutEditor` 설비 카드 **규약 콤보 옆 「타임아웃 편집」**(30×30 · 툴팁이 뜻을 든다) | `EditOutlined` — **재사용**(솔루션 헤더 「레이아웃 편집」이 이미 쓴다) |

**뜻은 툴팁 글자가 든다** — 「모델 교체 — 이 개체가 가리키는 모델을 바꿉니다 · 배치 · 시리얼은 그대로입니다」
(운반물은 「타입 교체 — … 시리얼 · 이력은 그대로입니다」). 아이콘만으로 뜻을 싣지 않는다.
버튼 기하 = 행 액션 공통(28×28 · 테두리 1px · radius 4)이고 색만 강조색이다(파괴적이지 않다 — 삭제만 붉다).

---

## 16. 4차 마스터 수정 — 편집 카드 한 틀 · 정렬 (2026-09-14 #200)

**새 이름 여섯 — 노드 정렬.** 노드를 여럿 고르면 카드 머리 아래 「정렬」 행에 28×28 아이콘 버튼 여섯이 선다(질문 D 답).
그 밖의 자리는 전부 **기존 이름 재사용**이다.

| 이름 | 쓰이는 곳 | 구현 글리프 |
| --- | --- | --- |
| `align-left` · `align-right` | `LayoutEditor` 노드 여럿 고르기 · 정렬 행 | `AlignHorizontalLeftOutlined` · `AlignHorizontalRightOutlined` — 배럴에서 해석된다(#203 실측) |
| `align-top` · `align-bottom` | 같은 행 | `AlignVerticalTopOutlined` · `AlignVerticalBottomOutlined` — 같다 |
| `distribute-h` · `distribute-v` | 같은 행 | **인라인 SVG 둘**(막대 둘 + 가운데 사각 · 시안 `LayoutEditor` 의 path 그대로) — **닫힘 2026-09-16 #203.** `@mui/icons-material` 7.3.9 에 `HorizontalDistribute` · `VerticalDistribute` 가 **기본형 · Outlined 둘 다 없다**(구현 파일 실측). 뜻이 다른 글리프(`ViewColumn` · `ViewStream`)로 대신하지 않는다 — §18-a |

| 자리 | 무엇이 바뀌었나 |
| --- | --- |
| `LayoutEditor` 노드 · 링크 · 영역 · 설비 카드 머리 | **삭제 = `trash` 아이콘 버튼 28×28**(§2 재사용 · Del 키와 같은 동작). 영역에만 있던 「영역 삭제」 글자 버튼을 걷었다 |
| `LayoutEditor` 링크 카드 시작 · 도착 노드 | 콤보 옆 **「맵에서 집기」 = `coordinate`**(§4 재사용 · 28×28) |
| `LayoutEditor` 링크 | ~~통행 칩(양방향 · 단방향)~~ **제거** — 링크 하나 = 방향 하나(ADR-072). 맵에서는 **화살촉**이 방향을 든다(아이콘 아님 · SVG 도형) |
| `EquipMasterDetail` 개체 머리 액션 | ~~`swap` · `edit` · `server` 28×28 아이콘~~ → **회색 외곽선 글자 버튼 셋**(「타입 교체」 · 「편집」 · 「소프트웨어」 · 2026-09-23 #25 답 7ⓔ — 카드 머리 = 글자 버튼 · 아이콘은 행 안만) |
| `EquipMasterDetail` 타입 속성 「편집」 | `edit` 아이콘 28×28 (같은 벌) |
| 포트 행 목록 조각(세 자리 공통) | 행 앞에 `dir-in` / `dir-out` / `dir-both` 글리프(§4 재사용) — 편집기 · 설비 속성 · 타입 추가가 같은 행이다 |
| 콤보박스(모든 속성 패널) | 펼침 표시 `chevron` 을 **왼쪽**에, 글자를 오른쪽에(P5) — 글리프는 §10 `chevron` 그대로 |
| ~~`LayoutEditor` 「타임아웃 편집」 `edit` 30×30~~ | **제거** — 편집기는 타임아웃을 읽는다(M5). §15 `edit` 행의 편집기 자리는 비었다 |

---

## 17. 승격 메뉴 · 승격 다이얼로그 은퇴 (2026-09-15 #201 · ADR-071)

**새 이름 없음.** 지워진 자리만 적는다.

| 자리 | 무엇 |
| --- | --- |
| §1 사이드바 「솔루션 / 승격」 `verified` | **행 제거**(위 §1 표) — 메뉴 항목이 없어졌다. 다만 **이름은 표에 남는다** — `AppShell` 의 「접근 권한이 없습니다」 안내 아이콘이 `verified` 를 쓴다. 배럴에서 지우지 않는다 |
| `PromotionGateDialog.dc.html` — `schedule` · `swap` · `check` · `cancel` · `unlock` | **시안 은퇴** — 캔버스에서 파일을 치웠다. §6 · §9 의 대응표 행은 기록으로 남기고(구현 `PromotionGateDialog.tsx` 도 #198 에 걷혔다) 대응 시안 칸은 「은퇴」로 읽는다 |
| `PromoteView.dc.html` | **시안 은퇴** — 아이콘 액션이 없던 화면이라 표에서 지울 행이 없다 |
| 솔루션 상세 머리 「승격」 버튼 | **버튼 제거**(§5 에서 `up` 글리프는 2026-09-05 에 이미 걷혔다) — 남은 실행 줄은 「승격 게이트」 탭 안이고 글자 버튼뿐이다 |
| 기준정보 타입 · 모델 띠 머리 「삭제」 | **글자 버튼**(error 외곽선) — 아이콘 없음. 행 안의 삭제만 `trash` 다(§13 · §15 규칙 그대로) |

---

## 18. 5차 마스터 수정 — 행 액션 한 벌 (2026-09-16)

**새 이름 둘 — `copy` · `rollback`.** 둘 다 예전에 자리에서 빠졌던 이름이 **다시 선다**(§5 에서 걷은 `copy`, `rollback`).

| 이름 | 쓰이는 곳 | 구현 글리프 |
| --- | --- | --- |
| `copy` | `SolutionListView` 행 「복제」 아이콘 버튼 28×28 | `ContentCopyOutlined` — §5 에서 「관리 페이지 행의 복제와 중복」이라 상세에서 걷은 그 이름이, **그 행 자신**의 아이콘으로 돌아왔다 |
| `rollback` | `JobTemplateMasterDetail` · `ProtocolMasterDetail` 버전 탭 「이 버전으로 되돌리기」 28×28 | `RestoreOutlined` — 시계 + 반시계 화살. §3 `history`(`HistoryOutlined`, 관제 되감기 진입)와 **다른 도형**이다: 되감기는 보기이고 이것은 쓰기다 |

| 자리 | 무엇이 바뀌었나 |
| --- | --- |
| 기준정보 · 규약 · 소프트웨어 **목록 행 끝** | **삭제 = `trash` 아이콘 버튼 28×28**(§2 재사용) — `EquipMasterDetail`(타입) · `RobotMasterDetail`(모델) · `PayloadMasterDetail`(타입) · `ProtocolMasterDetail`(규약) · `SwPackageMasterDetail`(계열 · 릴리즈) · `OrgMasterDetail`(조직). **§17 이 「타입 · 모델 띠 머리 = 글자 버튼」이라 적은 줄은 이 판으로 교체된다** — 머리에는 「편집」만 선다 |
| 막힌 삭제 · 지울 수 없는 행 | 막히면 **색을 걷고 사유를 툴팁**이 든다(색 단독 금지). 시스템 제공 · 「전체」 행은 **자리만 비운다**(비활성 버튼을 두지 않는다) |
| 관제 「지금 꺼진 것」 | **되감기 줄의 알약 버튼 + 위로 올라오는 팝오버** — §14 의 「맵 좌하단 점선 배지」와 그 다음 판의 「KPI 띠 다섯째 칸 + `eye`」를 **둘 다 교체한다.** 아이콘 없이 **수와 글자**로 말한다(「비활성화 n건」 / 「설계값 그대로」) — `eye` 자리는 없어졌다 |
| `PayloadMasterDetail` 개체 「위치」 열 | 「실시간 위치」 링크(`monitor` 글리프) **제거** — 그 자리는 **값 + 라이브 점**(6px 원)이다. 아이콘 없음 |
| `SwPackageMasterDetail` 타입 정보 배너 | 「분류」 · 「지원 OS」 편집 = **칩 켜고 끄기**(글자 칩 · 아이콘 없음) |

### 18-a. 정렬 여섯의 글리프 — 닫힘 (2026-09-16 #203)

**도형은 바꾸지 않았다** — 「고르게 벌리기」는 *같은 간격의 막대 셋*이라야 읽힌다. 그 도형이 배럴에 없으므로 **그 둘만 인라인 SVG** 로 든다.

| 자리 | 값 |
| --- | --- |
| `align-left` · `align-right` · `align-top` · `align-bottom` | `Align*Outlined` 넷 — 해석된다(구현 실측 7.3.9) |
| `distribute-h` · `distribute-v` | **인라인 SVG 둘** — `HorizontalDistribute` · `VerticalDistribute` 는 기본형 · Outlined **둘 다 없다.** 시안 `LayoutEditor` 의 path(막대 둘 + 가운데 사각)를 구현이 그대로 쓴다 |
| `ViewColumnOutlined` · `ViewStreamOutlined` | **쓰지 않는다** — 「열 보기 / 줄 보기」는 레이아웃 보기 모드의 낱말이고, 한 줄에 선 이웃 넷과 도형 계열이 갈린다 |

**여섯이 Outlined 넷 + 인라인 둘로 섞이는 것은 받는다** — 인라인 둘을 같은 굵기(2px) · 같은 24 격자로 그려 도형 계열이 한 벌로 읽히기 때문이다. 배럴에 이름이 없는 것을 뜻이 다른 이름으로 메우는 쪽이 더 나쁘다.

---

## 19. 6차 마스터 수정 — 목록 「액션」 열 · 상태를 아이콘으로 (2026-09-16)

**새 이름 넷 — `check-circle` · `play-circle` · `stop-circle` · `plug-off`.** 소프트웨어 표에서 **글자 칩을 아이콘으로** 바꾼 자리다(마스터 22 · 23) — 칩이 열 폭을 먹어 호스트 이름이 잘렸다.

| 이름 | 쓰이는 곳 | 구현 글리프 |
| --- | --- | --- |
| `check-circle` | 릴리즈 목록 「서명」 = 모두 검증됨 | `CheckCircleOutlined` |
| `alert-triangle` | 릴리즈 「일부 미검증」 · 인스턴스 「무응답」 | `WarningAmberOutlined` — **§3 재사용**(새 이름 아님) |
| `play-circle` | 인스턴스 상태 「실행 중」 | `PlayCircleOutlineOutlined` — §10 `play`(채움 · 기동 **버튼**)와 **다른 자리**다. 버튼은 조작이고 이건 상태 표시라 선으로 그린다 |
| `stop-circle` | 인스턴스 상태 「정지」 | `StopCircleOutlined` — 같은 근거로 §10 `stop`(채움 · 버튼)과 가른다 |
| `plug-off` | 인스턴스 상태 「연결 끊김」 | `PowerOffOutlined` — §10 `kill`(`PowerSettingsNew` · 강제 종료 **버튼**)과 도형이 닮지 않게 **플러그 + 사선**을 쓴다 |
| `help-circle` | 인스턴스 상태 「알 수 없음」 | `HelpOutlineOutlined` — **§4 `help` 와 같은 글리프**(이름만 자리에 맞춰 적는다) |
| `rollback` | **배경** 버전 탭 「되돌리기」가 추가됐다 | `RestoreOutlined` — §18 재사용 |
| `edit` | **배경** 버전 탭 「편집」(편집기 열기) | `EditOutlined` — §15 재사용 |

**상태는 색이 아니라 도형으로 말한다** — 원+삼각형+사각형+플러그+물음표가 서로 다른 실루엣이고, **낱말은 툴팁이 든다**(「실행 중」 · 「정지」 · 「무응답」 · 「연결 끊김」 · 「알 수 없음」). 필터 콤보에는 낱말이 그대로 남아 있어 아이콘을 못 읽어도 상태로 걸러낼 수 있다.

| 자리 | 무엇이 바뀌었나 |
| --- | --- |
| 원장 목록 **마지막 열** | 머리에 **「액션」** 글자가 선다(조직 · 로봇 모델 · 설비 타입 · 규약 · 운반물 타입 · 작업지시서 · 작업양식 · 소프트웨어 계열 · 릴리즈) — 휴지통만 있고 이름이 없던 열이다 |
| 지울 수 없는 행 | **아이콘을 보이고 끈다**(흐림 + 실선 테두리 없음 + 사유 툴팁) — §18 의 「자리만 비운다」를 **되돌린다**(마스터 8: 빈 자리가 아니라 꺼진 버튼이 읽힌다) |
| 소프트웨어 패키지 목록 「분류」 열 | **제거** — 계열 이름 · 릴리즈 · 최신 버전 · 설치본이 먼저다. 분류는 배너가 든다(마스터 20) |

---

## 구현 반영 현황 (#138)

`client/src/components/icons.ts` 배럴이 이 표의 **유일한 집행 지점**이다. 앱의 어떤
파일도 `@mui/icons-material` 을 직접 임포트하지 않는다(실측 0건) — 그래서 표가 바뀌면
그 한 파일만 고치면 된다.

| 구역 | 상태 |
| --- | --- |
| §1 사이드바 19항 | **전건 적용** — 글리프 12건 교체 + `Navigation` 채움 + 18px |
| §2 셸·헤더·툴바 | 적용 (기존과 일치) |
| §3 관제·되감기 | 적용 |
| §4 레이아웃 편집기 | **3건 정정** — node `RadioButtonUnchecked`→`Adjust` · equipment `PrecisionManufacturing`→`Memory` · coordinate `Adjust`→`MyLocation`. **미착수 도구 3종**(anchor / refresh / dock)은 화면이 없어 배럴에 넣지 않았다 — 착수 시 §4 를 보고 한 줄 추가 |
| §5 솔루션 상세 | 적용 · 표에 없던 8종은 위 회신대로 **다른 시안 소관** |
| §7 채움 규칙 | 적용 (ⓐ/ⓑ 두 갈래로 나눠 기록) |

**질의 1건 — 종결됨 (2026-08-05).** §1 은 「설비」를 `BuildOutlined`(렌치)로, §4 는
편집기의 설비 도구를 `MemoryOutlined`(칩)로 지목한다. **디자인 답: 의도된 분리이므로
통일하지 말 것.** 기준정보 「설비」는 원장(충전기 · 도어 · 엘리베이터 등 이질적인 실물의
목록)이고, 편집기 「설비」는 맵 위에 놓는 배치 액션 하나다 — 같은 한글 낱말이라도 화면의
역할이 다르면 글리프가 갈려도 된다. 「로봇」(원장 `SmartToy`) vs 「가상 로봇」(맵 마커
`Navigation`, 채움)에서 이미 같은 판단을 했다. **근거 없이 갈려 있으면 다음 사람이
"일관성"을 이유로 되돌리므로, 두 자리 모두 주석으로 근거를 남겨 둔다.**


## 20. 시안 불일치 일곱 답 (2026-09-23 #25)

**새 이름 없음.**

| 자리 | 무엇 |
| --- | --- |
| `SolutionListView` 페이지 제목 옆 「?」 | §4 `help` **재사용** — 기준정보 목록과 같은 26px 원형 |
| `SolutionListView` 우측 미선택 자리 | §1 `list`(내비 「솔루션 / 관리」 글리프) 64px 원 안 28px — 다른 목록이 제 내비 글리프를 쓰는 것과 같은 규칙 |
| `EquipMasterDetail` 개체 카드 머리 | `swap` · `edit` · `server` **걷음** → 글자 버튼(§16 행 정정) |
| `LayoutEditor` · `BackgroundEditor` 되돌리기 · 다시 실행 | `undo` · `redo` 그대로 · 버튼 꼴만 **테두리 없는 28px** |

## 21. 예외 대기 · 솔루션 정지 · 월드 교체 대기 (2026-09-26 요청 29)

**새 이름 없음.**

| 자리 | 무엇 |
| --- | --- |
| 「운반물 잠금」 — 로봇 목록 행 칩 · 로봇 팝업 행 · 맵 로봇 기호 모서리 배지 | §1 `package`(`Inventory2Outlined`) **재사용** — 운반물과 같은 뜻. 늘 글자 「운반물 잠금」과 함께 선다(맵 배지는 툴팁) |
| KPI 띠 「예외 대기」 칸 | §1 `package` · 0 이면 아이콘 없음 |
| 예외 대기 행 「원인 풀림」 · 「원인 남음」 | §2 `check` · §3 `alert-triangle` 재사용 + 글자 |
| 재개 확인 「원인이 아직 남아 있습니다」 | §3 `alert-triangle` |
| 솔루션 정지 다이얼로그 · 정지 중 띠 · 「정지 확정」 · 월드 교체 대기 띠 · 「예약 철회」 | 아이콘 없음 — 글자 버튼 |

## 22. 설치본 「반복 죽음」 (2026-09-26 요청 30)

**새 이름 하나 — `sync-problem`.**

| 이름 | 쓰이는 곳 | 구현 글리프 |
| --- | --- | --- |
| `sync-problem` | 설치본 상태 「반복 죽음」(`CrashLoop`) — 목록 상태 열 · 툴팁 = 낱말 | `SyncProblemOutlined` — 두 화살 고리 + 느낌표. 같은 열의 `alert-triangle`(무응답) · `plug-off`(연결 끊김)과 실루엣이 갈린다. §10 `refresh`(상태 확인 **버튼** · 화살 하나)와도 다르다 |

상세 칩 「반복 죽음」 = 연결 끊김과 같은 빨간 채움(칩은 글자가 뜻을 든다). 「자동 재기동」 칸 = 아이콘 없음.


## 23. 호스트 시계 · 다른 서버 소속 (2026-09-26 요청 32)

**새 이름 없음.**

| 자리 | 이름 |
| --- | --- |
| 시계 표 수준 「정상 · 경고 · 오류」 · 결과 「성공 · 실패」 | §19 `check-circle` · §3 `alert-triangle` · §2 `x-circle` + 글자 |
| 행 「다시 맞추기」 · 「전체 동기화」 | §10 `refresh` |
| 「시간 서버」 칩 | §10 `server` |
| NTP 주소 빼기 | §2 `trash` |
| 레일 「설정」 · 「시계」 탭 배지 | `x-circle`(오류 있음) · `alert-triangle` + 수 |
| 발견 후보 「다른 서버 소속」 · 가져오기 경고 판 | §3 `alert-triangle`(판) · 칩은 글자만 |

## 24. 규약 표지 · 관제 설정 · 업데이트 기록 · 관제 짝 (2026-10-07 요청 36)

**새 이름 하나 — `clock`.**

| 시안 icon | 쓰이는 곳 | MUI |
| --- | --- | --- |
| `clock` | 관제 설정 「소프트웨어 업데이트 결과 시한」 칸 머리 | `ScheduleOutlined` |

| 자리 | 이름 |
| --- | --- |
| 규약 「단계 설정」 머리 일치 규칙 도움말 | §4 `help`(툴팁) |
| 규약 격자 「꺼져 있어야 함」 칸 | 아이콘 없음 — 점선 테두리 + ✕ 글리프 + 범례 글자 |
| 관제 설정 「통신 끊김 판정」 | §3 `wifi-off` |
| 소프트웨어 넷째 탭 「업데이트 기록」 | §3 `history` |
| 「지금 꺼진 것」 관제 미반영 · 확인 불가 / 준비 대기 | §3 `alert-triangle` / `info` + 글자 |
| 관제 데이터베이스 막힘 띠 · 솔루션 거절 줄 · 판 어긋남 줄 | §3 `alert-triangle` + 글자 |
| 사이드바 「시스템 / 관제 짝」 | §10 `server` |
| 설비 포트 「실행 주체」 · 관제 짝 행 · 업데이트 「다시 설치」 · 「업데이트 취소」 | 아이콘 없음 — 글자 |

## 25. 짐 기억 · 사람의 확인 · 작업양식 로봇 지정 (2026-10-10 요청 37)

**새 이름 없음.**

| 자리 | 이름 |
| --- | --- |
| 「짐」 — 로봇 팝업 구역 머리 · 로봇 목록 행 칩 · 지목 로봇 행 칩 · 맵 로봇 기호 모서리 배지(회청 채움) | §1 `package` **재사용** + 글자 「짐」. 「운반물 잠금」(주황 채움)이 서면 그쪽이 이긴다 |
| 「짐 어긋남」 — 팝업 칩 · 목록 칩 · 맵 배지(테두리) | §3 `alert-triangle` + 글자 |
| 짐 확인 409 안내 「그 일에서 정리」 | §3 `info` — 실패가 아닌 정상 갈래(붉은 색 없음) |
| 「있음으로 확인」 · 「없음으로 확인」 · 「예외 대기로」 · 「주문 보기」 | 아이콘 없음 — 글자 |

## 26. 관리 프로그램 자동 시작 (2026-10-11 요청 38)

**새 이름 없음.**

| 자리 | 이름 |
| --- | --- |
| 설치본 목록 「자동 시작」 열 — 켬 · 끔 · — + 「이 설치본만」 | 아이콘 없음 — 글자 |
| 패키지 · 설치본 상세 「자동 시작」 구역 · 칸마다 「이 설치본만」 스위치 · 「공통값」 칩 · 저장 확인 | 아이콘 없음 — 글자 · 스위치는 손잡이 위치 + 글자 |

## 27. 도크 · 회전 불가 · 링크 자세 · 레이아웃 인식 거리 (2026-10-16 요청 39)

**새 이름 없음.** 지도 기호는 아이콘이 아니라 **도형**이다 — 노드 · 링크 선 위에 그린다(색 단독 금지).

| 자리 | 이름 |
| --- | --- |
| 노드 「회전 불가」 | 아이콘 없음 — 노드 점이 **네모**(둥근 점 = 회전 가능) |
| 노드 「도크」 | 아이콘 없음 — 네모 + **막이판**(진입 노드 반대편 짧은 막대) · 포트 `dock`(§4) 과 다른 자리 |
| 링크 자세(후진 · 옆 · 각도 · 고정 헤딩) | 아이콘 없음 — 선 가운데 **동그라미 + 코**(로봇 머리 방향) · 화살촉 = 진행 방향 그대로 · 전진은 표지 없음 |
| 링크 정밀 주행 | 아이콘 없음 — 선 양끝 **가로막대** |
| 링크 카드 「반대 링크」 「만들기」 · 「맞추기」 · 레이아웃 카드 「지도 기호」 | 아이콘 없음 — 글자 · 경고 줄 = §3 `alert` |

## 28. 로봇 자가 점검 (2026-10-19 요청 40)

**새 이름 없음.** 단계 상태는 **글리프 + 글자**(색 단독 금지) · 실패 · 확인 안 됨의 색 = 그 단계가 세운 알람의 등급.

| 자리 | 이름 |
| --- | --- |
| 로봇 팝업 「자가 점검」 구획 머리 | §1 `verified`(`VerifiedUserOutlined`) 재사용 |
| 로스터 「점검 중」 칩 · 단계 「진행」 | §24 `clock` |
| 단계 「합격」 | §2 `check` |
| 단계 「확인 안 됨」 | §3 `alert-triangle` |
| 단계 「실패」 | §2 `x-circle` |
| 단계 「알 수 없음」 | §4 `help` |
| 단계 「대기」 | 아이콘 없음 — 빈 동그라미(도형) |
| 모두 합격 접기 · 펴기 | `chevron-right` · `chevron-down` |

## 29. 짐에 따른 주행 한계 · 운반물 태그 (2026-10-22 요청 41)

**새 이름 하나 — `label`(`LabelOutlined`).** `tag`(`LocalOfferOutlined`)는 §10 릴리즈(버전 태그)의 것이라 뜻이 둘이 된다 — 운반물 태그는 끝이 뾰족한 빈 꼬리표로 가른다.

| 자리 | 이름 |
| --- | --- |
| 사이드바 「운반물 태그」 · 목록 빈 상태 · 미선택 | `label` |
| 태그 목록 행 삭제 · 대역 행 삭제 · 덮어쓰기 행 삭제 | §2 `trash` |
| 덮어쓰기 행 편집 | §2 편집(연필) 재사용 |
| 「주행 한계」 · 「주행 · 차체」 탭 · 축별 한계 출처 · 태그 고르기 | 아이콘 없음 — 글자(출처는 글자 칩) |

## 30. 관제 지도의 문 · 사람 해제 · 로봇 팝업 주행 한계 (2026-10-26 요청 42 · #342 검수)

**새 이름 없음.** 문 점유는 아이콘이 아니라 **문 구역 띠**(레이아웃 구역과 같은 도형 — 재실 = 사선 + 실선 · 예약 = 점선 · 칩 글자).

| 자리 | 이름 |
| --- | --- |
| 지도 문 기호 | §3 `door` 그대로 |
| 열린 채 남은 문 — 기호 모서리 배지 · 팝업 판 머리 | §3 `alert-triangle`(짐 어긋남 배지와 같은 꼴) + 글자 「열린 채」 |
| 문 팝업 「닫힘 확인」 · 확인 대화 | 아이콘 없음 — 글자 버튼 · 체크 칸 |
| 로봇 팝업 「주행 한계」 접기 · 펴기 | `chevron-right` · `chevron-down` · 구획 머리 아이콘 없음(#342 그대로) |

## 31. 대기 노드 · 대기 구역의 「기다릴 수 있는 기종」 (2026-10-30 요청 43)

**새 이름 없음.** 기종 고르기 = 글자 칩(노드 「제약」 칩과 같은 조각) · 출처 = 글자 태그.

| 자리 | 이름 |
| --- | --- |
| 노드 · 구역 카드 기종 칩 · 「따르는 값」 출처 태그 | 아이콘 없음 — 글자 |
| 구역 카드 「따로 정한 노드」 고르기 | 아이콘 없음 — 글자 버튼 |

## 32. 승격 게이트 검사 행의 예외 허용 · 해제 (2026-11-17 Lux #452 · 규칙 38)

**새 이름 없음.** 행 안 액션은 `RowIconButton`(28×28 · 툴팁이 이름)이라 글자 버튼을 아이콘으로 바꾼다. 막힌 검사 하나를 이 솔루션에서만 푸는 일이라, 실패 전부를 푸는 실행 줄 「강제 승격」과 같은 `lock-open` 계열을 쓴다. 되돌릴 수 있으므로 회색(규칙 39).

| 자리 | 이름 |
| --- | --- |
| 검사 행 「예외 허용」 | §12 `lock-open` |
| 검사 행 「예외 해제」 | §5 `lock` |

## 33. 로봇 계기판 팝업 (2026-11-17 Lux #454 · TASK-250 S1)

**새 이름 셋 — `pose-fixed` · `pose-seed` · `pose-off`.** 계기판 칸 「측위」는 위치를 누가 아는지(로봇 측위 · 사람이 놓은 초기 위치 · 모름)를 가른다. 「초기 위치 지정」 버튼의 `coordinate`(`MyLocationOutlined`)는 좌표를 **고치는 도구**라는 뜻이라 함께 쓰지 않는다 — 같은 팝업에 둘 다 서므로 도형이 갈려야 한다. 늘 글자(「측위」 · 「초기 위치」 · 「모름」)와 함께 선다(규칙 19).

| 자리 | 이름 | MUI |
| --- | --- | --- |
| 계기판 「측위」 — 로봇이 스스로 위치를 앎 | `pose-fixed` | `GpsFixedOutlined` |
| 계기판 「측위」 — 사람이 놓은 초기 위치만 | `pose-seed` | `GpsNotFixedOutlined` |
| 계기판 「측위」 — 모름 | `pose-off` | `GpsOffOutlined` |
| 계기판 「배터리」 · 「짐」 · 「알람」 | §3 `battery` · §1 `package` · §3 `alert-triangle` 재사용 | — |
| 「세부 정보」 접기 · 펴기 | §2 `chevron-right` · `chevron-down` | — |
| 속도 반원 | 아이콘 없음 — 그린 호 + 숫자 + `m/s` | — |

## 34. 관제 지도의 로봇 종류 표지 (2026-11-22 Lux #481 · Master #478 확정)

**색 = 상태 · 점선 테두리 = 운행 제외 · 모양 = 종류.** 로봇은 종류와 상관없이 원판이다(설비 = 사각형과 구별). 글리프는 원판 안에 흰색으로 **세워** 그리고(돌리지 않음), 이동하는 종류는 테두리 밖 작은 눈금이 진행 방향을 가리킨다. 표지가 16 px 아래로 작아지면 글리프 · AGV 막대를 빼고 원판 · 화살표 · 눈금만 남긴다. 캔버스(OL `Icon`)에 그리므로 배럴이 아니라 경로 데이터를 `features/layout/robotMark.ts` 에 옮겨 둔다(MUI 원본과 같은 경로). 이름은 팝업 머리가 글자로 말한다(규칙 19).

| 종류 | 표지 | MUI(경로 출처) |
| --- | --- | --- |
| AMR · 기준정보에 없는 로봇 | 흰 진행 방향 화살표(§1 메모의 `navArrow` 그대로) | — |
| AGV | 같은 화살표 + 아래 짧은 가로 막대(화살표와 함께 돎) | — |
| 지게차 | 포크 글리프 + 방향 눈금 | `Forklift` |
| 휴머노이드 | 몸통 있는 로봇(안테나 · 얼굴 창과 두 눈 · 몸통 · 몸통 옆에 떨어져 매달린 짧은 팔 — 팔을 몸통에 붙이면 아령처럼 보인다) + 방향 눈금 — 로봇 얼굴만(`SmartToy`)은 작게 줄이면 식빵처럼, 팔 벌린 사람(`Accessibility`)은 로봇이 아닌 사람으로 읽혀 뺐다(2026-11-24 Master 가 고른 참고 그림 2 번) | 자체 그림(`robotMark.ts`) |
| 4족 | 발자국 + 방향 눈금 | `Pets` |
| 협동로봇 · 산업용 로봇 | 로봇팔 · 방향 없음(고정) | `PrecisionManufacturing` |

## 35. 켜고 끄는 메뉴 항목의 체크 칸 (2026-11-24 Lux)

**새 이름 없음.** 표시 옵션 · 사용자 메뉴처럼 메뉴 안에서 설정 하나를 켜고 끄는 항목은 입력 칸(`Checkbox`)이 아니라 그림으로 그린 칸을 쓴다(`components/CheckMenuItem.tsx`) — 항목 자체가 `menuitemcheckbox` 이고, 안에 입력 칸을 두면 조작이 둘 겹친다(axe `nested-interactive`).

| 자리 | 무엇 |
| --- | --- |
| 켜짐 | 주색 채움 칸 안에 §2 `check`(`CheckOutlined`) 재사용 · 글자는 항목 이름 |
| 꺼짐 | 빈 회색 외곽선 칸 · 아이콘 없음 |

## 36. 레이아웃 편집기 현장 조정 (2026-11-25 Lux #495 · TASK-257)

**새 이름 하나 — `move-rotate`.** 현장에서 노드를 손볼 때 가장 많이 쓰는 조작이 편집기 도구 독에 모인다(Master #495).

| 이름 | 쓰이는 곳 | 구현 글리프 |
| --- | --- | --- |
| `move-rotate` | `LayoutEditor` 도구 독 「이동 · 회전」(고른 노드 또는 레이아웃 전체를 숫자로 밀고 돌리는 대화를 연다) | `OpenWithOutlined` — 네 방향 화살표 = 옮기기의 관용 글리프 · 회전은 툴팁 · 대화 제목이 말한다 |

| 자리 | 무엇 |
| --- | --- |
| 도구 독 정렬 | 노드를 둘 이상 고르면 독 끝에 구분선 + §16 `align-left` · `align-right` · `align-top` · `align-bottom` · `distribute-h` · `distribute-v` 재사용(36×36 · 독의 다른 버튼과 같은 꼴) — 카드의 정렬 행과 같은 명령 |

## 37. 관제 교통 상한 (2026-12-05 Lux #530 · TASK-134 T8 S4)

**새 이름 하나 — `speed`.** 관제가 교통 흐름 때문에 로봇의 속도를 묶는 상태(`RobotLive.speed_cap_mps` · 로봇 메아리)를 보인다.

| 이름 | 쓰이는 곳 | 구현 글리프 |
| --- | --- | --- |
| `speed` | 관제 지도 로봇 기호 **왼쪽 위** 모서리 배지 · 로봇 팝업 행 「관제 교통 상한 · n m/s」 | `SpeedOutlined` — 속도계. 상한 아래 달림 = `info` 선 배지, 상한 0 으로 섬 = `info` 채운 배지(모양으로 가른다 · 팝업 낱말 「정지 · 상한 0」). 오른쪽 위의 운반물 배지(§21 `package` · §3 `alert-triangle`)와 자리가 갈린다. 교통 조절은 정상 운전이라 경고색을 쓰지 않는다. §33 속도 반원(아이콘 없음)과는 다른 자리다 |

## 38. 로봇 팝업 투입 조건 (2026-12-05 Lux #530 · TASK-203 S5)

**새 이름 없음 — §4 `port` 의 글리프 재사용.** 관제가 로봇에 새 일을 주는지와 항목별 맞음 · 어긋남 · 사유(`RobotLive.intake`)를 보이는 구획의 머리.

| 쓰이는 곳 | 구현 글리프 |
| --- | --- |
| 로봇 팝업 「투입 조건」 구획 머리 | `InputOutlined` — 상자로 들어가는 화살표 = 일이 들어옴. 레이아웃 편집기 포트 팔레트(§4)와 같은 글리프지만 화면이 갈려 섞이지 않는다. 항목 글리프는 §28 자가 점검과 같은 한 벌(글리프 + 글자): 맞음 §2 `check` · 어긋남 §2 `x-circle` · 판정 안 함 §4 `help` · 확인 안 됨(옛 관제 · 모르는 사유 옆이라 맞음을 확인할 수 없음) §2 `minus`(`RemoveOutlined` · 「모름 = —」). 어긋남의 색 = 알람 사유면 그 알람의 등급, 아니면 경고 |
