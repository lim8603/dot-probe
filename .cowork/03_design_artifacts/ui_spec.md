# UI Spec

> UI 설계 명세 — 솔루션 통합 클라이언트의 화면 구조, 뷰별 명세, 프론트엔드 기술 선정

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-005 (Solution Client) |
| 기술 스택 | React 19+ / TypeScript 5+ / Vite / MUI / ECharts / Redux Toolkit / react-i18next |
| 버전 | 1.0 |
| 상태 | Review |
| 작성일 | 2026-04-03 |

---

## 1. 프론트엔드 라이브러리 확정

### 1.1 확정 목록

| 영역 | 기술 | 버전 | 선정 근거 | 비고 |
|------|------|------|----------|------|
| UI 컴포넌트 | MUI (Material UI) | 7.x | Material Design 기반, 풍부한 컴포넌트, 테마 커스터마이징 | DataGrid + Tanstack Table (용도별 분리, 아래 §1.3 참조) |
| 차트 | Apache ECharts | 5.x | Canvas 렌더링으로 대량 데이터 성능, 실시간 증분 업데이트(appendData), 30+ 차트 종류, KPI Gauge/트렌드/비교 커버 | echarts-for-react 래퍼 |
| 상태 관리 | Redux Toolkit | 2.x | DevTools 타임트래블 디버깅, 명확한 상태 추적, 서버 WebSocket 배치 메시지(초당 3~10회) 처리에 충분 | createListenerMiddleware로 WebSocket 이벤트 처리 |
| i18n | react-i18next | 최신 | Vite SPA 호환, 동적 언어 전환, namespace 분리, 한/영/중 3개 언어 | MUI locale과 동시 전환 |
| DXF 파서 | dxf-rs (Rust → WASM) | 최신 | 서버와 동일 Rust 파싱 로직 공유 (Simulation-First), WASM으로 대형 CAD 성능 유리 | fallback: dxf-parser (JS) |

### 1.2 검토했으나 채택하지 않은 기술

| 기술 | 검토 사유 | 미채택 사유 |
|------|----------|-----------|
| Ant Design 5 | UI 컴포넌트 후보 | CRUD ProTable 생산성 우수하나 디자인 톤이 MUI 대비 제한적. Probe CRUD 비중이 절대적이지 않음 |
| shadcn/ui | UI 컴포넌트 후보 | 커스터마이징 자유도 높으나 기본 CRUD 직접 구현 부담, i18n 미내장 |
| Recharts | 차트 후보 | React 네이티브이나 SVG 기반으로 대량 데이터(10K+) 성능 열세, 실시간 증분 업데이트 미지원 |
| Zustand | 상태 관리 후보 | 경량·보일러플레이트 최소이나 DevTools 디버깅/상태 추적이 Redux 대비 약함 |
| Jotai | 상태 관리 후보 | atom 단위 구독 매력적이나 WebSocket 이벤트 통합 불편 |
| dxf-parser (JS) | DXF 파서 후보 | 안정적이나 서버와 파싱 로직 분리됨. dxf-rs 불안정 시 fallback으로 사용 |

### 1.3 DataGrid vs Tanstack Table 역할 분담

| 용도 | 라이브러리 | 이유 | 대상 화면 예시 |
|------|----------|------|-------------|
| 단순 CRUD 목록 | MUI DataGrid | 정렬/필터/페이지네이션 내장, MUI 테마 일관성, 빠른 구현 | 사용자·장비·페이로드·SW 패키지 관리 |
| 복합 테이블 | Tanstack Table + MUI 컴포넌트 | headless이므로 커스텀 셀 렌더링·다중 선택·복합 필터에 자유도 높음 | Run Bundle 비교, Event Log 검색, Plugin 조합 비교 |

- 단독 사용이 원칙이며, 하나의 화면에서 두 라이브러리를 혼용하지 않는다.

---

## 2. 앱 구조

### 2.1 SPA 라우팅

