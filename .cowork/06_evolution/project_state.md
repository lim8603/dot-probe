# 프로젝트 상태 (Project State)

> 공유 상태 인덱스 — 다음 세션의 AI가 가장 먼저 읽는 프로젝트 현재 상태 요약

---

## 현재 상태 요약

### 핵심 필드

| 항목 | 내용 |
|------|------|
| 프로젝트 | Probe |
| 프로젝트 유형 | Greenfield(신규) |
| 팀 구성 | 확정팀 |
| 팀 규모 | 소규모(1인 + AI 3역할) |
| 협업 모드 | Active(Task 할당 완료) |
| 현재 Phase | Build |
| 활성 Intent | INT-001 ~ INT-008 (Approved) |
| 활성 Milestone | MS-004 (Robot Control Enrichment) — In Progress |
| 활성 Task | TASK-034 Done, 다음: TASK-035 (반사판 로컬라이제이션) 또는 TASK-014 (PostgreSQL) |
| 상태 | Green |
| 대화 언어 | 한국어 |
| 작업 문서 언어 | 한국어 |
| 공식 산출물 문서 언어 | 한국어 |
| 마지막 갱신일 | 2026-04-09 |
| 마지막 갱신자 | AI |
| 참조 세션 로그 | (논의 세션, 로그 미생성) |
| 팀 구성 | Master(lim8603) + Forge(Backend) + Lux(Frontend) + Sage(Reviewer) |
| 팀 구성 | Master(lim8603) + Forge(Backend) + Lux(Frontend) + Sage(Reviewer) |

- `프로젝트 유형`: `Greenfield(신규)` / `Brownfield(기존)`
- `팀 구성`: `1인` / `확정팀` / `사전배분`
- `팀 규모`: `1인` / `소규모(2~5)` / `중규모(6~15)` / `대규모(16+)`
- `협업 모드`: `Inactive(준비 중)` / `Active(Task 할당 완료)`
- `현재 Phase`: `Define` / `Design` / `Build` / `Verify` / `Evolve` / `Deliver`
- `상태`: `Green` / `Yellow` / `Red`
- `활성 Intent`, `활성 Milestone`, `활성 Task`는 현재 실제 ID를 적고, 없으면 `없음`으로 적는다.
- `마지막 갱신자`: `Human` / `AI`
- `참조 세션 로그`: 최신 `session_YYYY-MM-DD_NNN.md`

### 한 줄 상태
> 현재 프로젝트 상태를 한두 문장으로만 요약한다.

**Build Phase 진행 중.** MS-004 Phase 4 진행 중 (TASK-034 Done), 574 tests. INT-008 신설 (Algorithm Ecosystem), MS-012/013 추가, 확장번호 정규화 완료. 다음: TASK-035 (반사판 로컬라이제이션) 또는 MS-003 (서버).

### 현재 작업 스트림
> 핵심 작업 스트림만 3~5줄 이내로 유지한다.

- **��구조 재편 (2026-04-09)**: INT-008 신설, MS-012/013 추가, 확장번호 정규화 (14건 → TASK-099~121)
- **MS-004** Phase 4 진행 중: TASK-035 (반사판 로컬라이제이션) 다음
- **MS-010** 2-Layer Device 재구조화 — Layer 1 행동 포트 5종 (TASK-107/108)
- **MS-006** Three-Tier 시뮬레이션 모델 반영 — Tier 1/2 구현, Tier 3 slot만 정의
- MS-003과 MS-004는 **병렬 진행 가능**

---

## 활성 Task 요약
> 현재 바로 재개할 Task만 1~3개 남기고, 상세 배경은 목록 문서 / Task 문서 / 세션 로그에 둔다.

| Task ID | 제목 | 담당 | 상태 | 마지막 갱신일 | 다음 액션 |
|---------|------|------|------|---------------|-----------|
| 없음 | - | - | - | - | - |

