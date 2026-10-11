# Probe — 작업 현황 전수 스냅샷 (Work Status Snapshot)

> ⚠ **낡음(#288 확인)** — 마지막 재생성 = #136 · 덧붙임 #141. 지금 수치는 `task_registry.md` 가 정본이다(#288 집계 = Task 236 · 완료 143 · 진행 17 · 계획 70 · 취소/분해 6). 재생성은 다음 정리 때.
> **생성** 2026-08-05 (#136) · **생성자** AI · **원천** `intent_registry.md` · `milestone_registry.md` · `task_registry.md` · `project_state.md` §이월 백로그
> **성격** 파생 스냅샷(Log) — registry 가 SSOT 다. 수치가 어긋나면 registry 를 고치고 이 파일을 재생성한다.

---

## 1. 한눈에

| 축 | 전체 | 완료 | 진행 중 | 미착수 | 완료율 |
|---|---:|---:|---:|---:|---|
| **Intent** | 8 | — | 8 Approved | 0 | 전부 Approved (Build Phase) |
| **Milestone** | 13 | 5 | **3** | 5 | 38% |
| **TASK (유효)** | **185** | 109 | 4 | **72** | **59%** |
| **TASK (원장)** | **191** | 109 | 4 | 72 | Cancelled 4 · Decomposed 2 제외 |
| **이월 백로그** | **44행** = 유효 42(B1~B42) + 원안 2 | **6 완전 해소** + 1 TASK 승격(B21) | — | **35 트리거 대기** (부분 해소 7 포함) | 판정 규칙 = §8 |

**남은 작업 = TASK 76건**(미착수 72 + 진행 중 4) **+ 이월 트리거 대기 35건**(일부는 아래 TASK 와 중복 — §5 참조).

> **#141 갱신분** — 신설 **TASK-159~165**(7건, ADR-046 실행 + #140 결정 ①③④ + 시뮬 두 화면) · **MS-008 → In Progress**(상태 정정) · 이월 **B13 SW 절반 해소** · **B21 → TASK-164 승격**. 완료율이 61% → 59% 로 **내려간 것은 후퇴가 아니라 분모가 늘어난 것**이다.
>
> **이월 판정 규칙 정리 (#141 — 규칙을 실물에 맞췄다).** 적어 둔 규칙은 *"ID 에 취소선"* 이었고 실물은 *"항목명 취소선 + **해소(#NNN)**"* 이었다. **13행이 「해소」 문자열을 갖지만 그중 7행은 `⚡ 절반/부분 해소`로 잔여를 들고 있어 대기다**(B13·B11·B12·B31·B29·B37·B41). 완전 해소는 **6행**(B3·B24·B25·B30·B35·B36) — **#136 이 낸 「6 해소」가 그대로 맞았고 어긋난 것은 문장 쪽이었다.** 규칙 4종을 §8 에 표로 박았다.

---

## 2. Intent (8건 · 전부 Approved)

| Intent | 제목 | 우선순위 | 연결 Milestone (실제) | TASK<br>(유효) | 완료 | 잔여 | 진척 |
|---|---|---|---|---:|---:|---:|---|
| **INT-001** | Solution Management (기준정보, 솔루션 라이프사이클, OTA 관리) | Must | MS-003, MS-011 | 12 | 9 | 3 | `████████░░` 75% |
| **INT-002** | Probe Core Framework (World Model IR, Event Log, Clock, Deter… | Must | MS-001, MS-006 | 16 | 9 | 7 | `██████░░░░` 56% |
| **INT-003** | Robot Control & Simulation (Adapter Trait, Capability, Sim/Re… | Must | MS-002, MS-004, MS-006, MS-009, MS-010 | 78 | 53 | 25 | `███████░░░` 68% |
| **INT-004** | Fleet Management (Orchestrator, Traffic, Task Allocation) | Must | MS-004, MS-005 | 28 | 15 | 13 | `█████░░░░░` 54% |
| **INT-005** | Solution Client (WebAssembly + Web) | Should | MS-007 | 22 | 15 | 7 | `███████░░░` 68% |
| **INT-006** | SW Agent & OTA Deployment (안전 기반 업데이트 실행) | Should | MS-008 | 4 | 0 | 4 | `░░░░░░░░░░` 0% |
| **INT-007** | Host Simulation (상위 시스템 시뮬레이터) | Could | MS-008 | 3 | 1 | 2 | `███░░░░░░░` 33% |
| **INT-008** | Algorithm Ecosystem & Fidelity Progression (고급 로컬라이제이션, 센서 시뮬… | Could | MS-012, MS-013 | 12 | 0 | 12 | `░░░░░░░░░░` 0% |

> ⚠ `intent_registry.md` 의 **「관련 Milestone」 열은 실제와 어긋나 있다** — 위 표의 "실제" 열은 `milestone_registry.md` 기준으로 재계산한 값이다. §7 참조.

---

## 3. Milestone (13건)

| MS | 제목 | Intent | 상태 | TASK<br>(유효) | 완료 | 잔여 | 진척 | 의존 |
|---|---|---|---|---:|---:|---:|---|---|
| **MS-001** | Core Framework | INT-002 | ✅ Done | 8 | 8 | 0 | `██████████` 100% | 없음 |
| **MS-002** | Robot Adapter Layer | INT-003 | ✅ Done | 5 | 5 | 0 | `██████████` 100% | MS-001 |
| **MS-003** | Solution Server MVP | INT-001 | ✅ Done | 7 | 7 | 0 | `██████████` 100% | MS-001 |
| **MS-004** | Robot Control Enrichment | INT-003, INT-004 | 🔵 In Progress | 44 | 40 | 4 | `█████████░` 91% | MS-002 |
| **MS-005** | Fleet Server MVP | INT-004 | ✅ Done | 15 | 9 | 6 | `██████░░░░` 60% | MS-001, MS-004 |
| **MS-006** | Simulation & Replay | INT-002, INT-003 | ⬜ Planned | 9 | 2 | 7 | `██░░░░░░░░` 22% | MS-002, MS-004 |
| **MS-007** | Solution Client | INT-005 | 🔵 In Progress | 23 | 15 | 8 | `███████░░░` 65% | MS-003, MS-005 |
| **MS-008** | Agent, OTA & Host Sim | INT-006, INT-007 | ⬜ Planned | 7 | 1 | 6 | `█░░░░░░░░░` 14% | MS-003 |
| **MS-009** | Advanced Kinematics & Locomotion | INT-003 | ⬜ Planned | 13 | 0 | 13 | `░░░░░░░░░░` 0% | MS-004 |
| **MS-010** | Device & Attachment Framework | INT-003 | ✅ Done | 20 | 20 | 0 | `██████████` 100% | MS-004 |
| **MS-011** | External Integration Framework | INT-001~007 | ⬜ Planned | 14 | 1 | 13 | `█░░░░░░░░░` 7% | MS-005 |
| **MS-012** | Advanced Localization Algorithms | INT-008 | ⬜ Planned | 7 | 0 | 7 | `░░░░░░░░░░` 0% | MS-004 |
| **MS-013** | Sensor Simulation & Tier 3 | INT-008 | ⬜ Planned | 5 | 0 | 5 | `░░░░░░░░░░` 0% | MS-012 |

---

## 4. TASK 전수 (184건 원장)

> 정렬·필터용 원장. `상태` = ✅ Done / 🔵 In Progress / ⬜ Planned / ⛔ Cancelled / 🔀 Decomposed

> 위 §2·§3 의 `TASK(유효)` 열은 여기서 ⛔·🔀 를 뺀 수다 — **완료 + 잔여 = 유효** 로 검산된다.

| # | TASK | 제목 | MS | Intent | 담당 | 상태 | 세션 | 의존 |
|---:|---|---|---|---|---|---|---|---|
| 1 | **TASK-001** | Cargo workspace + .gitattributes + CI 매트릭스 세팅 | MS-001 | INT-002 | Forge | ✅ Done |  | 없음 |
| 2 | **TASK-002** | proto 정의 (gRPC 서비스 5개) | MS-001 | INT-002 | Forge | ✅ Done |  | TASK-001 |
| 3 | **TASK-003** | probe-world (IR 4-Layer, Zone, RouteGraph) | MS-001 | INT-002 | Forge | ✅ Done |  | TASK-001 |
| 4 | **TASK-004** | probe-event (ProbeEvent enum, EventLog, RunBundle) | MS-001 | INT-002 | Forge | ✅ Done |  | TASK-001 |
| 5 | **TASK-005** | probe-clock (SimClock, DeterminismLevel, Seeded RNG) | MS-001 | INT-002 | Forge | ✅ Done |  | TASK-001 |
| 6 | **TASK-006** | WASM 빌드 파이프라인 (probe-world, probe-event) | MS-001 | INT-002 | Forge | ✅ Done |  | TASK-003, TASK-004 |
| 7 | **TASK-007** | Core 크레이트 단위 테스트 | MS-001 | INT-002 | Forge | ✅ Done |  | TASK-003~005 |
| 8 | **TASK-008** | Core 크레이트 통합 테스트 | MS-001 | INT-002 | Sage | ✅ Done |  | TASK-007 |
| 9 | **TASK-009** | core/probe-adapter (RobotAdapter Port Trait, Capabilities… | MS-002 | INT-003 | Forge | ✅ Done |  | TASK-003~005 |
| 10 | **TASK-010** | adapters/probe-adapter-sim (Simulation Adapter 구현) | MS-002 | INT-003 | Forge | ✅ Done |  | TASK-009 |
| 11 | **TASK-011** | core/probe-robot (위치인식, 경로계획, 모터제어, 안전감지, WI 실행) | MS-002 | INT-003 | Forge | ✅ Done |  | TASK-009 |
| 12 | **TASK-012** | adapters/probe-adapter-vda5050 초안 | MS-002 | INT-003 | Forge | ✅ Done |  | TASK-009 |
| 13 | **TASK-013** | Adapter/Robot 단위 테스트 | MS-002 | INT-003 | Sage | ✅ Done |  | TASK-009~012 |
| 14 | **TASK-014** | PostgreSQL 스키마 마이그레이션 | MS-003 | INT-001 | Forge | ✅ Done | #067 | TASK-001 |
| 15 | **TASK-015** | REST API 구현 (기준정보 CRUD) | MS-003 | INT-001 | Forge | ✅ Done | #067 | TASK-002, TASK-014 |
| 16 | **TASK-016** | 솔루션 라이프사이클 (생성/시작/정지/Promotion Gate) | MS-003 | INT-001 | Forge | ✅ Done | #067 | TASK-015 |
| 17 | **TASK-017** | OTA API (패키지 업로드, 서명 검증, 배포 실행) | MS-003 | INT-001 | Forge | ✅ Done | #068 | TASK-015 |
| 18 | **TASK-018** | World Pack 생성 파이프라인 | MS-003 | INT-001 | Forge | ✅ Done | #068 | TASK-003, TASK-015 |
| 19 | **TASK-019** | Solution Server E2E 테스트 | MS-003 | INT-001 | Sage | ✅ Done | #068 | TASK-015~018 |
| 20 | **TASK-020** | Forward/Inverse Kinematics 전 타입 보강 (순기구학 + 포화 보상) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-011 |
| 21 | **TASK-021** | Mecanum 3축 속도 벡터 (Y축 strafing + 바퀴 위치 기반 omega) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-020 |
| 22 | **TASK-022** | DoubleSteer 좌표 분리 + ICC 곡선 주행 (6종 DriveMethod) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-020 |
| 23 | **TASK-023** | SingleSteer 편심 오프셋 + 조향 PID | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-020 |
| 24 | **TASK-024** | probe-math 유틸리티 크레이트 (각도 정규화, 좌표 변환, 교점 계산, IntegrateExac… | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-011 |
| 25 | **TASK-025** | DriveProfile 시스템 + DriveMethod/DriveCommand 열거형 | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-020 |
| 26 | **TASK-026** | 비대칭 가감속 + 도착 감속 (AdjustSpeed, ProportionalDeacceleration) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-025 |
| 27 | **TASK-027** | 안전 레벨별 속도 제한 (Emergency/Warning/Caution) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-025 |
| 28 | **TASK-027A** | S-curve (jerk-limited) 속도 프로필 — 고속 AGV 적재물 안전 | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-025, TASK-027 |
| 29 | **TASK-027B** | 조향 케이블 보호 + 3단계 readiness 설정화 | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-011 |
| 30 | **TASK-028** | 프로세스 아키텍처 (ControlThread + SafetyThread + AlgorithmThread… | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-011 |
| 31 | **TASK-029** | TraversalGrid + Layered Architecture (Static/Dynamic/Infl… | MS-004 | INT-004 | Forge | ✅ Done |  | TASK-003 |
| 32 | **TASK-030** | Cost-Aware A* Path Planner (SmacPlanner2D 스타일) | MS-004 | INT-004 | Forge | ✅ Done |  | TASK-029 |
| 33 | **TASK-030A** | TraversalGrid 롤링 윈도우 전환 (Local Costmap) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-029, TASK-030 |
| 34 | **TASK-031** | 경로 스무딩 (Circular Arc + Iterative Smoothing) | MS-004 | INT-004 | Forge | ✅ Done |  | TASK-024, TASK-030 |
| 35 | **TASK-032** | MPPI Local Planner + Cost Function 시스템 | MS-004 | INT-004 | Forge | ✅ Done |  | TASK-029, TASK-025 |
| 36 | **TASK-033** | Node-Link 그래프 + Node Step 슬라이딩 윈도우 (5-Node) | MS-004 | INT-004 | Forge | ✅ Done |  | TASK-003, TASK-024 |
| 37 | **TASK-034** | 센서 인터페이스 trait (LaserScanner, IMU) — 로컬라이제이션용 최소 인터페이스 | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-009 |
| 38 | **TASK-035** | 반사판 기반 로컬라이제이션 (삼각형 매칭, Motion Compensation) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-034, TASK-024 |
| 39 | **TASK-036** | LocalizationFusion 프레임워크 (다중 소스 선택/퓨전 구조) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-035 |
| 40 | **TASK-037** | 알람 시스템 (AlarmGrade 5단계 통합 + Debounce + AlarmManager + Pro… | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-011 |
| 41 | **TASK-038** | TransformTree (map→odom→base_link 프레임 체인) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-024 |
| 42 | **TASK-039** | 필터 크레이트 (ScalarFilter trait + Ewma/Lwma + PoseFilter + 각도… | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-024 |
| 43 | **TASK-040** | Hybrid A* Planner (Dubins/RS 모션 모델, 비홀로노믹 글로벌 플래너) | MS-004 | INT-004 | Forge | ⬜ Planned |  | TASK-029, TASK-030 |
| 44 | **TASK-041** | 드라이브 타입별 PathPlanner — 경로 추종 (Diff/Single/Double/Mecanum) | MS-004 | INT-003 | Forge | ⬜ Planned |  | TASK-020~023, TASK-031, TASK-033 |
| 45 | **TASK-042** | 2D LIO (라인 피처 + IMU 사전적분 + 비선형 최적화) | MS-012 | INT-008 | Forge | ⬜ Planned |  | TASK-034, TASK-039 |
| 46 | **TASK-043** | 3D LIO (2D LIO + 3D 포인트 클라우드 확장) | MS-012 | INT-008 | Forge | ⬜ Planned |  | TASK-042 |
| 47 | **TASK-044** | probe-orchestrator (Mission, Task DAG, Order — fleet 도메인) | MS-005 | INT-004 | Forge | ✅ Done | #069 | TASK-003~005, TASK-009 |
| 48 | **TASK-045** | Plugin Port Trait 정의 (Scheduler, Planner, Traffic) | MS-005 | INT-004 | Forge | ✅ Done | #069 | TASK-044 |
| 49 | **TASK-046** | plugins/strategies/orchestration/schedulers (TaskAllocati… | MS-005 | INT-004 | Forge | ✅ Done | #069 | TASK-045 |
| 50 | **TASK-047** | plugins/strategies/orchestration/routers (PathPlanning 참조… | MS-005 | INT-004 | Forge | ✅ Done | #069 | TASK-045 |
| 51 | **TASK-048** | plugins/strategies/orchestration/traffics (TrafficManagem… | MS-005 | INT-004 | Forge | ✅ Done | #069 | TASK-045 |
| 52 | **TASK-049** | Fleet Server 조립 (core + plugins + WebSocket) | MS-005 | INT-004 | Forge | ✅ Done | #071 | TASK-044~048 |
| 53 | **TASK-050** | Redis Stream 연동 (실시간 이벤트 팬아웃) | MS-005 | INT-004 | Forge | ✅ Done | #071 | TASK-049 |
| 54 | **TASK-051** | Fleet Server E2E 테스트 | MS-005 | INT-004 | Sage | ✅ Done | #073 | TASK-049, TASK-104 |
| 55 | **TASK-052** | Three-Tier 시뮬레이션 엔진 (SimulationFidelity Low/Medium/High, … | MS-006 | INT-003 | Forge | ⬜ Planned |  | TASK-010, TASK-011 |
| 56 | **TASK-053** | Event Log 3계층 파이프라인 (File → Redis → TimescaleDB) | MS-006 | INT-002 | Forge | ⬜ Planned |  | TASK-004, TASK-050 |
| 57 | **TASK-054** | Run Reproduction — RunBundle 재실행 (구 「Replay 엔진」) | MS-006 | INT-002 | Forge | ⬜ Planned |  | TASK-053 |
| 58 | **TASK-055** | Benchmark 비교 (Plugin 조합별 KPI) | MS-006 | INT-002 | Forge | ⬜ Planned |  | TASK-054 |
| 59 | **TASK-056** | Determinism 검증 테스트 (동일 seed → 동일 결과) | MS-006 | INT-002 | Sage | ⬜ Planned |  | TASK-052, TASK-054 |
| 60 | **TASK-057** | AppShell + 라우팅 + Redux Store 기본 구조 | MS-007 | INT-005 | Lux | ✅ Done | #076 | 없음 |
| 61 | **TASK-058** | 솔루션 관리 뷰 (CRUD 화면, 솔루션 라이프사이클) | MS-007 | INT-005 | Lux | 🔀 Decomposed |  | TASK-057, TASK-136 |
| 62 | **TASK-058A** | 공통 CRUD 프레임 + 기준정보 셸 | MS-007 | INT-005 | Lux | ✅ Done | #087 | TASK-057, TASK-136, TASK-141 |
| 63 | **TASK-058B** | 사용자 관리 뷰 | MS-007 | INT-005 | Lux | ✅ Done | #088 | TASK-058A |
| 64 | **TASK-058C** | 장비 / SW 패키지 뷰 | MS-007 | INT-005 | Lux | ✅ Done | #089 | TASK-058A |
| 65 | **TASK-058D** | 로봇 모델·인스턴스 / 페이로드 뷰 | MS-007 | INT-005 | Lux | ✅ Done | #090 | TASK-058A |
| 66 | **TASK-058E** | 솔루션 라이프사이클 뷰 | MS-007 | INT-005 | Lux + Forge | ✅ Done | #092 | TASK-058A, TASK-058B~D |
| 67 | **TASK-059** | 레이아웃 편집기 (CAD 임포트, Zone/Route 편집) | MS-007 | INT-005 | Lux | 🔵 In Progress | #107 | TASK-057, TASK-138 |
| 68 | **TASK-060** | 관제 뷰 (실시간 맵, KPI 대시보드, Live Rewind) | MS-007 | INT-005 | Lux + Forge | 🔵 In Progress | #109 | TASK-057, TASK-049 |
| 69 | **TASK-061** | 주행 뷰 (로봇 상태, 수동 제어, E-Stop) | MS-007 | INT-005 | Lux | ⬜ Planned |  | TASK-057, TASK-049 |
| 70 | **TASK-062** | 분석 뷰 (Replay, Benchmark, Event Log 검색) | MS-007 | INT-005 | Lux | ⬜ Planned |  | TASK-057, TASK-054 |
| 71 | **TASK-063** | WASM 통합 (probe-world, probe-event) | MS-007 | INT-005 | Lux | ⬜ Planned |  | TASK-006, TASK-057 |
| 72 | **TASK-064** | servers/agent (장치 등록, 헬스, OTA 실행) | MS-008 | INT-006 | Forge | ⬜ Planned |  | TASK-002, TASK-014, TASK-100 |
| 73 | **TASK-065** | OTA 배포 파이프라인 (Safety Check → Install → Health Check) | MS-008 | INT-006 | Forge | ⬜ Planned |  | TASK-017, TASK-064 |
| 74 | **TASK-066** | servers/order-sim (오더 시뮬레이션, 예약 기반 오더 발행, HostInterfacePo… | MS-008 | INT-007 | Forge | 🔵 In Progress | #123 | TASK-044, TASK-090A |
| 75 | **TASK-067** | Agent/HostSim E2E 테스트 | MS-008 | INT-007 | Sage | ⬜ Planned |  | TASK-064~066 |
| 76 | **TASK-068** | QuadSteer IK/FK — 4륜 독립 조향 + 4륜 독립 구동 | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-020~023 |
| 77 | **TASK-069** | WheelVelocities::QuadSteer (4×steering + 4×drive = 8채널) | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-068 |
| 78 | **TASK-070** | EccentricLift 기구학 — 편심축 회전 ↔ 높이 변환 | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-024 |
| 79 | **TASK-071** | PostureController — 4축 편심 → (z, pitch, roll) 자세 제어 | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-070 |
| 80 | **TASK-072** | 가변 휠베이스 + 장애물 극복 시퀀스 | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-071 |
| 81 | **TASK-073** | Quadruped 보행 모델 — 관절 기구학 (12-DOF 기본) | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-024 |
| 82 | **TASK-074** | 보행 패턴 생성기 (Gait Generator) — Walk/Trot/Gallop | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-073 |
| 83 | **TASK-075** | 지형 적응 발끝 궤적 (Foot Trajectory Planning) | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-073, TASK-074 |
| 84 | **TASK-076** | Quadruped 자세 안정화 (Balance Controller) | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-073 |
| 85 | **TASK-077** | Humanoid 상체+하체 관절 기구학 (20+ DOF) | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-073 |
| 86 | **TASK-078** | Bipedal 보행 (ZMP / Capture Point 기반) | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-077 |
| 87 | **TASK-079** | Manipulation 기구학 (양팔 작업 공간) | MS-009 | INT-003 | Forge | ⬜ Planned |  | TASK-077 |
| 88 | **TASK-080** | MS-009 통합 테스트 + FleetInterfacePort 연동 | MS-009 | INT-003 | Sage | ⬜ Planned |  | TASK-068~079 |
| 89 | **TASK-081** | DeviceInfo 공통 trait + Connectable lifecycle + VisionPort … | MS-010 | INT-003 | Forge | 🔀 Decomposed |  | TASK-034 |
| 90 | **TASK-081A** | DeviceInfo supertrait 흡수 (BmsPort / ContactorPort / Brake… | MS-010 | INT-003 | Forge | ✅ Done | #051 | TASK-101, TASK-102, TASK-089B |
| 91 | **TASK-081B** | VisionPort + IoMapPort 신규 정의 | MS-010 | INT-003 | Forge | ✅ Done | #053 | TASK-081A (Done), TASK-081C (Done) |
| 92 | **TASK-081C** | Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈 | MS-010 | INT-003 | Forge | ✅ Done | #052 | TASK-081A (Done), TASK-034 (Done) |
| 93 | **TASK-081D** | probe-device 크레이트 해체 (슬롯별 core 크레이트 분리) | MS-010 | INT-003 | Forge | ⛔ Cancelled |  | — |
| 94 | **TASK-082** | SensorUpdateTask (IoMap 폴링) + DeviceManager (Connectable … | MS-010 | INT-003 | Forge | ✅ Done | #063 | TASK-081A (Done), TASK-028 (Done) |
| 95 | **TASK-083** | JoystickThread RT 스레드 (10ms 전용) + JoystickPort | MS-010 | INT-003 | Forge | ✅ Done | #063 | TASK-081A (Done), TASK-082 (Done)… |
| 96 | **TASK-084** | AttachmentPort/ConveyorPort/LiftPort/GripperPort/Manipula… | MS-010 (Phase 2) | INT-003 | Forge | ✅ Done | #063 | TASK-081A (Done) |
| 97 | **TASK-085** | ControlRuntime\<T\> 일반화 (제네릭 골격 + AttachmentProfile 서브런타임) | MS-010 (Phase 2) | INT-003 | Forge | ✅ Done | #064 | TASK-084 (Done), TASK-028 |
| 98 | **TASK-086** | DeviceFactory + AlgoFactory (ModelConfig.toml → 동적 조립) | MS-010 (Phase 3) | INT-003 | Forge | ✅ Done | #064 | TASK-081~085, TASK-087 |
| 99 | **TASK-087** | 가상 디바이스 (리치 행동, 카테고리별 — 행동 not 물리) | MS-010 (Phase 3) | INT-003 | Forge | ✅ Done | #064 | TASK-081/084/085 |
| 100 | **TASK-088** | Robot Server 단일 바이너리 조립 (servers/robot + feature flag) | MS-010 (Phase 3) | INT-003 | Forge | ✅ Done | #064 | TASK-086, TASK-087 |
| 101 | **TASK-089** | RecordingTask (InfluxDB 시계열) + MaintenanceTask (SQLite 예지… | MS-010 | INT-003 | Forge | ✅ Done | #065 | TASK-082 |
| 102 | **TASK-089B** | BrakePort + power-logic 옵션 (Off-브레이크 / On-브레이크 fail-safe … | MS-010 | INT-003 | Forge | ✅ Done | #050 | TASK-102 (선례) |
| 103 | **TASK-090** | FleetInterfacePort 확장 (양방향 전체) | MS-011 | INT-004 | Forge | ⬜ Planned |  | TASK-009 |
| 104 | **TASK-090A** | HostInterfacePort (Fleet↔상위 시스템 오더 수신/상태 보고) | MS-011 | INT-004 | Forge | ⬜ Planned |  | TASK-090 |
| 105 | **TASK-091** | HmiRemotePort (주행 UI 통신, 현장 엔지니어용) | MS-011 | INT-003 | Forge | ⬜ Planned |  | TASK-090 |
| 106 | **TASK-092** | HmiPanelPort (물리 패널 / 터치 LCD / 더미) + 우선순위 규칙 | MS-011 | INT-003 | Forge | ⬜ Planned |  | TASK-091 |
| 107 | **TASK-093** | ServicePort 정의 + probe-service-opcua 참조 구현 | MS-011 | INT-001 | Forge | ⬜ Planned |  | TASK-090 |
| 108 | **TASK-094** | FacilityPort 정의 + probe-facility-door-plc 참조 구현 | MS-011 | INT-004 | Forge | ⬜ Planned |  | TASK-044 |
| 109 | **TASK-095** | 간이 상위 시스템: probe-mcs-builtin-simple + probe-wms-builtin-s… | MS-011 | INT-004 | Forge | ⬜ Planned |  | TASK-090A |
| 110 | **TASK-096** | 알고리즘 외부 제공 SDK (4 Tier: Rust / DynLib / WASM / gRPC) | MS-011 | INT-003 | Forge | ⬜ Planned |  | TASK-028 |
| 111 | **TASK-097** | VideoStreamPort (RTSP + WebRTC 온디맨드) | MS-011 | INT-003 | Forge | ⬜ Planned |  | 없음 |
| 112 | **TASK-098** | MS-011 통합 테스트 (통신/서비스/시설/영상 전체 플로우) | MS-011 | INT-001~007 | Sage | ⬜ Planned |  | TASK-090~098, TASK-111~112 |
| 113 | **TASK-099** | AlgorithmThread → tokio task 전환 확인/리팩터링 | MS-004 | INT-003 | Forge | ⬜ Planned |  | TASK-028 |
| 114 | **TASK-100** | probe-system (OS 모니터링 유틸: 정규화 지표 — CPU utilization/pressu… | MS-004 | INT-003 | Forge | ✅ Done |  | 없음 |
| 115 | **TASK-101** | BmsPort trait (SoC/SoH/전압/전류/셀 온도/보호 플래그 20+, Master/Slav… | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-034 |
| 116 | **TASK-102** | ContactorPort (Main/Charge contactor 이중화, 전원 릴레이 제어) | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-101 |
| 117 | **TASK-103** | BMS/Contactor → Safety Degrade + Charge/Health Demand Sig… | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-101, TASK-102, TASK-027 |
| 118 | **TASK-103R** | Safety Integration Test Scenarios 확장 (recovery / multi-ax… | MS-004 | INT-003 | Sage | ✅ Done | #049 | TASK-103, TASK-125 (Done) |
| 119 | **TASK-103S** | Safety Integration — Brake Binding (E-Stop/Critical·Emerg… | MS-010 | INT-003 | Forge | ✅ Done | #065 | TASK-089B, TASK-107 |
| 120 | **TASK-104** | ChargerPort + WirelessChargerPort trait + 충전 스케줄링 (Fleet … | MS-005 | INT-004 | Forge | ✅ Done | #072 | TASK-049, TASK-101 |
| 121 | **TASK-105** | 키오스크 뷰 (구역별 대형 스크린, 전체화면, 자동 새로고침) | MS-007 | INT-005 | Lux | ⬜ Planned |  | TASK-060 |
| 122 | **TASK-106** | 관제 라이브 뷰 (WebRTC 플레이어 컴포넌트, 온디맨드 영상) | MS-007 | INT-005 | Lux | ⬜ Planned |  | TASK-060, TASK-097 |
| 123 | **TASK-107** | Layer 1: Protective Stop/Power 행동 포트 (ProtectiveStopPort,… | MS-010 | INT-003 | Forge | ✅ Done | #055 | TASK-081A (Done) |
| 124 | **TASK-108** | Layer 1: Operational 행동 포트 (IdentificationPort, Indicator… | MS-010 | INT-003 | Forge | ✅ Done | #055 | TASK-081A (Done) |
| 125 | **TASK-109** | ValveControllerPort (유압 비례 밸브, CAN 기반 SetPoint/압력 제어) | MS-010 (Phase 2) | INT-003 | Forge | ✅ Done | #063 | TASK-084 (Done) |
| 126 | **TASK-110** | MS-010 통합 테스트 (Device/Attachment/Factory 전체 플로우) | MS-010 | INT-003 | Sage | ✅ Done | #065 | TASK-081~089 + 103S |
| 127 | **TASK-111** | MotorControlUnitPort (MCU CANOpen 다채널 — target RPM/positi… | MS-011 | INT-003 | Forge | ⬜ Planned |  | TASK-090 |
| 128 | **TASK-112** | CctvPort PTZ 제어 (Pan/Tilt/Zoom, Modbus TCP 서보) | MS-011 | INT-003 | Forge | ⬜ Planned |  | TASK-097 |
| 129 | **TASK-113** | FAST-LIO2 Plugin 통합 (ikd-tree, 실시간 포인트 맵) | MS-012 | INT-008 | Forge | ⬜ Planned |  | TASK-043 |
| 130 | **TASK-114** | Voxel-SLAM Plugin 평가 (완전 SLAM — 루프클로저 + relocalization 내장) | MS-012 | INT-008 | Forge | ⬜ Planned |  | TASK-113 |
| 131 | **TASK-115** | Relocalization 서비스 (맵 전환 + 퇴화 환경 복구) | MS-012 | INT-008 | Forge | ⬜ Planned |  | TASK-113 |
| 132 | **TASK-116** | MS-012 통합 테스트 | MS-012 | INT-008 | Sage | ⬜ Planned |  | TASK-113~115 |
| 133 | **TASK-117** | SensorSimPlugin trait 정의 + IdealLiDARSimPlugin | MS-013 | INT-008 | Forge | ⬜ Planned |  | TASK-034 |
| 134 | **TASK-118** | 레이캐스팅 엔진 (World Model IR → 이상적 포인트 클라우드) | MS-013 | INT-008 | Forge | ⬜ Planned |  | TASK-003, TASK-117 |
| 135 | **TASK-119** | 데이터 수집 프로토콜 + 학습 파이프라인 구조 | MS-013 | INT-008 | Forge | ⬜ Planned |  | TASK-118 |
| 136 | **TASK-120** | LivoxMID360SimPlugin (학습 기반 raydrop/intensity/noise) | MS-013 | INT-008 | Forge | ⬜ Planned |  | TASK-118, TASK-119 |
| 137 | **TASK-121** | MS-013 통합 테스트 (Tier 3 → FAST-LIO2 입력 검증) | MS-013 | INT-008 | Sage | ⬜ Planned |  | TASK-120, TASK-113 |
| 138 | **TASK-122** | 반사판 맵핑 도구 (Initial Mapping + Manual Mapping 워크플로우) | MS-007 | INT-003 | Lux | ⬜ Planned |  | TASK-035, TASK-059 |
| 139 | **TASK-123A** | Clippy Drift Cleanup — Phase A (Policy & Convention) | MS-004 | 전 Intent | Forge | ✅ Done |  | 없음 |
| 140 | **TASK-123B** | Clippy Drift Cleanup — Phase B (Workspace Auto-fix Pass) | MS-004 | 전 Intent | Forge | ✅ Done |  | TASK-123A |
| 141 | **TASK-123C** | Clippy Drift Cleanup — Phase C (probe-device + probe-math) | MS-004 | 전 Intent | Forge | ✅ Done |  | TASK-123A, TASK-123B (Done) |
| 142 | **TASK-123D** | Clippy Drift Cleanup — Phase D (probe-robot) | MS-004 | 전 Intent | Forge | ✅ Done |  | TASK-123A, TASK-123B, TASK-123C (… |
| 143 | **TASK-123E** | Clippy Drift Cleanup — Phase E (probe-localization-reflec… | MS-004 | 전 Intent | Forge | ✅ Done |  | TASK-123A, TASK-123B (Done) |
| 144 | **TASK-123F** | Clippy Drift Cleanup — Phase F (probe-navigation-hierarch… | MS-004 | 전 Intent | Forge | ✅ Done |  | TASK-123A, TASK-123B (Done) |
| 145 | **TASK-123G** | Clippy Drift Cleanup — Phase G (probe-tests + 나머지 작은 크레이트) | MS-004 | 전 Intent | Forge | ✅ Done |  | TASK-123A, TASK-123B (Done) |
| 146 | **TASK-123H** | Clippy Drift Cleanup — Phase H (Final Verification + CI G… | MS-004 | 전 Intent | Forge + Sage | ✅ Done |  | TASK-123A~G (Done) |
| 147 | **TASK-124** | probe-system I/O saturation 구현 (Linux `/proc/pressure/io`… | MS-004 | INT-003 | Forge | ✅ Done |  | TASK-100 (Done) |
| 148 | **TASK-125** | Thermal Safety Grade 독립 경로 (RSK-009) — SafetyMonitor 가 `b… | MS-004 | INT-003 | Forge + Sage | ✅ Done | #048 | TASK-103 (Done) |
| 149 | **TASK-126** | Knowledge Base 보류 인사이트 4건 승격 | — | 전 Intent | Forge | ✅ Done | #055 | — |
| 150 | **TASK-127A** | Deferred Decision Audit (cowork 전반 deferred/planned 결정 인벤… | MS-004 (Infra/Quality) | 전 Intent | Forge + Sage | ✅ Done | #058 | — |
| 151 | **TASK-127B** | Deferred Decision Resolution (인벤토리 기반 일괄 처리) | MS-004 (Infra/Quality) | 전 Intent | Forge | ⛔ Cancelled |  | TASK-127A (Done) |
| 152 | **TASK-127C** | Device Crate Architecture Hard Reset (F vs G 최종 + ADR-013… | MS-010 | INT-003 | Forge + Sage | ⛔ Cancelled |  | TASK-127A, TASK-127B |
| 153 | **TASK-127D** | TASK-086 DeviceFactory (긴급 스프린트 마무리) | MS-010 (Phase 3) | INT-003 | Forge | ⛔ Cancelled |  | TASK-127C, TASK-082, TASK-081A/B/… |
| 154 | **TASK-128** | Architecture Refactoring (룰북 결정 + ADR-001/004/006/013 har… | 전 Milestone (특히 MS-005/MS-010/MS-011 직접) | 전 Intent | Master + Forge + Sage | ✅ Done | #062 | — |
| 155 | **TASK-129** | SimulatorControlPort 정의 (Solution↔Simulator 관리 평면) — 솔루션 … | MS-006 | INT-002, INT-004 | Forge | ⬜ Planned |  | TASK-052, TASK-087, TASK-016 |
| 156 | **TASK-130** | probe-adapter-sim → 테스트 stub 정체성 정정 (de-sim) | MS-006 | INT-003 | Forge | ✅ Done | #117 | TASK-129 |
| 157 | **TASK-131** | JoyAxes amendment — 차량 의미축 → 원시 게임패드 축 (left/right stick … | MS-010 | INT-003 | Forge | ✅ Done | #063 | TASK-083 (Done) |
| 158 | **TASK-132** | probe-device-gamepad 드라이버 (gilrs — Xbox/PS/Switch 정규화 + d… | MS-010 | INT-003 | Forge | ✅ Done | #063 | TASK-131 (Done) |
| 159 | **TASK-133** | TeleopBinding — 모델별 입력 바인딩 프로파일 (키네마틱스×어태치먼트 → drive + At… | MS-010 | INT-003 | Forge | ✅ Done | #063 | TASK-131 (Done) |
| 160 | **TASK-134** | 고급 traffic 전략 (priority + 예약 lookahead + head-on 데드락 회피) | MS-005 (post-MVP) | INT-004 | Forge | ⬜ Planned |  | TASK-048, TASK-049 |
| 161 | **TASK-135** | 이동 중 재계획 + route progress 추적 (re-plan on block/world chan… | MS-005 (post-MVP) | INT-004 | Forge | ⬜ Planned |  | TASK-049, TASK-134 |
| 162 | **TASK-136** | Solution 서버 users + auth (MS-003 갭 클로저) | MS-003 | INT-001 | Forge | ✅ Done | #077 | TASK-015 |
| 163 | **TASK-137** | Solution 서버 work_instruction_packs + instruction_steps + … | MS-003→MS-007 | INT-001, INT-005 | Forge + Lux | ✅ Done | #095 | TASK-015, TASK-136 |
| 164 | **TASK-138** | 맵 엔진 비교 스파이크 (OpenLayers vs MapLibre, 비지리 CRS·초대형 CAD 타일·… | MS-007 | INT-005 | Lux | ✅ Done | #098 | 없음 |
| 165 | **TASK-139** | 결정론 회귀 테스트 — 동일 seed 2회 실행 → Event Log diff=0 CI 게이트 | MS-006 | INT-002 | Sage | ✅ Done | #104 | TASK-049 (Done) |
| 166 | **TASK-140** | clippy unwrap_used/expect_used 게이트 (비테스트 프로덕션 경로) | MS-004 | INT-002 | Forge | ⬜ Planned |  | 없음 |
| 167 | **TASK-141** | design_decisions §1~13 캐노니컬 반영 (ia_map/ui_spec/domain_mod… | MS-007 | INT-005, INT-001 | Master + Lux | ✅ Done | #087 | 없음 (ADR-020/021/022) |
| 168 | **TASK-142** | VDA5050 3.0 어댑터 실기능 (factsheet·zones·supportedZones·loads… | MS-006 (잠정) | INT-003 | Forge | ⬜ Planned |  | ADR-021, ADR-002A |
| 169 | **TASK-143** | Capability 정량 매칭 (Capacity/Attribute) — scheduler `parame… | MS-005 | INT-004 | Forge | ⬜ Planned |  | ADR-002A, TASK-142 |
| 170 | **TASK-144** | 크로스맵 미션 디스패치 결선 (ResourceLease{Elevator}·Pose.z/map_id) | MS-005 | INT-002, INT-004 | Forge | ⬜ Planned |  | ADR-022, TASK-141 |
| 171 | **TASK-145** | PayloadInstance task-completion 이벤트 갱신 | MS-005 | INT-001, INT-004 | Forge | ⬜ Planned |  | 없음 |
| 172 | **TASK-146** | 스텝 모델 그래프 확장 (분기·동기·보상) | MS-005 | INT-004 | Forge | ⬜ Planned |  | TASK-141, ADR-021 |
| 173 | **TASK-147** | CI Client 테스트 정식화 — vitest 브라우저(storybook) 프로젝트 CI 실행 | MS-007 | INT-005 | Lux/Forge | ✅ Done | #084 | 없음 |
| 174 | **TASK-148** | probe-runtime flaky 테스트 결정론화 — `safety_thread::brake_bind… | MS-004 | INT-003 | Forge | ✅ Done | #084 | 없음 |
| 175 | **TASK-149** | SW 패키지 서명 발급 도구 + 키 관리 절차 | MS-008 | INT-006 | Forge | ⬜ Planned |  | TASK-017 |
| 176 | **TASK-150** | 배포 개방성 설계 — 설치 매니페스트 규격 + 신뢰 모델 | MS-008 | INT-006 | Master + Forge | ⬜ Planned |  | TASK-064 |
| 177 | **TASK-151** | CI 액션 Node 20 deprecation 대응 (선제) | MS-007 | INT-005 | Forge | ✅ Done | #092 | 없음 |
| 178 | **TASK-152** | ports API 표면 경화 — semver 안정 약속(ADR-019 §4) 이행 장치 | MS-011 | INT-003, INT-004 | Forge | 🔵 In Progress | #104 | 없음 |
| 179 | **TASK-153** | Fleet 실시간 채널 계약화 — `FleetUpdate` 계약 편입 + 딥링크 배선 | MS-007 | INT-005, INT-004 | Lux + Forge | ✅ Done | #101 | 없음 |
| 180 | **TASK-154** | Solution 서버 백로그 스위프 — 쓰기 역할 티어 + seed_pose + 검증/성능 보강 | MS-007 | INT-005, INT-003 | Forge | ✅ Done | #102 | 없음 |
| 181 | **TASK-155** | 조직(Organization) 기준정보 뷰 — 풀스택 Pattern A | MS-007 | INT-005 | Forge + Lux | ✅ Done | #094 | 없음 |
| 182 | **TASK-156** | 로봇↔CAD 프레임 정합 (N-점 대응 SE(2) 강체변환) | MS-012 | INT-008 | Forge | ⬜ Planned |  | ADR-027, TASK-036 |
| 183 | **TASK-157** | 되감기 재생기 전환 — MCAP 세그먼트 녹화 + 서버 시킹 + 창 스트리밍 | MS-007 | INT-005 | Forge + Lux | ✅ Done | #134 | ADR-042 |
| 184 | **TASK-158** | 시뮬레이션 작업 도메인 — 예약 편집 + `SyncSimulation` | MS-008 | INT-007 | Forge + Lux | ✅ Done | #135 | ADR-043 (Accepted) |

---

## 5. 이월 백로그 (트리거 대기)

> `project_state.md` §이월 백로그 표의 축약. **원문·근거는 그 표가 SSOT** — 여기서는 존재와 트리거만 본다.
>
> ⚠ **#141 경위** — 그 표가 `0663d97`(#139 마감)의 R1 하베스트에 **통째로 딸려 나갔고** 두 세션 동안
> 없었다. #141 에서 `git show 0663d97^:…` 로 **전문 복원**했고, R1 규칙에 *"이 표는 하베스트 대상이
> 아니다"* 를 박았다. **이 §5 는 #136 시점 축약이라 그 뒤 항목(B40·B41·B42)이 없다** — 전수는
> 복원된 SSOT 를 본다. 이 스냅샷 재생성 시 함께 갱신된다(§8).

| ID | 항목 | 도래 트리거 | 상태 |
|---|---|---|---|
| **B1** | TASK-152 ⑤ — `advance` 거취 + async-native 전환 ADR | TASK-142(첫 실어댑터) 전 | ⏳ 대기 |
| **B2** | 실드라이버 전 묶음 | 첫 실드라이버/실어댑터 착수 전 — A2 인벤토리 트립와이어(#106)가 새 plugin 크레이트 추가 시 자동 발화해 이 묶음으로 안내(`core/prob… | ⏳ 대기 |
| **B3** | 해소(#109) | 관제 상세 세션 내 | ✅ 해소 |
| **B4** | ZoneTaxonomy 구 저장 태그(alias/변환/드롭 결정) | `load_world_model` 배선 시 | ⏳ 대기 |
| **B5** | TASK-146 모델 상세화(시각 DAG 등) + PackRef Approved 서버 검증 | 모델 상세화 착수 시 — #111 이 트리거 근처까지 왔다: 작업 템플릿 상세에 순차 스텝 체인(`mission_skeleton` 파생)을 붙였고, 시안이 … | ⏳ 대기 |
| **B13** | 장비 설치 유닛 · SW 배포 인스턴스 2-tier | ui_spec §3.1.1 이 각각 *서버 확장 시점* / *MS-008 Agent 연계* 로 명시 이월. #111 이 두 상세 패널에 왜 없는지를 표시해 … | ⚡ **SW 절반 해소 (#141, ADR-046)** — SW 배포 인스턴스는 `SwInstance` 로 계약을 얻었다(TASK-159). **잔여 = 설비 설치 유닛** → 여전히 **⏳ 대기** |
| **B6** | TASK-139 async 결정론 하네스 | MS-006 본격 착수 시 | ⏳ 대기 |
| **B7** | TASK-156 로봇↔CAD 프레임 정합 | MS-012 착수 시 | ⏳ 대기 |
| **B8** | PDF 배경 임포트 | Rust 네이티브 렌더러 부재 → 네이티브 라이브러리(pdfium 계열) 동봉 = 배포 형상 결정이 선행 | ⏳ 대기 |
| **B9** | 벽 통과 링크 검출 | 배경 구조 기하를 서버가 소비하게 될 때(현재 타일은 렌더 산출물뿐) | ⏳ 대기 |
| **B10** | 배경 자산 오브젝트 스토리지 이관 | 배포 형상 확정 시(ADR-028 B-3 기각·후속 여지) | ⏳ 대기 |
| **B11** | 관제 심화 묶음 | 관제 심화 후속 슬라이스 착수 시 | ⏳ 대기 |
| **B12** | 해소(#109) | scope 별 소비자 도래 시 | ⏳ 대기 |
| **B14** | 측위 프로파일 구현 (ADR-031) | 둘 중 먼저 오는 쪽 — ⓐ 시뮬레이터 측위 오차·누적 드리프트 모델 도입(Master 지적, #115): sim 이 접지 진실을 아는 것은 도메인의 제약이… | ⏳ 대기 |
| **B15** | TASK-134 고급 traffic + TASK-135 재계획 | Basic traffic 한계(head-on 데드락·우선순위 부재)가 운영/시뮬에서 실제로 도래하거나 MS-005 post-MVP 착수 지시 시 | ⏳ 대기 |
| **B16** | DTO 스키마 명명 통일 | 릴리즈 1.0.0 전 계약 정리 시(A8-원안 서버 확장 판단과 같은 자리) | ⏳ 대기 |
| **B19** | 관제 헤더 빈 자리 활용 — KPI 스트립 or 긴급 알람 전광판 | 알람 축이 실데이터를 갖거나 KPI 정의가 서면 | ⏳ 대기 |
| **B18** | 관제 설정(기어) 다이얼로그 | 레이어 토글이 아닌 표시 설정이 3개 이상 쌓일 때. 후보 = 라벨 표시 on/off · 시간 표기(로컬/sim) · 되감기 기본 배속·창 길이 · 좌표 표… | ⏳ 대기 |
| **B21** | 거부 5종은 세계·로봇 조작으로 만든다 | IA 4섹션(슬라이스 ②) 이후 · 로봇 시뮬(MS-006)과 같은 자리 | 🔼 **TASK 승격 (#141)** — **TASK-164 가상 환경 화면**(+ 로봇 쪽은 TASK-163). 이월이 아니라 계획된 작업이 됐다 |
| **B22** | 관제 되감기 배속 라벨 | 관제 화면 손질 라운드(#121 세부 3건과 같은 자리) | ⏳ 대기 |
| **B20** | 알람 발행자 부재 — `AlarmRaised` / `AlarmCleared` / `EmergencyTriggered` | 시뮬레이터 심화(고장·비상정지 시나리오) 또는 첫 실어댑터 — B2·B14 와 같은 자리 | ⏳ 대기 |
| **B23** | JWT 검증 3중복 → 공용 크레이트 추출 | 네 번째 소비자가 생기거나 비대칭 키 전환(ADR-029 §Consequences)이 올 때 — 셋일 때 추출하면 이득보다 이주 비용이 크다는 판단으로 #1… | ⏳ 대기 |
| **B24** | 「작업 템플릿」 ↔ 「작업양식」 어휘 드리프트 | ②-b2 착수 전 | ✅ 해소 |
| **B27** | 현장 발원 오더와 사람 게이트 인계 (Master #125 현장 지식) | 발행 모드 축(②-b2) 착수 시 또는 현장 단말 요구가 실제로 올 때 | ⏳ 대기 |
| **B28** | 동적 로봇 편입 경로 하나 + 입구 셋 — 제어 가능 집합 · 층간 위임 · 발견 (ADR-039 §범위 밖, #127 Master 현장 지식) | 복수 라이브(B11)·다층 현장 요구가 오거나, `SyncFleet` 구현(B12)이 제어 가능 축을 요구할 때. ⓓ 는 MS-008 Agent 축과 같은 … | ⏳ 대기 |
| **B31** | ⚡ ⓐ 해소(#130, ADR-041 Amendment) | 첫 고객 사이트 또는 인증서 수명이 실제로 문제가 될 때(가장 이른 신호 = 개발 인증서 397일 만료). ⓐ는 지금도 거의 공짜 | ⏳ 대기 |
| **B30** | Fleet gRPC 에 인증이 없다 | B29 착수 시 함께 · 또는 첫 고객 사이트/보안 검토가 먼저 올 때 | ✅ 해소 |
| **B29** | 제품 보안 / 사이버보안 규제 대응 — 기능이 아니라 시장 진입 조건 (Master #128) | HTTP 축이 정리되는 대로(Master #128) — 또는 배포 형상 확정(B10 과 같은 자리) · 첫 고객 사이트 · 인증 준비 착수 중 먼저 오는 쪽 | ⏳ 대기 |
| **B26** | 운반물 소재 판정 구현 (ADR-035 Accepted, #125 Master 승인) | 둘 중 먼저 — 슬라이스 ③(기한과 실패)이 짐의 소재를 요구할 때 · 첫 실어댑터(B2)가 `loads` 를 들고 올 때 | ⏳ 대기 |
| **B25** | `StatusUpdate` 왕복이 반쪽이다 | `PartiallyCompleted` 축 | ✅ 해소 |
| **B33** | 한 솔루션에서 시뮬레이션과 라이브는 양립하지 않는다 (Master #131 지시) | `Running(Live)` 로 이미 배타다(`entities/solutions.rs`). 없는 것은 개념이 아니라 그걸 읽는 쪽이다: ⓐ order-sim… | ⏳ 대기 |
| **B34** | 권한 모델 전면 재정립 — 전체 권한 표 (Master #131 지시: 지금 고민하지 않는다) | 개발 막바지 — 전 기능이 동작할 때 한 번에(Master 지시). 그 전까지 개별 판단으로 흩뿌리지 않는다 | ⏳ 대기 |
| **B32** | `CancelOrder` 는 모르는 오더도 받는다 — 어느 층도 판정하지 않는다 (#131 실측) | 실 MES/WMS 연동 또는 상위가 취소 결과를 되묻는 요구가 올 때 | ⏳ 대기 |
| **B35** | 해소(#134, ADR-042 Accepted · TASK-157 Done) | 다음 세션 = 구현 착수 | ✅ 해소 |
| **B36** | 기본 브랜치에 워크플로가 없다 — 그래서 ADR-040 의 차단 게이트가 한 번도 돈 적이 없다 | Master 지시 | ✅ 해소 |
| **B37** | AppShell 시안 구현 — 관제가 셸 시안 안에 있었다 (Master #132 지시) | ordersim | ⏳ 대기 |
| **B38** | 라이브 WS 프레임 경량화 — TASK-157 ⓪ 의 후신 (#134 진단 정정으로 분리) | 라이브 WS 전송이 실제 병목이 되거나(다로봇 현장), 프레임 계약을 여는 다른 작업이 올 때 | ⏳ 대기 |
| **B39** | 발행 자산에는 고아 회수가 없다 — janitor 가 staging 에만 있다 (#136 실측) | 개발 중 재축적이 눈에 띄거나 배포 형상 확정 시(B10 과 같은 자리) | ⏳ 대기 |
| **B17** | 2차 뎁스 시안 백로그 트리 | 해당 화면 착수 직전(JIT) | ⏳ 대기 |
| **B40** | 콘솔이 조용히 틀린 것 2건 — 관제 알람 스트립 React 중복 키 · `<h2>` 안 `h6` 중첩 | 관제 화면 손질 라운드(B22·#121 세부 3건과 같은 자리) | ⏳ 대기 |
| **B41** | 플러그인 경계가 라이선스 효력을 정한다 (ADR-045 후속) — ⚡ 절반 해소(#139) | B2 첫 실어댑터 착수 시 | ⏳ 대기 |
| **B42** | icon-map §9 — 네 화면의 MUI 이름이 아직 구현이 고른 것이다 | 디자인 확정 회신 | ⏳ 대기 |

> 위 3행은 **#141 에서 복원된 SSOT 를 보고 채운 것**이다(§5 는 #136 축약이라 비어 있었다).
> 원문은 `project_state.md` §이월 백로그 표.

---
## 6. 남은 작업과 우선순위

### 6.1 남은 69건은 네 전선으로 갈린다

| 전선 | Milestone | 잔여 | 성격 | 1.0.0 필수성 |
|---|---|---:|---|---|
| **① 지금 열린 전선** | MS-007(**11**) · MS-008(**7**) | **18** | 관제·클라이언트·오더 축 + **ADR-046 실행**(SW 3층·agent·소프트웨어 화면·솔루션 폼). 최근 10여 세션이 전부 여기 | **필수** — 제품의 얼굴 |
| **② 현장이 요구하는 잔여** | MS-004(4) · MS-005(**7**) · MS-011(13) | **24** | 경로계획·고급 traffic·외부 연동(MES/WMS·시설·HMI) + **주문 출처 선언**(TASK-161) | **대부분 필수** — 실사이트가 요구 |
| **③ 시뮬레이션 완성** | MS-006(**9**) | **9** | Three-Tier 엔진 · Event Log 3계층 · Replay · 결정론 + **가상 로봇·가상 환경 화면** | **부분** — 일부는 ADR-042 가 이미 덮었을 수 있음(§7-⑤) |
| **④ 미래 확장** | MS-009(13) · MS-012(7) · MS-013(5) | **25** | 4륜독립조향·4족·휴머노이드 / SLAM / 센서 시뮬 | **낮음** — INT-008 은 `Could`, MS-009 는 특수 기구 |

> **읽는 법**: ④가 남은 작업의 **33%(25/76)** 를 차지하지만, 그 전량이 `Could` Intent 이거나 특수 로봇 형상용이다. **1.0.0 범위를 ①+②로 잡으면 남은 것은 42건**이고, ③을 더하면 51건이다.
>
> **#141 이 바꾼 것** — ①이 14 → 18 로 늘었지만 **새 요구가 생긴 게 아니라 「없던 자리」가 이름을 얻은 것**이다(ADR-046 §Context ③: 기계 목록은 신설 대상이 아니라 이미 MS-008 이 들고 있었다). ③의 +2 도 마찬가지로 **B21 이 이월에서 TASK 로 승격**한 것이다.

### 6.2 실제 우선순위를 정하는 것은 MoSCoW 가 아니다

`intent_registry` 의 우선순위(`Must`/`Should`/`Could`)와 **실제 진행 순서가 어긋난다** — 예를 들어 `Could` 인 INT-007(Host Simulation)은 지금 가장 활발한 축이고(order-sim, TASK-066·ADR-043), `Must` 인 INT-003 의 MS-009 는 한 건도 시작되지 않았다.

이것은 결함이 아니라 **이 프로젝트가 다른 기계로 우선순위를 정하고 있다**는 뜻이다: 실제 순서는 `project_state.md` §이월 백로그의 **「도래 트리거」** 가 정한다. 32건의 대기 항목이 각자 조건을 들고 있고(*"복수 라이브가 설 때"*, *"첫 실어댑터가 올 때"*, *"배포 형상 확정 시"*), 조건이 충족된 것 중에서 Master 가 고른다. MoSCoW 는 **범위**를 말하고 트리거는 **순서**를 말한다.

### 6.3 지금 조건이 충족된 것들 (#136 기준)

`project_state.md` 다음 시작점이 후보로 든 것 + 이 스냅샷이 확인한 전제:

| 후보 | 무엇 | 전제 충족 근거 |
|---|---|---|
| **B11** 관제 심화 잔여 | 오더/미션 추가 다이얼로그 · 복수 라이브 · B37 맵 내부 시안 | 오더 축이 섰다(#135 ADR-043) — 다이얼로그가 발행할 대상이 존재 |
| **B21** 환경 결함 주입 | 거부 5종을 확률이 아니라 **원인**으로 만드는 조작 | 예약 편집 표면이 섰다(#135) — 편집이 원인을 만드는 경로 |
| **B15** 고급 traffic | TASK-134·135 (priority grant · lookahead · head-on · 재계획) | 오더 축 경합 부하 전제 충족 |
| **B33** 나머지 | 라이브에서 시뮬 차단의 남은 절반(화면 부재·Fleet 거부) | ⓐ는 #135 종결. **단 B27(수동 발행 대체 경로)이 먼저** — 아니면 기능 후퇴 |

### 6.4 시간축이 걸린 항목

| 시점 | 무엇 | 상태 |
|---|---|---|
| **2026-09-01** | CI 쿼터 리셋 | 첫 푸시는 `[skip ci]` 없이 — CI 가 아는 마지막 상태가 red(08-03 fmt)다 |
| **2026-09-01** | ADR-040 야간 스캔 **첫 발화** | ADR-044(#136)로 준비 완료 — 기본 브랜치가 `develop` |
| **2026-09-11** | **CRA 취약점 신고 의무 발효** | B29 슬라이스 1 완료(ADR-040). 잔여 = 제품 보안 연락처 — **공개 전환이 해소**(ADR-044) |
| **2027-01-20** | EU 기계류 규정 사이버보안 구속력 | C6(변조 증거 로그) 미확인 — B29 잔여 |
| **1.0.0** | `main` 첫 입주 또는 새 리포 | ADR-044 — 목적지 유보 |

### 6.5 MS-006 재계획안 (#136 코드 실사 — Master 질의 답)

§7-⑤가 "겹칠 수 있다"로 기록한 것을 **코드로 확증**했다. 결론부터: **TASK-053 은 하나가 아니라 셋이고, 세 계층의 운명이 각각 갈렸다.** 그래서 "재계획"의 형태는 수정이 아니라 **분해**다.

**실사로 확인된 현 형상**

| 계층 | 계획(TASK-053, ADR-003) | 실물 | 판정 |
|---|---|---|---|
| **File SSOT** | `fdatasync` append-only 이벤트 파일 | **없음**(워크스페이스 `fdatasync` 0건). MCAP 세그먼트가 이벤트+프레임을 시간순 파일로 남기지만 **24h 회전 삭제**라 SSOT 가 아니다 | **비어 있다** — 단 소비자가 바뀌었다(아래) |
| **Redis** | 실시간 팬아웃 + Live Rewind 원천 | 존재·배선됨. ADR-042 가 **라이브 꼬리 전용으로 축소 확정**(`REWIND_WINDOW_MIN` 은퇴) | **미완이 아니라 "끝났고 작아졌다"** |
| **TimescaleDB** | 이벤트 영구 인덱스 | **스키마 0건**(마이그레이션 28개 전량 Solution 도메인, `create_hypertable` 0회). 이미지는 떠 있으나 PostgreSQL 로만 쓰인다 | **비어 있다** — 대상 재정의 필요 |

**제안 — TASK-053 을 셋으로 가른다**

| 갈래 | 무엇 | 왜 이렇게 |
|---|---|---|
| **①「Redis 계층」→ 종결 처리** | 별도 작업 없이 **완료·축소**로 닫는다 | ADR-042 가 이미 결정했고 코드도 그 상태다. 미완으로 남겨 두면 매번 다시 조사하게 된다 |
| **②「File SSOT」→ 규제 축으로 이관** | 시뮬레이션 인프라가 아니라 **B29 의 C6(기계류 변조 증거 로그)** 자리로 옮긴다 | **진짜 소비자가 거기 있다.** EU 기계류 규정 2023/1230 이 *"정당한 개입과 부당한 개입 **모두**를 남기는 변조 증거 로그"* 를 요구하고(2027-01-20 구속력), B29 는 *"Fleet 의 운영자 개입이 그 수준으로 남는지 **미확인**"* 이라 이미 적어 뒀다. 회전 삭제되는 MCAP 으로는 이 요구를 못 채운다 — **감사 로그와 재생 매체는 다른 물건**이다 |
| **③「TimescaleDB」→ 대상 재정의 후 유지** | **프레임이 아니라 이벤트** 인덱스로 범위를 다시 적는다 | ADR-042 가 기각한 것은 *"프레임 적재"* 이지(*"프레임은 관계 질의 대상이 아니라 순차 재생 대상"*) **이벤트 인덱스는 기각한 적이 없다**. 분석 뷰(TASK-062 Event Log 검색)가 이 계층의 소비자다 |

**함께 손봐야 하는 것 — TASK-054 는 이름이 겹쳤다**

「Replay 엔진」이라는 말이 지금 **서로 다른 두 가지**를 가리킨다:

- **관제 되감기 재생**(과거 화면 다시 보기) — ADR-042 로 **완료**
- **시뮬레이션 재실행**(RunBundle 로 동일 결과 재현) — **미구현**. `RunBundle` 은 타입·serde 만 있고 저장·로드 경로가 0이며, gRPC `GetRunBundle`/`ListRunBundles` 는 *"Replay artifact (MS-006), not TASK-049"* 주석과 함께 미구현으로 서 있다

계획 문서를 그대로 두면 **"Replay 엔진은 이미 끝났다"로 오독될 위험이 실재**한다. → **개명 제안: TASK-054 = 「Run Reproduction — RunBundle 재실행」**. 범위 = RunBundle 영속화 + 그 두 gRPC 구현 + SimClock 재실행.

**덤으로 확인된 것 3건**

| | 내용 |
|---|---|
| **TASK-056(결정론 검증)은 실질 대부분 이미 섰다** | `servers/fleet/tests/determinism.rs`(TASK-139, #104 Done)가 동일 seed 2회 → UUID 정규화 후 **diff=0** 을 `cargo test --workspace` 상시 게이트로 걸고 있고, 그 과정에서 **실제 비결정 1건을 잡아 고쳤다**(`energy_tick` HashMap 순회 → 정렬). 남은 구멍은 **async 하네스(이월 B6, 트리거가 정확히 "MS-006 본격 착수 시")** 와 크로스-프로세스뿐 — **TASK-056 은 B6 로 흡수하고 종결**하는 편이 정직하다 |
| **TASK-129(SimulatorControlPort)는 형태를 다시 볼 자리가 생겼다** | ADR-017(2026-06-15) 이후 **ADR-043/TASK-158(#135)이 "Solution DB 를 설정 SSOT 로 두고 스냅샷+해시를 push" 하는 관용구를 order-sim 상대로 실증**했다. 새 포트를 신설할지, 이 관용구의 **두 번째 소비자**로 갈지가 계획 작성 시점엔 없던 선택지다 |
| **TASK-052(Three-Tier)는 껍데기만 선재** | `SimulationFidelity` enum 이 `core/probe-clock/src/types.rs` 에 있으나 **크레이트 밖 참조 0건**이고, 실제로 쓰이는 것은 `fidelity: u8` 정수다. 엔진 본체·로봇별 혼합 설정·`servers/simulation` 전부 없음. **범위 자체는 유효하고, 의존 화살표만 다시 그리면 된다**(053 이 흔들리므로) |

> **판단 유보**: 위는 제안이고 **MS-006 착수 시점 자체가 미정**이다. 지금 계획을 다시 쓰면 착수 때 또 바뀔 수 있으므로, **registry 에는 "재계획 필요"와 근거만 박아 두고** 실제 재작성은 착수 결정과 함께 하는 것을 권한다. 다만 **TASK-054 의 개명만은 지금 하는 편이 낫다** — 오독이 이미 가능한 상태이기 때문이다.

---

## 7. registry 실사에서 나온 것 (#136)

이 스냅샷을 만들며 원장을 전수 대조한 결과다. **①~④는 정정했고, ⑤~⑦은 기록만 한다.**

| # | 발견 | 처리 |
|---|---|---|
| ① | **`TASK-103S` 가 두 행으로 존재**했다 — 하나는 `Planned`(2026-04-24 #050 등록분), 하나는 `Done (#065)`. MS-010 문서·세션 기록 모두 Done 이 진실 | **✅ 정정** — stale 행 삭제(185→184행). 이 한 건이 잔여 집계를 1 부풀리고 있었다 |
| ② | **`TASK-081`(umbrella)이 `Planned`** 인데 하위 **081A·081B·081C 는 Done, 081D 는 Cancelled** — 분해가 끝난 우산이 미착수로 남아 있었다 | **✅ 정정** — `Decomposed (#051)`(TASK-058 선례) |
| ③ | **`intent_registry` 의 「관련 Milestone」이 세 항목 밀려 있었다** — INT-005 → MS-006(실제 **MS-007**) · INT-006 → MS-007(실제 **MS-008**) · INT-007 → MS-007(실제 **MS-008**). INT-001·002·003·004 도 실제 연결 대비 누락 | **✅ 정정** — `milestone_registry` 기준으로 재작성 |
| ④ | **`intent_registry` §활성 Intent 요약이 오래 멈춰** 있었다 — *"INT-001, INT-002 (Draft) / Approved 전환 대기"* 인데 표는 8건 전부 Approved | **✅ 정정** |
| ⑤ | **MS-006 의 잔여가 ADR-042 와 겹친다 — 코드로 확증(#136)**. TASK-053 의 세 계층 운명이 갈렸다: Redis 는 **끝났고 작아졌으며**(라이브 꼬리 전용), File SSOT 는 **없고**(`fdatasync` 0건 — MCAP 은 24h 회전 삭제라 SSOT 가 아니다), TimescaleDB 는 **스키마 0건**(마이그레이션 28개 전량 Solution 도메인). 또 **「Replay」라는 말이 두 가지를 가리키게 됐다** — 관제 되감기(ADR-042 로 완료) vs RunBundle 재실행(타입만 있고 gRPC 는 미구현) | **✅ 부분 정정 + ⏳ 재계획안 제시** — 오독을 막는 **TASK-054 개명은 즉시 반영**, 계층 분해·이관은 **§6.5 제안**으로 두고 착수 결정과 함께(MS-006 착수 시점 자체가 미정) |
| ⑥ | **MS-005 는 `Done (9/9)` 인데 잔여 6건**(TASK-134·135·143~146) — Done 은 **MVP 범위**이고 나머지는 post-MVP 인데, 표기가 그 사실을 말하지 않아 오독을 부른다 | **✅ 정정** — 「관련 Task」를 **MVP**(044~051+104) / **post-MVP**(134~135+143~146)로 갈라 적었다 |
| ⑦ | **MS-011 은 `Planned` 인데 TASK-128 은 Done, TASK-152 는 부분 완료** | ⏳ 모순 아님 — TASK-128(아키텍처 리팩터링)은 전 Milestone 대상이라 MS-011 태그가 대표값일 뿐이다. 상태 자체는 정확 |
| ⑧ | **`milestone_registry` 「관련 Task」 8건이 실제보다 좁았다** — MS-003·004·005·006·007·008·010·011. TASK 가 나중에 붙는 동안 선언이 따라가지 않았다(**유령 0건 · 전부 누락 방향**이라 틀린 게 아니라 뒤처진 것) | **✅ 정정** — 실제 태그로 재작성, **13/13 정합** |
| ⑨ | **`project_state` 「활성 Task 요약」에 Done/Cancelled 11행이 쌓여** 있었다(규칙 = *"바로 재개할 것 1~3개"*). 그중 **`TASK-058A` 는 원장이 `Done` 인데 이 표만 `Review — Sage 리뷰 대기`** 로 멈춰 있었다 | **✅ 정정** — 진행 중 4 + 다음 후보 1 로 재작성. 원문 11행은 `state_archive.md` 로 이관 |
| ⑩ | **R1 하베스트가 밀려 있었다** — 한 줄 상태에 #113~#091 아홉 블록이 남아 있었다(규칙 = 최근 3세션 본문 유지) | **✅ 정정** — `state_archive.md` `#136 정리 이관분` 으로 원문 이관(project_state 482 → 451줄) |

> **패턴**: ①~④·⑥·⑧~⑩은 모두 *"선언은 있는데 실물과 어긋난 자리"* 다 — #128·#129·#130·#131·B36(#136)이 코드·CI 에서 반복한 것과 **같은 형태가 문서 층에서 나온 것**이다. 공통 원인도 같다: **쓰는 사람과 읽는 사람이 다른 문서를 본다.** 원장이 커질수록 이 대조는 주기적으로 필요하고, 이 스냅샷이 그 대조를 재현 가능하게 만든다(§8).

---

## 8. 재생성 방법

이 파일은 파생 산출물이다. registry 를 고친 뒤 다시 만들려면:

```bash
# 파서 + 렌더러는 세션 scratchpad 에 있다(휘발). 재생성 시 재작성하거나,
# registry 4종을 읽어 같은 열 구성으로 다시 집계한다.
#   원천: .cowork/02_project_definition/intent_registry.md
#         .cowork/04_implementation/milestone_registry.md
#         .cowork/04_implementation/task_registry.md
#         .cowork/06_evolution/project_state.md  (§이월 백로그)
```

**집계 규칙**(재현을 위해 명시):

- `유효 TASK` = 원장 − `Cancelled` − `Decomposed`. 완료율의 분모는 이 값이다.
- 상태 정규화: `Cancelled` → `Decomposed` → `In Progress` → **행 머리에 슬라이스 기호가 붙은 부분완료**(`①~④ Done … ⑤ 이월`) → `Done` → `Review` → `Planned` 순으로 판정. *"Done … — 잔여(per-MS): …"* 같은 후속 메모는 **Done** 이다.
- Milestone 귀속은 `관련 Milestone` 열의 **마지막** `MS-NNN`(예: `MS-003→MS-007` 은 MS-007).
- **이월 백로그 판정 규칙 (#141 개정 — 규칙이 실물과 어긋나 있었다).** 종전 규칙은 *"ID 에 취소선(`~~`)이 있는 행"* 이었으나 실제 표기는 **항목명(2열)에 취소선 + `**해소(#NNN)**`** 으로 갈렸다(ID 취소선은 #109 무렵의 옛 표기이며 **같은 뜻**). 넷으로 판정한다:

  | 표기 | 뜻 | 집계 |
  |---|---|---|
  | 항목명 `~~취소선~~` + `**해소(#NNN)**` (또는 ID 취소선) | **완전 해소** — 잔여 없음 | 해소 |
  | `⚡ … 절반/부분/ⓐ 해소` | **부분 해소** — 잔여가 있다 | **대기**(해소 아님) |
  | `🔼 TASK 승격` | TASK 원장으로 이동 | 대기에서 빠지되 해소도 아님 |
  | 표기 없음 | 트리거 대기 | 대기 |

  `*-원안` 행은 해소분의 원문 보존이므로 **집계에서 제외**한다.
  ⚠ **부분 해소를 해소로 세면 안 된다** — 「해소」 문자열만 세면 13행이지만 그중 7행은 잔여를 들고 있다. #136 이 낸 「6 해소」는 이 규칙을 이미 쓰고 있었고, 어긋난 것은 **적어 둔 문장 쪽**이었다.