```
/                           → 리다이렉트 → /login 또는 /solutions
/login                      → 로그인
/solutions                  → 솔루션 관리 뷰 (홈)
/solutions/users            → 사용자 관리
/solutions/robot-models     → 로봇 모델 관리
/solutions/robot-instances  → 로봇 인스턴스 관리
/solutions/equipments       → 장비 관리
/solutions/payloads         → 페이로드 관리
/solutions/work-instructions → 작업지시서 관리
/solutions/sw-packages      → SW 패키지 관리
/solutions/:id              → 솔루션 상세
/solutions/:id/layout       → 레이아웃 편집기
/fleet/:solutionId          → 관제 뷰
/fleet/:solutionId/robot/:robotId → 주행 뷰
/analysis/:solutionId       → 분석 뷰
/settings                   → 사용자 설정, 프로필
```

### 2.2 레이아웃 구조

```
┌──────────────────────────────────────────────┐
│  AppBar (로고, 뷰 탭, 솔루션 선택, 언어, 사용자)│
├──────┬───────────────────────────────────────┤
│      │                                       │
│ Side │          Main Content                 │
│ Nav  │                                       │
│      │                                       │
│      │                                       │
│      │                                       │
├──────┴───────────────────────────────────────┤
│  StatusBar (연결 상태, sim_time, 알림 배지)    │
└──────────────────────────────────────────────┘
```

| 영역 | 설명 |
|------|------|
| AppBar | 뷰 전환 탭, 솔루션 컨텍스트 표시, 언어 전환, 사용자 메뉴 |
| SideNav | 뷰별 서브 메뉴 (솔루션 관리: 기준정보/레이아웃/솔루션/SW / 관제: 로봇/작업/트래픽/충전 / 분석: Replay/KPI/이벤트) |
| Main Content | 현재 활성 화면 |
| StatusBar | 서버 연결 상태 (WebSocket), 시간 표시 (Simulation: sim_time, Live: wall_time — Environment Profile에 따라 전환), 미확인 알림 수 |

### 2.3 뷰 전환 흐름

```
[로그인] → [솔루션 관리 뷰]
                ↓ 솔루션 실행 후 "모니터링"
           [관제 뷰] (관제 서버 WebSocket 연결)
                ↓ 로봇 우클릭 → 컨텍스트 메뉴
                ├─ "주행 뷰 열기" → [주행 뷰] (새 창, window.open)
                └─ "링크 복사"   → 클립보드
           [관제 뷰]는 유지 (다중 모니터 / 동시 모니터링)
                ↓ "뒤로"
           [솔루션 관리 뷰]

[분석 뷰] ← 솔루션 관리 뷰 또는 관제 뷰에서 진입
```

**주행 뷰 새 창 전략:**
- 관제 뷰에서 로봇 우클릭 → "주행 뷰 열기" → `window.open(/fleet/:solutionId/robot/:robotId)`
- 관제 뷰는 닫히지 않으며, 주행 뷰 창을 여러 개 열어 다중 로봇 동시 모니터링 가능
- 주행 뷰 URL은 자체 반응형으로 PC/태블릿/모바일 모두 동작 (§8 참조)

### 2.4 Redux Store 구조

```typescript
interface RootState {
  auth: AuthState;              // JWT, 사용자 정보, 역할
  solutions: SolutionsState;    // 솔루션 목록, 선택된 솔루션
  fleet: FleetState;            // 로봇 위치/상태, Mission, KPI
  robot: RobotState;            // 선택된 로봇 상세 (주행 뷰)
  analysis: AnalysisState;      // Replay, RunBundle, KPI 리포트
  layout: LayoutEditorState;    // 레이아웃 편집기 상태
  ui: UIState;                  // 사이드바, 모달, 알림, 언어
}

// fleet slice — createEntityAdapter 사용
const robotsAdapter = createEntityAdapter<RobotSummary>({
  selectId: (robot) => robot.robotId,
});
const missionsAdapter = createEntityAdapter<MissionSummary>({
  selectId: (mission) => mission.missionId,
});

interface FleetState {
  robots: EntityState<RobotSummary>;      // normalized (ids + entities), upsertMany()로 배치 갱신
  missions: EntityState<MissionSummary>;  // normalized
  kpi: KpiSnapshot | null;
  events: ProbeEvent[];           // 최근 500건 (UI 표시용, 상한 초과 시 FIFO 퇴출)
  alerts: Alert[];
  connectionStatus: 'connecting' | 'connected' | 'disconnected';
}
```