- `상태` 값은 `Planned` / `In Progress` / `Review` / `Done`을 사용한다.
- `담당`, `상태`, `마지막 갱신일`, `다음 액션`은 `task_registry.md` / `tasks/TASK-*.md`와 같은 의미로 유지한다.

---

## 다음 시작점
> 다음 세션이 바로 시작할 수 있도록 1~3개 우선 행동만 남긴다.

1. MS-004 Phase 4: **TASK-035** (반사판 기반 로컬라이제이션 — 삼각형 매칭, Motion Compensation)
2. MS-004 Phase 4: **TASK-036** (SBRH 하이브리드 — 반사판+SLAM + Dynamic TF)
3. MS-003 병렬: **TASK-014** (PostgreSQL 스키마 마이그레이션)

---

## AI 핸드오프 메모
> 다음 세션이 바로 이어받는 데 필요한 핵심만 2~5줄로 남긴다.

- **논의 세션 (2026-04-09)**: INT-008 신설, MS-012/013 추가, 확장번호 정규화 14건 (TASK-099~112), 신규 TASK 9건 (113~121)
- MS-004 Phase 7 제거 → TASK-042/043 MS-012 이관. MS-004는 6 Phase로 축소
- MS-006 Three-Tier 반영 (TASK-052 내용 변경), MS-010 2-Layer Device 재구조화 (TASK-107/108 신설)
- ADR-011 (LocalizationPort: PoseQuality+CovarianceProvider), ADR-012 (2-Layer Device) 확정
- nav_ref §1.5 Lifelong Map Management 6개 운영 레이어 미래 범위로 MS-012에 기록
- probe-world IR ↔ nav_ref 맵 아티팩트 체인 ~70% 호환 확인 (Occupancy Grid, Docking Template 미구현)
- 다음: TASK-035 (반사판 로컬라이제이션) → TASK-036 (SBRH)

---

## Human 확인 필요 사항
> 열린 항목만 유지하고, 해결된 이력은 세션 로그나 관련 기준 문서에 남긴다.

| ID | 항목 | 우선순위 | 관련 문서 | 상태 |
|----|------|---------|----------|------|
| 없음 | - | - | - | - |

- `우선순위`: `High` / `Medium` / `Low`
- `상태`: `Open` / `Resolved` / `Deferred`

---

## 주요 리스크 / 주의사항
> 현재 영향이 있는 리스크 위주로 유지하고, 닫힌 리스크의 상세 이력은 별도 기준 문서에 남긴다.

| ID | 내용 | 대응 상태 | 비고 |
|----|------|-----------|------|
| 없음 | - | - | - |

- `대응 상태`: `Open` / `Mitigating` / `Closed`

---

## 최근 승인된 결정

| ID | 결정 | 근거 문서 | 날짜 |
|----|------|-----------|------|
| ADR-001 | RobotAdapter Trait dispatch/interrupt 이원 구조 | `adrs/ADR-001_RobotAdapter_Trait_API_Redesign.md` | 2026-03-30 |
| ADR-002 | Capability 동적 HashSet + Well-Known 상수 | `adrs/ADR-002_Capability_Dynamic_Set_Model.md` | 2026-03-30 |
| ADR-003 | Event Log 저장 파이프라인 — File + Redis + TimescaleDB 3계층 | `adrs/ADR-003_EventLog_Storage_Pipeline.md` | 2026-04-03 |
| ADR-004 | Hexagonal Architecture + DDD + Event Sourcing 하이브리드 | `adrs/ADR-004_Hexagonal_Architecture.md` | 2026-04-04 |
| ADR-005 | ISO 3691-4 기반 안전 속도 제한 — factor + absolute cap 이중 제한 | `adrs/ADR-005_Safety_Speed_Limit_ISO3691-4.md` | 2026-04-05 |
| ADR-006 | Robot Port Architecture — 전체 시스템 플러그인 설계 | `adrs/ADR-006_Robot_Port_Architecture.md` | 2026-04-06 |
| ADR-007 | 경로 계획 알고리즘 선택 — Cost-Aware A* 우선, Hybrid A* 후속 | `adrs/ADR-007_Path_Planning_Algorithm_Selection.md` | 2026-04-07 |
| ADR-008 | TraversalGrid Local Costmap 전환 | `adrs/ADR-008_Global_Local_Costmap_Separation.md` | 2026-04-07 |
| ADR-009 | 3-Tier Navigation Architecture | `adrs/ADR-009_Three_Tier_Navigation_Architecture.md` | 2026-04-07 |
| ADR-010 | MPPI 로컬 플래너 알고리즘 선택 (DWA 대체) | `adrs/ADR-010_MPPI_Local_Planner_Selection.md` | 2026-04-08 |
| ADR-011 | LocalizationPort 계약 — PoseQuality 필수 + CovarianceProvider 선택 | `adrs/ADR-011_LocalizationPort_Contract.md` | 2026-04-09 |
| ADR-012 | 2-Layer Device 추상화 — 행동 계약 + 하드웨어 확장 | `adrs/ADR-012_Two_Layer_Device_Abstraction.md` | 2026-04-09 |

