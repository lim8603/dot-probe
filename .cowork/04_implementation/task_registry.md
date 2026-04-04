# Task Registry

> Task 인덱스 및 경량 WBS — 실제 실행 단위를 등록하고 추적한다

---

## 목적

- 현재 진행 중인 Task와 의존 관계를 빠르게 파악한다
- WBS의 기본 인덱스로 사용한다
- 상세 실행 계획이 필요한 Task는 `tasks/TASK-*.md`로 확장한다

---

## 기록 규칙

- registry에는 `TASK-000` 같은 더미 ID를 남기지 않는다.
- 항목이 없을 때는 표에 예시 행을 넣지 않고 `현재 등록 Task 없음`만 남긴다.
- `담당`, `상태`, `의존`은 실제 운영 상태만 기록한다.
- `문서 경로`는 `tasks/TASK-*.md`를 생성한 경우에만 채우고, 경량 운영이면 비워둘 수 있다.

---

## 최소 동기화 규칙

- `task_registry.md`, `tasks/TASK-*.md`, `project_state.md`의 활성 Task 요약은 최소한 `담당`, `상태`, `마지막 갱신일`, `다음 액션`을 같은 의미로 유지한다.
- 상세 실행 맥락, 판단 근거, 작업 로그는 `tasks/TASK-*.md`나 세션 로그에 두고, registry에는 재개에 필요한 핵심만 적는다.
- `project_state.md`에는 현재 활성 또는 다음 세션에 바로 재개할 Task만 요약한다.

---

## Task 목록