---

## 3. 뷰별 화면 명세

### 3.1 솔루션 관리 뷰

**서버:** 솔루션 관리 서버 (REST + WebSocket)
**진입:** 로그인 후 기본 뷰

#### 3.1.1 기준정보 관리

CRUD 공통 패턴: MUI DataGrid + Tanstack Table 조합, 서버사이드 페이지네이션.

| 화면 | 주요 구성 요소 | 데이터 소스 (REST) |
|------|-------------|------------------|
| 사용자 관리 | DataGrid (목록), Dialog (생성/편집), 역할 선택 | `/api/v1/users` |
| 로봇 모델 관리 | DataGrid, Capability 편집 (Chip + Autocomplete), 인스턴스 하위 목록 | `/api/v1/robot-models`, `/api/v1/robot-instances` |
| 장비 관리 | DataGrid, 타입별 속성 폼 (JSON Schema 기반 동적 폼) | `/api/v1/equipments` |
| 페이로드 관리 | DataGrid, 인스턴스 하위 목록 (instance_tracking 활성 시) | `/api/v1/payloads`, `/api/v1/payloads/:id/instances` |
| 작업지시서 관리 | DataGrid, Step 편집기 (순서 drag-and-drop), 승인 워크플로우 | `/api/v1/work-instructions` |
| SW 패키지 관리 | DataGrid, 파일 업로드 (서명 검증 결과 표시) | `/api/v1/sw-packages` |

#### 3.1.2 솔루션 라이프사이클

| 화면 | 주요 구성 요소 | 인터랙션 |
|------|-------------|---------|
| 솔루션 목록 | Card 그리드 또는 DataGrid, 상태 Chip (Created/Running/Stopped/Error) | 생성, 상세 보기 |
| 솔루션 상세 | 탭: 구성 / 로봇 배정 / 정책 / 실행 이력 | 시작/정지, Profile 전환, Promotion Gate |
| 로봇 배정 | 모델 선택 → 수량(시뮬레이션) 또는 인스턴스 선택(Live) | Drag-and-drop 또는 Select |
| Promotion Gate | 체크리스트 (Replay/Benchmark/Contract/Compatibility), 강제 승인 사유 입력 | 자동 점검 + 수동 승인 |

#### 3.1.3 OTA 배포

| 화면 | 주요 구성 요소 |
|------|-------------|
| 에이전트 목록 | DataGrid (장치명, 상태, SW 버전, 헬스) |
| 배포 실행 | 패키지 선택 → 대상 에이전트 선택 → 배포 모드 (즉시/예약) |
| 배포 진행 | Progress 표시 (Safety Check → Download → Install → Health Check → Complete) |

#### 3.1.4 Order 시뮬레이션 설정

| 화면 | 주요 구성 요소 |
|------|-------------|
| Order 패턴 편집기 | Rule 목록 (출발지/목적지 Zone 선택, 빈도 패턴, 페이로드 타입), 시간대별 프로파일 |

---

### 3.2 관제 뷰

**서버:** 관제 서버 (REST + WebSocket)
**진입:** 솔루션 Running 상태에서 "모니터링" (BR-CLI-01)

#### 3.2.1 실시간 맵

| 구성 요소 | 설명 | 데이터 소스 |
|----------|------|-----------|
| 맵 캔버스 | MapLibre GL JS 2D 맵, CAD 기반 타일 피라미드 배경 | World Pack (정적) |
| 로봇 오버레이 | 로봇 아이콘 (위치, 방향, 상태 색상), 선택 시 정보 팝업 | WS `fleet.robots.positions` |
| Zone 오버레이 | Zone 폴리곤 (점유 상태 색상 코딩), Zone 라벨 | World Pack + WS `fleet.events` |
| Route 오버레이 | Route Graph 노드/링크 (선택적 표시) | World Pack |
| 장비 오버레이 | 충전기/도어/엘리베이터 아이콘 (상태 색상) | WS `fleet.events` |
| 경로 표시 | 선택 로봇의 계획 경로 (점선) + 이동 궤적 (실선) | WS `fleet.robots.{id}.state` |