---

## 최근 변경 파일 / 산출물
> 최근 핵심 변경만 짧게 남기고, 장기 이력은 세션 로그에 누적한다.

| 파일 | 변경 요약 | 관련 작업 |
|------|----------|----------|
| `core/probe-robot/src/kinematics.rs` (신규) | ForwardKinematics trait + 4 구현체, 편심 오프셋, ICC | TASK-020~023 |
| `core/probe-robot/src/motion.rs` | VelocityShaper, 4사분면 ramp, arrival_speed_limit, apply_arrival_limit | TASK-025~026 |
| `core/probe-robot/src/safety.rs` | SafetySpeedLimit (ISO 3691-4), 4단계 AlarmGrade, 이중 속도 제한 | TASK-027 |
| `core/probe-robot/src/types.rs` | AlarmGrade Emergency/Caution 추가, VelocityCommand scaled/clamped | TASK-027 |
| `core/probe-device/` (신규 크레이트) | 센서 타입 + Port traits + Stubs + MountingPosition, 25 tests | TASK-034, 크레이트 분리 |
| `core/probe-robot/src/types.rs` | 센서 타입 → probe-device re-export | TASK-034 |
| `docs/research/sensor_interface_survey.md` (신규) | 5종 스캐너 + IMU Capability + 센서 상태 관리 리서치 | TASK-034 |
| `core/probe-math/` (신규 크레이트) | angle, coord, distance, geometry, odometry 유틸 | TASK-024 |
| `core/probe-robot/src/port.rs` (신규) | LocalizationPort, NavigationPort, PerceptionPort trait + Stub 3종 | TASK-028 |
| `core/probe-runtime/` (신규 크레이트) | 프로세스 아키텍처: 6스레드 + Supervisor + AsyncBridge | TASK-028 |
| `core/probe-robot/src/traversal.rs` (신규) | TraversalGrid + 3 Layer (Static/Dynamic/Inflation), 19 tests | TASK-029 |
| `core/probe-robot/src/types.rs` | traversal_cost 상수, GridMetadata, ObstaclePoint 추가 | TASK-029 |
| `core/probe-robot/src/astar.rs` (신규) | AStarPlanner, Cost-Aware A* 8방향 탐색, 26 tests | TASK-030 |
| `core/probe-robot/src/smoother.rs` (신규) | PathSmoother, Circular Arc + Iterative Smoothing, 16 tests | TASK-031 |
| `core/probe-robot/src/types.rs` | Pose, RobotVelocity, DoubleSteerMode, DriveMethod, DriveProfile | TASK-020~025 |
| `core/probe-robot/src/motor.rs` | SteeringServo PID, axle_ik, 편심 IK, Mecanum 3축 | TASK-020~023 |
| `core/probe-robot/src/localization.rs` | Exact 원호 적분, 휠 속도 직접 입력 | TASK-020 |
| `core/probe-robot/src/planner.rs` | KinematicsModel 인지, Mecanum lateral, 도착 감속 통합 | TASK-021, 026 |
| `core/probe-robot/src/runtime.rs` | FK+VelocityShaper+SteeringServo tick 파이프라인 | TASK-020~025 |
| `core/probe-tests/src/kinematics_integration.rs` (신규) | 15 통합 테스트 | TASK-020~022 |