| Task ID | 제목 | 관련 Milestone | 관련 Intent | 담당 | 상태 | 의존 | 비고 |
|---------|------|----------------|-------------|------|------|------|------|
| TASK-001 | Cargo workspace + .gitattributes + CI 매트릭스 세팅 | MS-001 | INT-002 | Forge | Done | 없음 | 크로스플랫폼 3-OS 빌드 |
| TASK-002 | proto 정의 (gRPC 서비스 5개) | MS-001 | INT-002 | Forge | Done | TASK-001 | tonic-build codegen |
| TASK-003 | probe-world (IR 4-Layer, Zone, RouteGraph) | MS-001 | INT-002 | Forge | Done | TASK-001 | WASM 대상 크레이트 |
| TASK-004 | probe-event (ProbeEvent enum, EventLog, RunBundle) | MS-001 | INT-002 | Forge | Done | TASK-001 | WASM 대상 크레이트 |
| TASK-005 | probe-clock (SimClock, DeterminismLevel, Seeded RNG) | MS-001 | INT-002 | Forge | Done | TASK-001 | |
| TASK-006 | WASM 빌드 파이프라인 (probe-world, probe-event) | MS-001 | INT-002 | Forge | Done | TASK-003, TASK-004 | wasm-pack + CI |
| TASK-007 | Core 크레이트 단위 테스트 | MS-001 | INT-002 | Forge | Done | TASK-003~005 | 44→102 tests |
| TASK-008 | Core 크레이트 통합 테스트 | MS-001 | INT-002 | Sage | Done | TASK-007 | 18 integration tests |
| TASK-009 | core/probe-adapter (RobotAdapter Port Trait, Capabilities, TaskSpec) | MS-002 | INT-003 | Forge | Done | TASK-003~005 | ADR-001, ADR-002. 21 tests |
| TASK-010 | adapters/probe-adapter-sim (Simulation Adapter 구현) | MS-002 | INT-003 | Forge | Done | TASK-009 | 22 tests, tick 기반 가상 로봇 |
| TASK-011 | core/probe-robot (위치인식, 경로계획, 모터제어, 안전감지, WI 실행) | MS-002 | INT-003 | Forge | Done | TASK-009 | 66 tests, RobotRuntime Aggregate |
| TASK-012 | adapters/probe-adapter-vda5050 초안 | MS-002 | INT-003 | Forge | Done | TASK-009 | 25 tests, 도메인 타입 + 매핑 레이어 |
| TASK-013 | Adapter/Robot 단위 테스트 | MS-002 | INT-003 | Sage | Done | TASK-009~012 | 15 integration tests (3 모듈) |
| TASK-014 | PostgreSQL 스키마 마이그레이션 | MS-003 | INT-001 | Forge | Planned | TASK-001 | data_model.md 기반 |
| TASK-015 | REST API 구현 (기준정보 CRUD) | MS-003 | INT-001 | Forge | Planned | TASK-002, TASK-014 | servers/solution |
| TASK-016 | 솔루션 라이프사이클 (생성/시작/정지/Promotion Gate) | MS-003 | INT-001 | Forge | Planned | TASK-015 | |
| TASK-017 | OTA API (패키지 업로드, 서명 검증, 배포 실행) | MS-003 | INT-001 | Forge | Planned | TASK-015 | Ed25519 |
| TASK-018 | World Pack 생성 파이프라인 | MS-003 | INT-001 | Forge | Planned | TASK-003, TASK-015 | probe-world 활용 |
| TASK-019 | Solution Server E2E 테스트 | MS-003 | INT-001 | Sage | Planned | TASK-015~018 | |
| TASK-020 | core/probe-orchestrator (Mission, Task DAG, Order) | MS-004 | INT-004 | Forge | Planned | TASK-003~005, TASK-009 | core 도메인 타입 |
| TASK-021 | Plugin Port Trait 정의 (Scheduler, Planner, Traffic) | MS-004 | INT-004 | Forge | Planned | TASK-020 | core/에 Trait 정의, ADR-004 §1 |
| TASK-022 | plugins/probe-plugin-scheduler (TaskAllocation 참조 구현) | MS-004 | INT-004 | Forge | Planned | TASK-021 | Greedy 알고리즘 |
| TASK-023 | plugins/probe-plugin-planner (PathPlanning 참조 구현) | MS-004 | INT-004 | Forge | Planned | TASK-021 | A* |
| TASK-024 | plugins/probe-plugin-traffic (TrafficManagement 참조 구현) | MS-004 | INT-004 | Forge | Planned | TASK-021 | |
| TASK-025 | Fleet Server 조립 (core + plugins + WebSocket) | MS-004 | INT-004 | Forge | Planned | TASK-020~024 | servers/fleet |
| TASK-026 | Redis Stream 연동 (실시간 이벤트 팬아웃) | MS-004 | INT-004 | Forge | Planned | TASK-025 | ADR-003 |
| TASK-027 | Fleet Server E2E 테스트 | MS-004 | INT-004 | Sage | Planned | TASK-025~026 | |
| TASK-028 | Simulation Server 조립 (probe-robot + 가상 센서) | MS-005 | INT-003 | Forge | Planned | TASK-010, TASK-011 | servers/simulation |
| TASK-029 | Event Log 3계층 파이프라인 (File → Redis → TimescaleDB) | MS-005 | INT-002 | Forge | Planned | TASK-004, TASK-026 | ADR-003 |
| TASK-030 | Replay 엔진 (RunBundle 로드, SimClock 재생) | MS-005 | INT-002 | Forge | Planned | TASK-029 | ADR-004 §3 ES 하이브리드 |
| TASK-031 | Benchmark 비교 (Plugin 조합별 KPI) | MS-005 | INT-002 | Forge | Planned | TASK-030 | |
| TASK-032 | Determinism 검증 테스트 (동일 seed → 동일 결과) | MS-005 | INT-002 | Sage | Planned | TASK-028, TASK-030 | 핵심 검증 |
| TASK-033 | AppShell + 라우팅 + Redux Store 기본 구조 | MS-006 | INT-005 | Lux | Planned | 없음 | Storybook 기반 |
| TASK-034 | 솔루션 관리 뷰 (CRUD 화면, 솔루션 라이프사이클) | MS-006 | INT-005 | Lux | Planned | TASK-033 | ui_spec §3.1 |
| TASK-035 | 레이아웃 편집기 (CAD 임포트, Zone/Route 편집) | MS-006 | INT-005 | Lux | Planned | TASK-033 | ui_spec §4 |
| TASK-036 | 관제 뷰 (실시간 맵, KPI 대시보드, Live Rewind) | MS-006 | INT-005 | Lux | Planned | TASK-033, TASK-025 | ui_spec §3.2 |
| TASK-037 | 주행 뷰 (로봇 상태, 수동 제어, E-Stop) | MS-006 | INT-005 | Lux | Planned | TASK-033, TASK-025 | ui_spec §3.3, 새 창 전략 |
| TASK-038 | 분석 뷰 (Replay, Benchmark, Event Log 검색) | MS-006 | INT-005 | Lux | Planned | TASK-033, TASK-030 | ui_spec §3.4 |
| TASK-039 | WASM 통합 (probe-world, probe-event) | MS-006 | INT-005 | Lux | Planned | TASK-006, TASK-033 | |
| TASK-040 | servers/agent (장치 등록, 헬스, OTA 실행) | MS-007 | INT-006 | Forge | Planned | TASK-002, TASK-014 | |
| TASK-041 | OTA 배포 파이프라인 (Safety Check → Install → Health Check) | MS-007 | INT-006 | Forge | Planned | TASK-017, TASK-040 | |
| TASK-042 | servers/order-sim (Order 패턴 생성) | MS-007 | INT-007 | Forge | Planned | TASK-020 | |
| TASK-043 | Agent/OrderSim E2E 테스트 | MS-007 | INT-007 | Sage | Planned | TASK-040~042 | |

- `담당`: `Human` / `AI` / `Role-*` / `(Role-* 인수자)`
- `상태`: `Planned` / `In Progress` / `Review` / `Done`
- `마지막 갱신일`: `YYYY-MM-DD`
- `다음 액션`: 다음 세션이 바로 이어받을 수 있는 한 줄 지시
- `의존`: 실제 연결된 `TASK-*` 또는 `없음`

---

## 경량 운영 규칙

- 짧은 작업은 이 문서와 세션 로그만으로 관리할 수 있다.
- 장시간 작업, 승인 지점이 많은 작업, 재개 가능성이 높은 작업은 `tasks/TASK-*.md`를 생성한다.
- `deliverable_plan.md`와 `export_spec.md`에서 WBS source로 이 문서를 우선 사용한다.
- `다음 액션`은 다음 세션이 바로 이어받을 수 있는 한 줄 지시로 유지하고, 여러 단계 상세 계획은 상세 Task 문서로 넘긴다.