**인터랙션:**
- 줌/팬 (마우스 휠, 드래그)
- 로봇 클릭 → 정보 팝업 / 로봇 우클릭 → 컨텍스트 메뉴 ("주행 뷰 열기" 새 창, "링크 복사")
- Zone 클릭 → Zone 정보 (점유 상태, 규칙)
- 장비 클릭 → 장비 상태 (충전기: 사용 중/가용, 도어: 열림/닫힘)
- **Live Rewind**: 시간 슬라이더로 최근 N분 되감기 (ADR-003, Redis XRANGE)

#### 3.2.2 사이드 패널

| 패널 | 구성 요소 | 데이터 소스 |
|------|----------|-----------|
| 로봇 목록 | 로봇별 카드 (이름, 상태 아이콘, 배터리, 현재 Task) | WS `fleet.robots.positions` |
| 작업 현황 | Mission/Order 목록, 상태 필터 (진행중/완료/실패), 수동 Task 생성 버튼 → Dialog (목적지·로봇·페이로드 선택) (Should, CLI-FLT-007) | REST `/api/v1/fleet/missions` |
| KPI 대시보드 | ECharts Gauge 3개 (Makespan, Utilization, Autonomy) + 트렌드 라인 | WS `fleet.kpi` |
| 알람 | 알림 목록, 심각도 색상 (Critical/Warning/Info), 확인 처리 | WS `fleet.alerts` |
| 충전 | 충전소 가용성, 충전 스케줄, 로봇별 SOC 바 | REST `/api/v1/fleet/energy-schedules` |
| 트래픽 | 교통 인시던트 목록 (Deadlock/Congestion), 상태 | WS `fleet.traffic` |

#### 3.2.3 Live Rewind 컨트롤

```
┌────────────────────────────────────────────┐
│  ◀◀  ◀  ▶  ▶▶  │  ──●──────────── LIVE  │
│  -2m -30s    +30s  시간 슬라이더           │
└────────────────────────────────────────────┘
```

| 상태 | WebSocket | 맵 데이터 소스 | 비고 |
|------|-----------|--------------|------|
| **LIVE** | 구독 활성 (`XREAD BLOCK`) | 실시간 스트림 | 기본 상태 |
| **Rewind** | 구독 유지 (백그라운드 버퍼링) | Redis `XRANGE` 응답 → 맵에 과거 상태 재생 | 최신 상태는 Redux에 계속 갱신, 맵은 과거 시점 표시 |
| **LIVE 복귀** | 버퍼 드레인 → 최신 상태 즉시 반영 | Redux 최신 상태 | 재연결 지연 없음 |

---

### 3.3 주행 뷰

**서버:** 주행/시뮬레이션 서버 (WebSocket)
**진입:** 관제 뷰에서 로봇 선택 (BR-CLI-02)

| 구성 요소 | 설명 | 데이터 소스 |
|----------|------|-----------|
| 로봇 상태 패널 | 위치(x,y,θ), 속도, 배터리, 모드, 내부 상태 | WS `robot.{id}.detail` |
| 현재 Task | Task 유형, 진행률, 목적지, 제약 조건 | WS `robot.{id}.detail` |
| 로컬 맵 | LiDAR 스캔 데이터 시각화, 장애물, 계획 경로 | WS `robot.{id}.detail` |
| 수동 제어 | 가상 조이스틱 (방향키/터치), 속도 슬라이더 | WS `robot.{id}.manual` (양방향) |
| **E-Stop 버튼** | 화면 최상위 고정, 빨간색 대형 버튼 (BR-CLI-03) | WS → interrupt(EmergencyStop) |
| 알람 목록 | 로봇 활성 에러/경고, 심각도별 색상 | WS `robot.{id}.detail` |

**E-Stop 설계:**
- 화면 우상단 고정 (스크롤 무관)
- 2단계: 클릭 → 확인 다이얼로그 → 실행 (오조작 방지)
- 실행 후 시각적 피드백 (버튼 색상 변경 + 상태 표시)

---