---

## 활성 산출물
> 활성 상태인 항목만 유지하고, 상세 내용은 목록 문서에서 우선 찾은 뒤 필요 시 상세 문서를 본다.

| 유형 | ID | 제목 | 상태 | 비고 |
|------|----|------|------|------|
| Intent | INT-001 | Solution Management (기준정보, 솔루션 라이프사이클, OTA 관리) | Approved | 승인 완료 |
| Intent | INT-002 | Probe Core Framework (World Model IR, Event Log, Clock, Determinism) | Approved | 승인 완료 |
| Intent | INT-003 | Robot Control & Simulation (Adapter Trait, Capability, Sim/Real) | Approved | 승인 완료 |
| Intent | INT-004 | Fleet Management (Orchestrator, Traffic, Task Allocation) | Approved | 승인 완료 |
| Intent | INT-005 | Solution Client (WebAssembly + Web) | Approved | 승인 완료 |
| Intent | INT-006 | SW Agent & OTA Deployment | Approved | 승인 완료 |
| Intent | INT-007 | Order Simulation (MES/MCS Simulator) | Approved | 승인 완료 |
| Milestone | MS-001 | Core Framework | Done | TASK-001~008, 120 tests |
| Milestone | MS-002 | Robot Adapter Layer | Done | TASK-009~013, 272 tests |
| Milestone | MS-003 | Solution Server MVP | Planned | MS-001 의존 |
| Milestone | MS-004 | Robot Control Enrichment | In Progress | 6 Phase, Phase 4 진행 중, TASK-020~041 + 099~103 |
| Milestone | MS-005 | Fleet Server MVP | Planned | MS-001, MS-004 의존, TASK-044~051 + 104 |
| Milestone | MS-006 | Simulation & Replay | Planned | MS-002, MS-004 의존, TASK-052~056 |
| Milestone | MS-007 | Solution Client | Planned | MS-003, MS-005 의존, TASK-057~063 + 105~106 |
| Milestone | MS-008 | Agent, OTA & Order Sim | Planned | MS-003 의존, TASK-064~067 |
| Milestone | MS-009 | Advanced Kinematics & Locomotion | Planned | MS-004 의존, TASK-068~080 (QuadSteer/MobED, Quadruped, Humanoid) |
| Milestone | MS-010 | Device & Attachment Framework | Planned | MS-004 의존, TASK-081~089 + 107~110 (2-Layer 재구조화) |
| Milestone | MS-011 | External Integration Framework | Planned | MS-005 의존, TASK-090~098 + 111~112 |
| Milestone | MS-012 | Advanced Localization Algorithms | Planned | MS-004 의존, TASK-042~043 + 113~116 (INT-008) |
| Milestone | MS-013 | Sensor Simulation & Tier 3 | Planned | MS-012 의존, TASK-117~121 (INT-008) |

- `Intent`: `Draft` / `Approved` / `Superseded` / `Split` / `Closed`
- `Milestone`: `Planned` / `In Progress` / `Review` / `Done`
- `User Story`: `Draft` / `Approved` / `Implemented`
- `Task`: `Planned` / `In Progress` / `Review` / `Done`

---

## 컨텍스트 로딩 가이드 (Context Loading Guide)

### 핵심 규칙