### 3.4 분석 뷰

**서버:** 관제 서버 (REST)
**진입:** 솔루션 관리 뷰 또는 관제 뷰에서 진입

#### 3.4.1 Replay

| 구성 요소 | 설명 |
|----------|------|
| Run Bundle 선택 | DataGrid (seed, 날짜, Plugin 조합, KPI 요약) |
| 재생 컨트롤 | Play / Pause / Step / Fast-forward (1x/2x/5x/10x) |
| 맵 재생 | 관제 뷰와 동일 맵 컴포넌트, 재생 시점의 로봇 위치/상태 표시 |
| 타임라인 | sim_time 슬라이더, 이벤트 마커 (MissionStarted, TaskFailed 등) |
| KPI 패널 | ECharts 라인 차트 (시간 경과에 따른 KPI 변화) |

#### 3.4.2 Benchmark 비교

| 구성 요소 | 설명 |
|----------|------|
| Run Bundle 다중 선택 | 체크박스로 2~5개 선택 |
| KPI 비교 차트 | ECharts Bar/Radar 차트 (Makespan, Utilization, Autonomy 3축) |
| Plugin 조합 비교 | 테이블 (Run Bundle별 Plugin 세트 + KPI) |

#### 3.4.3 Event Log 검색

| 구성 요소 | 설명 |
|----------|------|
| 필터 | 이벤트 타입 (멀티 선택), 로봇 ID, 시간 범위 (DateRangePicker) |
| 결과 | DataGrid (sim_time, event_type, robot_id, 요약), 클릭 → 상세 JSON |

#### 3.4.4 트렌드 분석

| 구성 요소 | 설명 |
|----------|------|
| 알람 트렌드 | ECharts 스택 바 차트 (시간대별 알람 빈도, 심각도별) |
| 작업 트렌드 | ECharts 라인 차트 (시간대별 완료/실패 건수) |
| KPI 리포트 | 요약 카드 + 상세 테이블, 파일 저장 (CSV/PDF) / 인쇄 |

---

## 4. 레이아웃 편집기

솔루션 관리 뷰의 핵심 기능. CAD 임포트 → Semantic 매핑 → Route 편집 → World Pack 생성.

### 4.1 편집기 구조

```
┌──────────────────────────────────────────────┐
│  Toolbar (도구 선택, Undo/Redo, 저장, 내보내기)│
├──────┬───────────────────────────────────────┤
│      │                                       │
│Layer │       Canvas (MapLibre GL JS)         │
│Panel │       CAD 배경 + 편집 오버레이          │
│      │                                       │
│      │  ┌────────┐                           │
├──────┤  │Minimap │                           │
│Prop  │  └────────┘                           │
│Panel │                                       │
├──────┴───────────────────────────────────────┤
│  StatusBar (좌표, 줌 레벨, 선택 객체 정보)     │
└──────────────────────────────────────────────┘
```

| 패널 | 설명 |
|------|------|
| Layer Panel | CAD 레이어 목록 (DXF 레이어 자동 인식), Semantic 레이어 (Zone, Equipment, Anchor, RouteGraph), 가시성 토글 |
| Property Panel | 선택된 객체의 속성 편집 (Zone: taxonomy/rules, Equipment: type/properties, RouteLink: direction/speed_limit/cost) |
| Toolbar | 선택, Zone 그리기 (Polygon), Route Node 배치, Route Link 연결, Anchor 배치, Equipment 배치, 기준 좌표계 설정, 측정 |
| Canvas | MapLibre GL JS 위에 편집 오버레이, snap-to-grid, 자석 커서 |
| Minimap | 좌하단 축소 미리보기 — 현재 뷰포트 위치 표시, 클릭으로 이동 |

### 4.2 편집 도구

| 도구 | 동작 | 단축키 |
|------|------|--------|
| Select | 클릭 선택, 드래그 이동, 복수 선택 (Shift+클릭) | V |
| Zone Draw | 폴리곤 점 클릭, 더블클릭 완성, Taxonomy 태그 부여 | Z |
| Route Node | 캔버스 클릭 → 노드 생성 | N |
| Route Link | 노드 클릭 → 노드 클릭 → 링크 생성 | L |
| Anchor | 캔버스 클릭 → Anchor 배치, 회전 | A |
| Equipment | 캔버스 클릭 → Equipment 배치, 타입 선택 | E |
| Coordinate | 원점 클릭, 축 방향 지정, 단위 설정 | C |
| Measure | 두 점 클릭 → 거리 표시 | M |
| Delete | 선택 객체 삭제 | Del |
| Undo/Redo | 편집 이력 | Ctrl+Z / Ctrl+Y |

**Undo/Redo 구현 방침:** Command Pattern 기반. 각 편집 동작(Zone 추가, Node 이동, Link 삭제 등)을 `Command` 객체로 캡슐화하고, `execute()` / `undo()` 쌍으로 이력 스택을 관리한다. 상태 스냅샷 방식은 World Pack 전체를 복제하므로 대형 레이아웃에서 메모리 부담이 크다.

| 항목 | 값 |
|------|-----|
| 패턴 | Command Pattern (`execute` / `undo`) |
| 이력 상한 | 100단계 (메모리 제한) |
| 단위 | 사용자 동작 1회 = Command 1건 (드래그 이동은 mouseup 시점에 1건) |

### 4.3 CAD 임포트 흐름

```
1. DXF 파일 업로드
2. dxf-rs (WASM)로 파싱 → 레이어 구조 추출
3. Layer Panel에 DXF 레이어 목록 표시
4. 사용자가 레이어별 Semantic 매핑:
   - "벽" 레이어 → Geometry (structures)
   - "장비" 레이어 → Semantic (equipments)
   - "작업존" 레이어 → Semantic (zones)
5. 기준 좌표계 설정 (원점, 축, 단위)
6. 자동 변환 → Canvas에 IR 기반 렌더링
7. 수동 편집 (Zone 추가, Route 편집 등)
8. 저장 → REST API → World Pack 생성
```

---

## 5. 맵 렌더링

### 5.1 기술 구성

| 계층 | 기술 | 역할 |
|------|------|------|
| 배경 타일 | MapLibre GL JS | CAD 기반 타일 피라미드 렌더링 (WebGL) |
| 벡터 오버레이 | MapLibre GL JS GeoJSON Source | Zone 폴리곤, Route Graph, 장비 아이콘 |
| 로봇 오버레이 | MapLibre GL JS Marker 또는 Custom Layer | 로봇 아이콘 (위치/방향/상태), 경로 표시 |
| 편집 오버레이 | MapLibre GL JS draw plugin 또는 커스텀 구현 | 레이아웃 편집기 도구 |

### 5.2 타일 피라미드

```
CAD(DXF) → 서버사이드 타일 생성
         → /{z}/{x}/{y}.png (줌 레벨별)
         → MapLibre raster source로 로딩
```

| 항목 | 값 |
|------|-----|
| 타일 크기 | 256px × 256px |
| 줌 레벨 | 0~6 (대형 공장 기준, 조정 가능) |
| 생성 시점 | World Pack 생성 시 사전 렌더링 |
| 캐시 | 브라우저 Cache API (PWA) |

### 5.3 실시간 업데이트

```
WebSocket fleet.robots.positions (초당 3~10)
  → Redux fleet slice 갱신
  → React 컴포넌트 → MapLibre GeoJSON Source setData()
  → 맵 위 로봇 위치 갱신 (requestAnimationFrame 기반 보간)
```

300대 로봇 위치를 매 프레임 갱신하되, GeoJSON FeatureCollection 단일 업데이트로 처리하여 DOM 조작을 최소화한다.

### 5.4 MapRenderer 인터페이스

향후 3D(Three.js) 확장을 위해 맵 렌더링을 추상화한다.

```typescript
interface MapRenderer {
  initialize(container: HTMLElement, worldPack: WorldPack): void;
  setRobotPositions(robots: RobotPosition[]): void;
  setZoneStates(zones: ZoneState[]): void;
  setEquipmentStates(equipments: EquipmentState[]): void;
  setRouteHighlight(robotId: string, path: Coordinate[]): void;
  fitBounds(bounds: Bounds): void;
  destroy(): void;
}

// 구현체
class MapLibreRenderer implements MapRenderer { ... }  // 2D (기본)
class ThreeJsRenderer implements MapRenderer { ... }   // 3D (확장)
```