- 항상 로드: 이 문서(`project_state.md`), `02_project_definition/deliverable_plan.md`, `members/<이름>/workspace/my_state.md` (1인 프로젝트도 동일 경로), 최신 세션 로그
- 팀 프로젝트에서는 `members/team_board.md`도 함께 로드한다.
- 현재 Phase 관련 목록 문서를 먼저 읽고, 필요한 기준 본문과 상세 문서를 추가한다.
- `templates/`, `imported_context/`, 오래된 세션 로그는 기본적으로 로드하지 않는다.
- `cowork.md`, `session_protocol.md` 등 규칙 문서는 첫 세션 숙지 후 필요할 때만 관련 섹션을 참조한다.
- imported context는 필요한 사실을 추출해 기준 문서에 반영한 뒤 보조 근거로만 활용한다.

### 권장 로딩 순서

1. `project_state.md` -> `deliverable_plan.md`
2. `members/<이름>/workspace/my_state.md` + 최신 세션 로그
3. 현재 Phase 관련 목록 문서 / 기준 본문
4. 필요한 상세 문서 (`INT-*`, `MS-*`, `TASK-*`, `ADR-*`)

### 단계별 로딩 맵 (Phase Map)

| Phase | 즉시 로드 | 필요 시 참조 |
|-------|----------|-------------|
| **Define** | `02_project_definition/intent_registry.md`, `02_project_definition/user_story_registry.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `02_project_definition/risk_register.md`, `02_project_definition/deliverable_plan.md` | `02_project_definition/intents/INT-*.md`, `02_project_definition/user_stories/US-*.md`, `02_project_definition/domain_glossary.md` |
| **Design** | `03_design_artifacts/adr_registry.md`, `03_design_artifacts/domain_model.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md`, `03_design_artifacts/tech_stack.md` | `03_design_artifacts/adrs/ADR-*.md`, `02_project_definition/requirement_spec.md`, `02_project_definition/functional_spec.md`, `03_design_artifacts/ui_spec.md` |
| **Build** | `04_implementation/milestone_registry.md`, `04_implementation/task_registry.md`, `04_implementation/coding_convention.md`, `04_implementation/review_checklist.md` | `04_implementation/milestones/MS-*.md`, `04_implementation/tasks/TASK-*.md`, `03_design_artifacts/interface_contract.md`, `03_design_artifacts/data_model.md` |
| **Verify** | `05_verification/test_strategy.md`, `05_verification/test_case.md`, `05_verification/verification_evidence.md`, `04_implementation/task_registry.md`, `05_verification/quality_gate.md` | `04_implementation/tasks/TASK-*.md`, `02_project_definition/requirement_spec.md`, `03_design_artifacts/*` |
| **Evolve** | `06_evolution/*` | 필요에 따라 전체 프로젝트 문서 |
| **Deliver** | `07_delivery/*`, `05_verification/quality_gate.md`, `05_verification/verification_evidence.md` | `02_project_definition/deliverable_plan.md`, 전체 프로젝트 문서 |

---

## 작성 / 유지 규칙

- 이 문서는 세션 로그를 대체하지 않는 공유 재개 인덱스다.
- 표와 요약 섹션에는 현재 실제 값만 적고, 값이 없으면 `없음`으로 적는다.
- `INT-*`, `MS-*`, `TASK-*` 표기는 형식 안내일 뿐이며, 실제 값이 생기면 바로 교체한다.
- `한 줄 상태`, `현재 작업 스트림`, `다음 시작점`, `AI 핸드오프 메모`는 보통 3~5줄 이내로 유지한다.
- 같은 사실을 여러 섹션에 반복하지 말고, 요약 1회 + 관련 ID/문서 경로로 연결한다.
- 세션 로그의 raw 메모, 미확정 가설, 1회성 디버깅 흔적은 그대로 복사하지 않는다.
- 어떤 섹션이 길어지면 먼저 요약으로 압축하고, 자세한 맥락은 목록 문서 / 상세 문서 / session log / 다른 기준 본문에서 참조하게 한다.
- `최근 변경 파일 / 산출물`, `Human 확인 필요 사항`, `주요 리스크`는 항목이 없더라도 `없음` 상태를 명시한다.