---

## 6. WASM 모듈

### 6.1 클라이언트에서 사용하는 WASM 크레이트

| 크레이트 | 용도 | 주요 API |
|---------|------|---------|
| `probe-world` | IR 파싱, 좌표 변환, Zone 질의, 충돌 검사 | `parse_world_pack()`, `query_zones()`, `check_collision()`, `transform_coords()` |
| `probe-event` | ProbeEvent 타입 공유, KPI 표시 로직 | `ProbeEvent` enum, `format_event()`, `calculate_kpi()` |

### 6.2 WASM 빌드 및 로딩

```
core/probe-world/ → wasm-pack build --target web → client/src/wasm/probe-world/
core/probe-event/ → wasm-pack build --target web → client/src/wasm/probe-event/
```

| 항목 | 값 |
|------|-----|
| 빌드 타겟 | `wasm32-unknown-unknown` |
| 로딩 | 비동기 (`await init()`) |
| 크기 최적화 | `wasm-opt -Oz`, gzip 압축 |
| I/O 분리 | `#[cfg(target_arch = "wasm32")]`로 파일/네트워크 의존 제거 |

---

## 7. 공통 컴포넌트

### 7.1 권한 (RBAC)

| 역할 | 솔루션 관리 뷰 | 관제 뷰 | 주행 뷰 | 분석 뷰 |
|------|-------------|---------|---------|---------|
| Developer | 전체 접근 | 전체 접근 | 전체 접근 | 전체 접근 |
| Administrator | 전체 접근 | 전체 접근 | 전체 접근 | 전체 접근 |
| Manager | 조회 + 솔루션 운영 | 전체 접근 | 전체 접근 | 전체 접근 |
| Operator | 조회만 (설정 변경 불가) | 조회 + 수동 Task | 조회 + 수동 제어 | 조회만 |

```typescript
// 권한 체크 Hook
function usePermission(action: string): boolean;
function ProtectedRoute({ requiredRole, children }): JSX.Element;
```

### 7.2 다국어 (i18n)

| 항목 | 값 |
|------|-----|
| 지원 언어 | 한국어 (ko), 영어 (en), 중국어 (zh) |
| 기본 언어 | 한국어 |
| namespace | `common`, `solution`, `fleet`, `robot`, `analysis`, `layout` |
| 전환 | AppBar 언어 선택기 → `i18n.changeLanguage()` + MUI locale 동시 전환 |

```
client/src/locales/
  ko/
    common.json
    solution.json
    fleet.json
    robot.json
    analysis.json
    layout.json
  en/
    ...
  zh/
    ...
```

### 7.3 알림/토스트

| 유형 | 컴포넌트 | 자동 닫힘 |
|------|---------|----------|
| 성공 | MUI Snackbar (green) | 3초 |
| 경고 | MUI Snackbar (orange) | 5초 |
| 에러 | MUI Snackbar (red) | 수동 닫기 |
| 알람 (관제) | 알림 패널 + 배지 | 확인 처리까지 유지 |

### 7.4 테이블/폼 패턴

| 패턴 | 구현 |
|------|------|
| 서버사이드 페이지네이션 | Tanstack Table + REST `?page=0&page_size=20` |
| 정렬 | Tanstack Table → REST `?sort=field:asc` |
| 필터 | MUI TextField/Select → REST `?filter[field]=value` |
| 폼 유효성 | react-hook-form + yup/zod 스키마 |
| Optimistic Locking | `If-Match` / `ETag` 헤더 |

---

## 8. 반응형 / PWA

### 8.1 반응형 대응

| 화면 크기 | 대상 | 레이아웃 변경 |
|----------|------|-------------|
| ≥1280px | PC (주력) | 풀 레이아웃 (SideNav + Main) |
| 768~1279px | 태블릿 | SideNav 접힘(Drawer), Main 풀 너비 |
| <768px | 모바일 | 주행 뷰(수동 제어/E-Stop)만 지원, 나머지 미지원 |

**모바일 주행 뷰 진입 경로:**

주행 뷰 URL(`/fleet/:solutionId/robot/:robotId`)이 자체 반응형이므로, 별도 QR/딥링크 기능 없이도 다양한 경로로 진입 가능하다.

| 진입 경로 | 설명 |
|----------|------|
| PC 관제 뷰 컨텍스트 메뉴 → "링크 복사" → 모바일 전송 | 가장 일반적 |
| 현장 태블릿 PWA 즐겨찾기 | 담당 로봇 URL을 미리 등록 |
| 브라우저 탭 동기화 (Chrome/Edge) | PC에서 열린 주행 뷰 탭이 모바일에 자동 노출 |
| 알림 푸시 → 링크 클릭 (향후 확장) | 장애/알람 발생 시 해당 로봇 주행 뷰 직접 진입 |

### 8.2 PWA 설정

| 항목 | 값 |
|------|-----|
| 플러그인 | vite-plugin-pwa |
| 설치 | PC: Chrome/Edge "앱으로 설치", 태블릿: 홈 화면 추가 |
| 오프라인 | 정적 자산 캐시 (App Shell), API는 온라인 필수 |
| 업데이트 | SW 업데이트 감지 → 사용자에게 새로고침 안내 |

---

## 9. 가정 (Assumptions)

| ID | 가정 | 영향 |
|----|------|------|
| ASM-UI-001 | MUI DataGrid 무료 버전 + Tanstack Table 조합으로 CRUD 테이블 커버 가능 | 유료 DataGrid Pro 불필요 |
| ASM-UI-002 | dxf-rs (WASM)가 DXF 2000~2018 파일을 안정적으로 파싱한다 | Build Phase 초기 검증 필요, fallback: dxf-parser |
| ASM-UI-003 | MapLibre GL JS로 300대 로봇 위치를 초당 10회 갱신해도 60fps 유지 가능 | GeoJSON batch 업데이트 + requestAnimationFrame 보간 |
| ASM-UI-004 | Redux Toolkit의 createListenerMiddleware로 WebSocket 이벤트 처리가 충분 | 배치 메시지(초당 3~10회) 기준 |

---

## 10. 미확정 사항 (Open Questions)

| ID | 항목 | 질문 | 상태 |
|----|------|------|------|
| OQ-UI-001 | 타일 피라미드 생성 | 서버사이드 (Python/Rust CLI) vs 클라이언트 WASM 렌더링 | Open |
| OQ-UI-002 | 레이아웃 편집기 draw 구현 | MapLibre draw plugin vs 커스텀 Canvas 구현 | Open |
| OQ-UI-003 | 모바일 주행 뷰 | 모바일 브라우저에서 수동 제어(조이스틱) UX 최적화 수준 | Deferred |
| OQ-UI-004 | DWG 지원 | Rust DWG 파서 실현 가능성 (현재 라이브러리 1개, 성숙도 낮음) | Deferred |

---

## 11. 관련 근거 / 출처 (Evidence & Sources)

| ID | 근거 | 출처 문서 | 비고 |
|----|------|----------|------|
| SRC-001 | 4개 뷰 구조, 뷰 전환 흐름 | INT-005, functional_spec.md S-CLI-01~03 | |
| SRC-002 | 레이아웃 편집기 요구사항 | requirement_spec.md CLI-LAY-001~009 | |
| SRC-003 | 관제 뷰 요구사항 | requirement_spec.md CLI-FLT-001~010 | |
| SRC-004 | 주행 뷰 요구사항 | requirement_spec.md CLI-ROB-001~007 | |
| SRC-005 | 분석 뷰 요구사항 | requirement_spec.md CLI-ANA-001~009 | |
| SRC-006 | REST/WebSocket 채널 명세 | interface_contract.md §5, §6 | |
| SRC-007 | Live Rewind (Redis XRANGE) | ADR-003 | |
| SRC-008 | WASM 공유 크레이트 | domain_model.md §6 | probe-world, probe-event |
| SRC-009 | 미확정 라이브러리 후보 | tech_stack.md 프론트엔드 섹션 | 본 문서에서 확정 |
