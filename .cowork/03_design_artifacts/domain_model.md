# Domain Model

> 도메인 모델링 — Cargo Workspace 크레이트 구조, Bounded Context, Aggregate, 컨텍스트 간 관계

---

## 문서 정보

| 항목 | 내용 |
|------|------|
| 관련 Intent | INT-001 ~ INT-007 |
| Bounded Context | 10개 (World, Event, Clock, Adapter, Robot, Orchestration, Solution, Fleet, Agent, HostSim) |
| 버전 | 1.3 |
| 상태 | Approved |
| 작성일 | 2026-04-01 |
| 승인일 | 2026-04-03 |
| 개정일 | 2026-07-16 (#091, Fable 5 리뷰) — §1 크레이트 구조를 ADR-016 실제 워크스페이스로 정합(구 `core/probe-adapter`·`adapters/`·`probe-plugin-*` 잔재 정리 — #087 개정 시 §3만 갱신되고 §1 누락). 직전: 2026-07-14 (#087, TASK-141) — ADR-020(핀 통일: Map/Overlay/Run Bundle)·ADR-021(작업 명령 3-tier + StepKind + JobTemplate/MissionGroup)·ADR-022(크로스맵) 반영 + Organization 신설 + OrderPattern 소유 = Solution BC. 데이터모델 레벨 상세(스키마·오버레이 소유 경계 최종형·복사 계보)는 이월 |

---

## 1. Cargo Workspace 크레이트 구조

### 1.1 구조 개요

> **정본 = ADR-016** (R1~R4: hexagon 최상위 · 계약/구현/커널 3분리 · plugins 종류 1차 분류 · YAGNI 승격). 아래 트리는 현재 워크스페이스(40 멤버) 실측 + `(계획)` 표기.

```
probe/                                     Workspace Root (ADR-016)
│
├── proto/probe-proto                      gRPC Protobuf 정의 (.proto SSOT — common/solution/fleet/simulation/agent/order)
│
├── core/                                  R2: 공유 커널 (BC 핵심)
│   ├── probe-world/                         BC: World — World Model IR
│   ├── probe-event/                         BC: Event — Event Log, RunBundle
│   ├── probe-clock/                         BC: Clock — Simulation Clock, RNG
│   ├── probe-robot/                         BC: Robot — 위치인식·제어·안전·지시서 도메인
│   ├── probe-runtime/                       RobotProcess/ControlRuntime/ModelConfig (프로세스 아키텍처)
│   └── probe-math/ probe-alarm/ probe-system/ probe-tests/
│
├── ports/                                 R2: Port trait 계약만 (semver 안정면 — ADR-019 §4)
│   ├── probe-fleet-interface/               BC: Adapter — FleetInterfacePort(구 RobotAdapter), Capabilities, TaskSpec
│   ├── probe-orchestration/                 SchedulerPort / PlannerPort / TrafficPort (Orchestration 계약)
│   ├── probe-localization/ probe-navigation/ probe-perception/
│   ├── probe-device/ probe-attachment/ probe-charger/
│   └── probe-profile/ probe-recording/ probe-event-stream/
│
├── plugins/                               R3: 종류 1차 분류 (strategies / adapters / devices)
│   ├── strategies/                          localizations/reflector · navigations/hierarchical-mppi ·
│   │                                        perceptions/traversal-grid ·
│   │                                        orchestration/{scheduler-greedy, router-astar, traffic-basic}
│   ├── adapters/                            interfaces/{probe-fleet-interface-stub, -vda5050†} ·
│   │                                        recording/influxdb · maintenance/sqlite · eventstream/redis ·
│   │                                        (facilities/ services/ streams/ builtins/ — 계획, MS-011)
│   └── devices/                             joysticks/gamepad · bms/bms-virtual · attachments/lift-virtual ·
│                                            (scanners/ imus/ visions/ 등 — 계획)
│
├── servers/                               R1: hexagon (비대칭 노출)
│   ├── solution/                            관리 — BC: Solution (기준정보/라이프사이클/OTA/users)
│   ├── fleet/                               관제 — BC: Fleet + Orchestration 도메인 (Mission/Task/Order — ADR-015 §8)
│   ├── robot/                               주행 — 조립 레이어 (factory + ModelConfig)
│   ├── simulation/                          (계획 — MS-006) 주행 시뮬레이션, probe-robot 코드 공유
│   ├── agent/                               (계획 — MS-008) SW 에이전트 — BC: Agent
│   └── host-sim/                            (계획 — MS-008) 상위 시뮬레이션 — BC: HostSim
│
├── client/                                솔루션 통합 클라이언트 (React + TS) — workspace 외부
│   └── src/wasm/                            WASM 바인딩 (probe-world · probe-event 는 실행 묶음 재생 때)
│
└── docs/                                  공식 산출물 export
```

† `probe-fleet-interface-vda5050` = 타입 + 매핑 함수 초안 — MQTT I/O 미구현 (실기능 = TASK-142). `-stub` = in-process sim/테스트 어댑터 (ADR-017 재분류).

### 1.2 크레이트 역할 분류

| 분류 | 크레이트 | 역할 | BC 소유 |
|------|---------|------|---------|
| **Core** | `core/probe-world` | World Model IR 4-Layer, Zone, RouteGraph | World |
| **Core** | `core/probe-event` | ProbeEvent, EventLog, RunBundle, KPI | Event |
| **Core** | `core/probe-clock` | SimClock, DeterminismLevel, Seeded RNG | Clock |
| **Core** | `core/probe-robot` | 위치인식, 모터제어, 안전감지, 작업지시서 실행 도메인 | Robot |
| **Core** | `core/probe-runtime` | RobotProcess / ControlRuntime / ModelConfig(설정 조립 스키마) | — (프로세스 아키텍처) |
| **Ports** | `ports/probe-fleet-interface` | FleetInterfacePort(구 RobotAdapter — DD-002), Capabilities, TaskSpec | Adapter |
| **Ports** | `ports/probe-orchestration` | SchedulerPort / PlannerPort / TrafficPort 계약 | Orchestration (계약) |
| **Ports** | `ports/probe-{localization,navigation,perception,device,attachment,charger,profile,recording,event-stream}` | 각 슬롯 Port trait 계약 | — |
| **Plugin** | `plugins/strategies/orchestration/probe-{scheduler-greedy, router-astar, traffic-basic}` | Fleet 오케스트레이션 참조 구현 | — |
| **Plugin** | `plugins/strategies/{localizations/reflector, navigations/hierarchical-mppi, perceptions/traversal-grid}` | 로봇 알고리즘 참조 구현 | — |
| **Plugin** | `plugins/adapters/interfaces/probe-fleet-interface-{stub, vda5050}` | stub = in-process sim/테스트 어댑터 · vda5050 = 타입/매핑 초안(MQTT I/O = TASK-142) | — |
| **Plugin** | `plugins/adapters/{recording/influxdb, maintenance/sqlite, eventstream/redis}` · `plugins/devices/*` | 인프라 어댑터 · 디바이스 드라이버 | — |
| **Server** | `servers/solution` | 기준정보, 솔루션 라이프사이클, OTA, users/auth | Solution |
| **Server** | `servers/fleet` | ports/plugins 조립 + Orchestration 도메인(Mission/Task DAG/Order — ADR-015 §8) + Fleet 고유 도메인(TrafficIncident, ResourceLease, EnergySchedule) | Fleet + Orchestration (구현) |
| **Server** | `servers/robot` | 실로봇 바이너리 (probe-robot/runtime + factory 조립) | — (조립) |
| **Server** | `servers/robot-sim` *(TASK-210 · MS-006)* | 주행 시뮬레이션 바이너리 `robot-sim-serve` — 로봇 서버의 한 대 조립(`servers/robot` `assembly`)을 N 번 · 가상 장치 | — (조립) |
| **Server** | `servers/agent` *(계획 — MS-008)* | 장치 등록, 헬스, OTA 실행 | Agent |
| **Server** | `servers/host-sim` *(계획 — MS-008)* | Order 패턴 생성 | HostSim |
| **Client** | `client` | React + TS + WASM, 4개 뷰 통합 | — (소비자) |

### 1.3 크레이트 의존 방향

```
                        ┌─────────────────────────────────┐
                        │       proto/ (probe-proto)       │
                        └──────────────┬──────────────────┘
                                       │ tonic codegen
                        servers/* (solution · fleet 현존 / agent · host-sim 계획)
                                       │
                    ┌──────────────────┼──────────────────┐
                    ▼                  ▼                  ▼
              plugins/*            ports/*             core/*
              (Port 구현)      (Port trait 계약)     (공유 커널)
                    │                  │                  │
                    └── plugins → ports → core   (의존 방향; servers 는 셋 모두 소비)

   core 내부:
     probe-robot  ─→ probe-world (IR 질의) · probe-event (이벤트 발행)
     probe-event  ─→ probe-clock (sim_time)
     probe-world / probe-clock ── (독립)

   ports:
     probe-fleet-interface ─→ probe-event (RobotStateUpdated)
     probe-orchestration   ─→ probe-world (RouteGraph) · probe-fleet-interface (Capabilities)

   servers:
     servers/robot  ─→ core/probe-runtime(factory·ModelConfig) + ports/* + plugins/strategies·devices
     servers/fleet  ─→ ports/probe-{orchestration, fleet-interface, charger, event-stream}
                        + plugins 주입 (Box<dyn> 생성자 주입 — Scheduler/Planner/Traffic)
     servers/robot-sim ─→ servers/robot(assembly) + 가상 디바이스 (ADR-017 · ADR-070 Am.4 · Am.5)

   client/src/wasm/ ─→ probe-world (WASM target · probe-event 는 실행 묶음 재생 때)
```

### 1.4 조립 레이어와 소비자

**조립 레이어 서버** — core 크레이트를 조립하여 바이너리를 구성한다. 별도 BC를 소유하지 않는다.

| 서버 | 조립 대상 | 자체 로직 |
|------|----------|----------|
| `servers/robot` | probe-robot/runtime + ports/* + plugins(strategies·devices) — factory 조립 | 실로봇 하드웨어 초기화, 센서 연결 |
| `servers/robot-sim` *(TASK-210 · MS-006)* | 로봇 서버의 한 대 조립(`servers/robot` `assembly`) + 가상 디바이스 (ADR-017 · ADR-070 Am.4 · Am.5) | 가상 로봇 N개 인스턴스(명단), Fidelity 모델 |

**자체 BC + 조립 서버** — core 크레이트를 조립하면서 고유 도메인도 소유한다.

| 서버 | 조립 대상 | 자체 BC | 고유 도메인 |
|------|----------|---------|-----------|
| `servers/fleet` | core/* + ports/* + plugins/* | Fleet | TrafficIncident, ResourceLease, EnergySchedule |

**소비자** — core 크레이트의 공개 API를 WASM으로 호출한다. 도메인을 소유하지 않는다.

| 소비자 | WASM 공유 크레이트 | 용도 |
|--------|-------------------|------|
| `client` | probe-world, probe-event | IR 파싱, 좌표 변환, 충돌 검사, 이벤트 타입 공유 |

---

## 2. Bounded Context 정의

### 2.1 Context Map 개요

```
┌─────────────────────────────────────────────────────────────┐
│                    Shared Kernel (core/)                     │
│  ┌──────────┐ ┌──────────┐ ┌──────────┐ ┌──────────────┐  │
│  │  World    │ │  Event   │ │  Clock   │ │   Adapter    │  │
│  │probe-world│ │probe-event│ │probe-clock│ │probe-adapter │  │
│  └──────────┘ └──────────┘ └──────────┘ └──────────────┘  │
│  ┌──────────┐ ┌──────────────────┐                           │
│  │  Robot    │ │  Orchestration    │                           │
│  │probe-robot│ │probe-orchestrator │                           │
│  └──────────┘ └──────────────────┘                           │
└─────────────────────────────────────────────────────────────┘
         ▲ Shared Kernel          ▲ Published Language
         │                        │ (Trait 계약)
   ┌─────┴─────┐           ┌─────┴─────┐
   │  Solution  │──gRPC──→ │   Fleet    │ ←─gRPC─── HostSim
   │ (INT-001)  │          │(BC+조립)    │
   └─────┬─────┘          └─────┬─────┘
         │                      │ VDA5050/MQTT
    gRPC │               ┌─────┴─────┐
         ▼               ▼           ▼
      Agent          Robot      Simulation
    (INT-006)      ([lib]+[bin])  (조립)
```

> **위치 주기**: Context Map의 `probe-adapter`/`probe-orchestrator` 라벨은 개념 BC 명칭이다. 실제 크레이트 위치는 ADR-016 기준 — Adapter = `ports/probe-fleet-interface`, Orchestration = `ports/probe-orchestration`(계약) + `servers/fleet`(구현).

### 2.2 BC 목록

| BC | 크레이트/서버 | Intent | 핵심 책임 | Aggregate 수 |
|----|-------------|--------|----------|-------------|
| **World** | `core/probe-world` | INT-002 | 세계의 SSOT 데이터 모델 (IR 4-Layer) | 1 |
| **Event** | `core/probe-event` | INT-002 | 실행의 SSOT 사건열, Run Bundle, KPI | 2 |
| **Clock** | `core/probe-clock` | INT-002 | 결정론적 시간 엔진, RNG | 1 |
| **Adapter** | `ports/probe-fleet-interface` (구 `core/probe-adapter`) | INT-003 | 로봇 추상화 계약 (Trait + 타입) | — (Trait) |
| **Robot** | `core/probe-robot` | INT-003 | 로봇 도메인 구현 (위치인식, 경로계획, 제어, 안전, 지시서) | 1 |
| **Orchestration** | `ports/probe-orchestration` (계약) + `servers/fleet` (구현 — ADR-015 §8) | INT-004 | Mission 실행, Task DAG, Plugin 계약 | 3 |
| **Solution** | `servers/solution` | INT-001 | 기준정보, 솔루션 라이프사이클, OTA | 10 |
| **Fleet** | `servers/fleet` | INT-002, INT-004 | core 조립 + 운영 도메인 (교통, 자원, 충전) | 3 |
| **Agent** | `servers/agent` | INT-006 | 장치 등록, 헬스, OTA 실행 | 1 |
| **HostSim** | `servers/host-sim` | INT-007 | Order 생성 (Solution 소유 OrderPattern 소비) | — (Generator) |

---

## 3. Aggregate 정의

### 3.1 BC: World — `core/probe-world`

#### Aggregate: WorldModel

**Root Entity:** `WorldModel`

Probe가 사용하는 세계의 단일 진실(SSOT). CAD → IR 변환 후 이 모델만이 세계의 진실이다.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `GeometryLayer` | 형상·경계·치수 (structures, obstacles, walkable_areas) |
| Value Object | `SemanticLayer` | 의미·기능 (zones, equipments, anchors) |
| Value Object | `OperationalLayer` | 동적 상태 (state_variables, reservations) — Event-Sourced |
| Value Object | `NavigationLayer` | 경로 탐색 기반 (RouteGraph, NavMesh) |
| Entity | `Zone` | id, polygon, tags (ZoneTaxonomy 6종), rules_ref, work_instruction_ref |
| Entity | `Equipment` | id, type, pose, properties (JSON) — 충전기/도어/엘리베이터 등 |
| Entity | `Anchor` | id, pose, workspace — 고정 로봇/설비 기준점 |
| Entity | `RouteNode` | id, label, position, constraints(`charging-only` · `no-stop` · `no-rotation` · `dock`), service_point, arrival_radius, enabled — 제약의 뜻 = `probe-world` `node_constraint` (충전 전용 = 출발 · 목적지로만 · 정지 금지 = 지나가기만 · TASK-227 S3) |
| Entity | `RouteLink` | id, from, to, speed_limit, cost, drive(자세 · 회전 허용 · 정밀 — ADR-094), enabled — **한 방향**(양방향 = 링크 둘 · ADR-072) · `speed_limit` 은 꾸러미로 로봇 구간까지 간다(ADR-094 D5) |
| Value Object | `WorldPackManifest` | manifest.json 메타데이터 |
| Value Object | `WorldPackHash` | SHA-256 기반 재현성 해시 |
| Value Object | `Polygon` | 2D 폴리곤 좌표 배열 |
| Value Object | `Pose` | x, y, theta (+ optional z/floor) |
| Value Object | `ZoneTaxonomy` | `work`(작업 영역) / `route`(통행 영역) / `restricted`(제한 영역 — 그 안이 출발 · 목적지인 이동만 지나감) / `charge`(충전 영역) / `wait`(대기 영역) / `safety`(안전 영역 — 통과 금지 · 목적지로도 안 씀 · TASK-227 S4) — **운영 용도 축** (#099 Master 결정으로 개정) |

**불변식 (Invariants):**

- `WorldPackHash`는 IR 내용(manifest + world.ir.json + meta_mapping.json)의 결정론적 해시
- Zone polygon은 self-intersecting 불가
- RouteNode는 walkable_area 내에 위치해야 함
- Equipment ID는 WorldModel 내 유일
- Zone ID는 WorldModel 내 유일
- IR 수정 시 새 `WorldPackHash` 발급 (기존 버전 보존)

> **ZoneTaxonomy 개정 이력 (#099).** 구 정의 `Physical / Semantic / Traffic / Safety / Thermal / Custom`은 *제약의 종류* 축이었으나, TASK-059 편집기 시안 리뷰에서 운영자가 실제로 구분하는 축은 *운영 용도*임이 드러났다(존을 그릴 때 고르는 값). Master 결정으로 용도 축 6종으로 대체한다. 구 축의 "제약 종류"는 필요해지면 `rules_ref`(상시 규칙)가 표현하므로 별도 필드로 되살리지 않는다.

**도메인 이벤트:**

| 이벤트 | 트리거 조건 | 설명 |
|--------|-----------|------|
| `WorldStateChanged` | OperationalLayer 상태 변경 | 동적 상태(자원 예약, 설비 상태) 변경 기록 |

---

### 3.2 BC: Event — `core/probe-event`

#### Aggregate: EventLog

**Root Entity:** `EventLog`

실행의 단일 진실이 기록되는 Append-only 사건열.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `ProbeEvent` | 이벤트 enum (아래 타입 목록 참조) |
| Value Object | `EventId` | UUID, 이벤트 고유 식별자 |
| Value Object | `SimTime` | 시뮬레이션 시간 (probe-clock 제공) |
| Value Object | `MessageEnvelope` | message_id, correlation_id, sim_time, world_pack_hash, producer, schema_id |

**ProbeEvent 타입:**

| 이벤트 | 발생 컨텍스트 |
|--------|-------------|
| `SimulationStarted` / `SimulationStopped` | Clock |
| `MissionStarted` / `MissionCompleted` / `MissionFailed` | Orchestration |
| `TaskStarted` / `TaskCompleted` / `TaskFailed` | Orchestration |
| `RobotStateUpdated` | Adapter (Robot → Core) |
| `InstructionDownloaded` / `InstructionStepReported` | Robot |
| `ZoneEntryGranted` / `ZoneEntryDenied` | Orchestration (Traffic Plugin) |
| `EmergencyTriggered` | Adapter (E-Stop) |
| `WorldStateChanged` | World (Operational Layer) |
| `OrderReceived` / `OrderCompleted` / `OrderFailed` | Orchestration |

**불변식 (Invariants):**

- Event는 append-only — 삭제/수정 불가
- Event의 `sim_time`은 단조 증가
- Dual Write: 1차(Append-only 파일, SSOT) + 2차(시계열 DB, 인덱스)
- 불일치 시 파일이 항상 우선, DB는 파일에서 재구축 가능 (BR-005)
- 동일 Determinism Input Set → 동일 Event Log + 동일 KPI (BR-001)

#### Aggregate: RunBundle

**Root Entity:** `RunBundle`

"한 번의 실행"을 재현 가능하게 포장한 실험 단위. **ADR-020(핀 통일)에서 "항상 존재하는 핀 매니페스트"로 일반화** — 게이트 산출물이 아니라 Draft·Live 모두 이미 번들이며, 게이트는 검증 + active 전환만 한다(빌드/스냅샷 생성 단계 없음). 재현(Replay)이 Draft·Live 균일.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `DeterminismInputSet` | seed + world_pack_hash + mission_spec + plugin_set + instruction_pack_set + determinism_level + fidelity_level + external_inputs |
| Value Object | `PinManifest` | 배경(Map) 버전@해시 + 오버레이 + 트래픽 정책 + 로봇 배정 + 소프트웨어 버전들 + **상시 규칙(`OrderPattern`) 핀** (ADR-020 축 4) |
| Value Object | `KpiReport` | Makespan, Utilization, Autonomy (3축) |
| Entity | `Snapshot` | 특정 sim_time의 World State 저장 |
| Value Object | `RunBundleId` | UUID |

**불변식 (Invariants):**

- 동일 `DeterminismInputSet` → 동일 Event Log + 동일 `KpiReport`. 항상 (Level 0 기준)
- Snapshot + 이후 Events로 빠른 Replay 재현 가능
- 핀은 전부 불변 대상(배경 버전 불변+해시, 콘텐츠 주소화) — 번들이 배경을 물리 복제하지 않음 (ADR-020 축 5)
- ※ ADR-014의 "bundle"(크레이트 빌드/배포 단위)과 다른 개념 — 이쪽은 런타임 월드 데이터 스냅샷

**도메인 이벤트:**

| 이벤트 | 트리거 조건 | 설명 |
|--------|-----------|------|
| `RunBundleCreated` | 시뮬레이션/Live 실행 완료 | 입력+출력 패키징 |

---

### 3.3 BC: Clock — `core/probe-clock`

#### Aggregate: SimClock

**Root Entity:** `SimClock`

결정론적 시간 엔진. 모든 이벤트·상태는 wall-time이 아닌 sim_time 기준으로 기록된다.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `SimTime` | 시뮬레이션 시간 (tick 기반) |
| Value Object | `DeterminismLevel` | Level 0 (Fully Deterministic) / Level 1 (Semi) / Level 2 (Non, Live) |
| Value Object | `SimulationFidelity` | Low (논리) / Medium (키네마틱스) / High (동역학) |
| Value Object | `Seed` | u64, 결정론적 RNG의 시드 |
| Service | `SeededRng` | Core 제공 RNG — Plugin/Adapter는 이것만 사용 가능 |

**불변식 (Invariants):**

- `sim_time`은 단조 증가 (배속 변경 시에도 연속성 유지)
- Level 0에서 wall-time 참조 금지
- Plugin/Adapter는 Core 제공 `SeededRng`만 사용 (BR-004)
- 동일 Seed → 동일 RNG 시퀀스

**도메인 이벤트:**

| 이벤트 | 트리거 조건 | 설명 |
|--------|-----------|------|
| `ClockTick` | 매 tick | sim_time 진행 |
| `ClockPaused` / `ClockResumed` | pause/resume 호출 | 시간 제어 |
| `ClockRateChanged` | rate 변경 | 배속 변경 |

---

### 3.4 BC: Adapter — `ports/probe-fleet-interface`

Trait 기반 BC. Aggregate 인스턴스를 직접 소유하지 않고, 계약(Trait + 타입)을 정의한다. 인스턴스는 `plugins/adapters/interfaces/*` 구현체와 서버에서 생성된다.

#### Published Language: FleetInterfacePort Trait (ADR-001, 구 RobotAdapter — DD-002 rename)

```rust
trait FleetInterfacePort {   // 개념 시그니처 — 정본 = ports/probe-fleet-interface/src/adapter.rs
    fn adapter_id(&self) -> Uuid;
    fn robot_id(&self) -> Uuid;
    fn capabilities(&self) -> &Capabilities;

    fn dispatch(&mut self, task: &TaskSpec) -> AdapterAck;    // 정방향: 작업 부여
    fn interrupt(&mut self, interrupt: &Interrupt) -> AdapterAck; // 역방향: 진행 중 개입

    fn subscribe_state(&self) -> mpsc::Receiver<RobotStateUpdated>;
    fn subscribe_events(&self) -> mpsc::Receiver<RobotTaskEvent>;
}
```

#### 핵심 타입

| 타입 | 이름 | 설명 |
|------|------|------|
| Trait | `FleetInterfacePort` | Sim/Real 구분 없는 단일 계약 (ADR-001, 구 RobotAdapter) |
| Value Object | `Capabilities` | `HashSet<CapabilityId>` + `HashMap<CapabilityId, Value>` (ADR-002) |
| Value Object | `CapabilityId` | Well-Known 상수 + `custom:<vendor>` 네임스페이스 |
| Value Object | `TaskSpec` | Task의 실행 명세 (type, target, constraints, parameters) |
| Value Object | `AdapterAck` | 수신 확인 (`accepted` / `rejected`) — 실행 결과가 아님 |
| Enum | `Interrupt` | CancelTask, EmergencyStop, Pause, Resume |
| Value Object | `RobotStateUpdated` | 로봇 상태 이벤트 (위치, 속도, 배터리, 모드) |
| Value Object | `RobotTaskEvent` | Task 진행 이벤트 (시작, 진행, 완료, 실패) |
| Value Object | `MessageEnvelope` | 공통 메시지 봉투 (message_id, correlation_id, sim_time, world_pack_hash, producer) |

**Well-Known Capabilities:**

| 상수 | 설명 |
|------|------|
| `NAVIGATION` | 자율 주행 |
| `DOCKING` | 도킹 스테이션 접안 |
| `MANIPULATION` | 물체 조작 (로봇팔) |
| `WORK_INSTRUCTION_EXECUTION` | 작업지시서 실행 |
| `BIPEDAL_LOCOMOTION` | 이족 보행 |
| `QUADRUPEDAL_LOCOMOTION` | 사족 보행 |
| `TERRAIN_ADAPTATION` | 비정형 지형 적응 |
| `PERCEPTION` | 환경 인식 (카메라/LiDAR) |
| `IO_CONTROL` | 디지털 I/O 제어 |
| `SAFETY` | 안전 스캐너 |

**불변식 (Invariants):**

- Core/Plugin은 Adapter가 시뮬레이터인지 실로봇인지 알 수 없으며, 알 필요도 없다 (BR-003)
- `dispatch` = 정방향(작업 부여), `interrupt` = 역방향(진행 중 개입)
- `AdapterAck`는 수신 확인일 뿐, 실행 결과는 Event 스트림으로만 확정 (BR-002)
- Capability는 동적 `HashSet` — Well-Known 상수 + 커스텀 확장 가능 (ADR-002)

---

### 3.5 BC: Robot — `core/probe-robot`

Simulation-First 원칙에 따라 실로봇과 시뮬레이션이 **동일한 도메인 로직**을 공유한다. ports/probe-fleet-interface가 "무엇을 할 수 있는가"(계약)를 정의한다면, probe-robot은 "어떻게 하는가"(도메인 구현)를 담당한다.

#### Aggregate: RobotRuntime

**Root Entity:** `RobotRuntime`

로봇 한 대의 실행 시 도메인 로직을 통합하는 런타임 컨텍스트. 실로봇과 가상 로봇 모두 이 Aggregate를 인스턴스화한다.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `RobotRuntimeId` | UUID (= RobotAdapter.robot_id와 동일) |
| Entity | `LocalizationEngine` | 위치인식 전략 실행 (아래 전략 참조) |
| Entity | `PathPlanner` | 로컬 경로 계획 (글로벌/로컬/동적 재계획) |
| Entity | `MotorController` | 키네마틱스 모델 기반 모터 제어 |
| Entity | `SafetyMonitor` | 알람 등급 체계, 안전 스캐너 영역 동적 제어 |
| Entity | `AttachmentController` | 이송 모듈 제어 (컨베이어/리프트/포크/암) |
| Entity | `InstructionExecutor` | Work Instruction Pack 다운로드·검증·Step 실행 |
| Trait | `ManualInput` | 수동 조작 입력 추상화 (LocalJoystick / OnboardInput / RemoteInput) |
| Value Object | `VelocityCommand` | 선속도 + 각속도 (수동 입력 → MotorController) |
| Value Object | **`RobotModeState`** | **Unknown / Automatic / SemiAutomatic / Manual / Maintenance** — 사람이 물리 키로 정하고 **SW 는 읽기만** 한다 (TASK-166) |
| Value Object | **`RobotRunState`** | **Initializing / Idle / Navigating / Working** — 관제가 만들고 로봇이 수행한다. **전부 진행형**이고, 보류는 `paused` 불이 든다(과거분사는 활동이 아니다) |
| Value Object | **`RobotFaultState`** | **None / Fault / EmergencyStop** — 로봇이 보고한다 |
| Value Object | `KinematicsModel` | SingleSteer / Differential / Mecanum |
| Value Object | `LocalizationStrategy` | Reflector / SLAM2D / ReflectorSLAMFusion / SLAM3D / VisualSLAM |
| Value Object | `AlarmGrade` | Critical (정지) / Warning (감속) / Info (알림) |
| Value Object | `ManualInputSource` | LocalJoystick / OnboardInput / RemoteInput |

**위치인식 전략 (LocalizationStrategy):**

| 전략 | 대상 로봇 | 설명 |
|------|----------|------|
| Reflector | AGV | 반사판 삼각측량, 간섭 필터링 |
| SLAM2D | AMR | 2D LiDAR + IMU + 엔코더 센서 퓨전 |
| ReflectorSLAMFusion | AGV/AMR | 반사판 충분 영역 → 반사판, 불충분 → SLAM 자동 전환 |
| SLAM3D / VisualSLAM | Humanoid, Quadruped | 비정형 지형, 다층 공간, 조명 불안정 |

**불변식 (Invariants):**

- Core/Plugin은 RobotRuntime이 실로봇인지 가상 로봇인지 알 수 없다 (BR-003, Simulation-First)
- 알람 등급 Critical 발생 시 즉시 정지 (BR-ROB-04)
- 안전 스캐너 영역은 명령타입/경로/속도/방향에 따라 동적 변경 (BR-ROB-05)
- Work Instruction Pack 해시 불일치 시 절대 실행하지 않음 (BR-ROB-06)
- E-Stop 수신 시 모든 모터 즉시 정지 → EmergencyStop 상태

**상태는 한 칸이 아니라 세 축이다 (TASK-166 · #148)**

옛 `RobotInternalState` 8값이 **세 축을 한 칸에** 담고 있었다 — 그 이름은
`RobotOperatingMode`(포트) · `RobotInternalState`(이 문서) · `RobotMode`(개념설계서
`RobotData.mode`)로 셋이었고, 값 목록은 같았다. 축을 갈랐다:

| 축 | 누가 정하나 | 값 |
|---|---|---|
| **운영 모드** `RobotModeState` | **사람** (물리 3모드 키) | Unknown / Automatic / SemiAutomatic / Manual / Maintenance |
| **실행 상태** `RobotRunState` | **관제**가 만들고 로봇이 수행 | Initializing / Idle / Navigating / Working — **전부 진행형** |
| **보류** `paused: bool` | 상위의 인터럽트 또는 로봇 자신 | 실행 상태를 **갈아치우지 않고 위에 걸린다** |
| **이상** `RobotFaultState` | **로봇**이 보고 | None / Fault / EmergencyStop |

**보류가 값이 아니라 불인 이유 = 시제** (Master #148). 실행 상태는 전부 *"무엇을 하는 중"*
(`Idle` = idling)인데 `Paused` 는 **과거분사**, 즉 붙잡혀 있는 **결과**다. 불로 두면
`Navigating` + `paused` 와 `Working` + `paused` 가 **다른 상황으로 남고**, 해제 시 되돌릴 것이
없다. VDA5050 도 `driving`·`paused` 를 각각 불로 든다.

**각 축의 이전 값은 원장이 든다** — `RobotSnapshot` 이 `prev_mode`·`prev_run_state`·
`prev_paused`·`prev_fault` 를 보유하고 `apply_state` 가 밀어 넣는다. **보고에는 넣지 않는다**:
어댑터는 현재 사실만 말하고 이력은 받는 쪽의 기억이다. 엣지를 읽어야 하는 판정이 실재한다 —
비상정지 이벤트 **1회** 발화(Fleet 런타임 Actor 의 `last_fault` 래치 — 스냅샷의 `entered_fault` 는 호출처가 없어 #213 에 걷었다), *"열쇠가 자동으로 돌아왔다"*
(`returned_to_automatic` — 의도적으로 아직 아무 곳에도 배선하지 않았다: IEC 60204-1 §9.2.3.5 가
*"모드 선택만으로 기동해선 안 된다"* 고 하므로 그 엣지에 무엇을 할지는 **결정**이다).

**어휘는 규격에서 왔다** — ISO 3691-4(무인 산업 트럭 · AMR 명시 대상)가 `automatic` /
`manual` / `maintenance` 를 정의하고, **IEC 60204-1 §9.2.3.5** 가 모드 선택기를 *"각 위치에서
잠글 수 있고 각 위치는 정확히 하나의 모드"* 로 요구한다. 그래서 **모드는 SW 가 쓸 수 없고**
(「자동으로 되돌리기」는 만들 수 없는 기능), 축이 배타적이어야 한다.
조사 = [`docs/safety/machine_safety_requirements.md`](../../docs/safety/machine_safety_requirements.md).

**불변식 — 작업 할당은 정상만 인식한다** (Master #148): `모드 = Automatic` ∧ `이상 없음` ∧
`손이 빔`. 예외를 열거하지 않으므로 새 값이 붙어도 안전한 쪽에 선다. 근거는 편의가 아니라
안전이다 — ISO 3691-4 는 **수동·정비 모드에서 인체 감지 무효화를 허용**한다.

**실행 상태 전이 — 전이도를 그릴 수 있는 축은 이것뿐이다:**
```
Initializing → Idle
Idle → Navigating (dispatch, 이동 Task)
Idle → Working (dispatch, 작업지시서 Task)
Navigating → Idle (목적지 도착)
Working → Idle (작업 완료)
```

**모드·이상·보류는 이 전이도와 직교한다** — 열쇠는 작업 중간에도 돌아가므로 *"작업을 가진
상태의 수동"* 이 실재하고(Master, ADR-048 ⑥), E-Stop 도 실행 상태를 갈아치우지 않고 이상 축에
선다. **옛 전이도가 `* → ManualControl` · `* → EmergencyStop` 처럼 「모든 상태에서 떨어지는
화살표」를 그려야 했던 것이 그 직교성의 흔적**이다 — 어디서든 갈 수 있다는 것은 전이가
아니라는 뜻이다.

⚠ **`Avoiding` 은 이 축에서 빠졌다** — Fleet 쪽 계약에서 **아무도 만들지 않았고**(전 쓰기가
`probe-robot::RobotInternalState` 였다) Fleet 이 그걸로 결정하는 것도 없다. 지역 회피는
`probe-robot` 소관이고, Fleet 이 알아야 하는 사실은 *"회피 중"* 이 아니라 *"진척이 없다"* —
**등급 있는 조건**이므로 알람 축(이월 B20)이 든다 — 그리고 그 등급 체계는
`probe-robot::AlarmGrade`(감속 계수를 든 5단계)와 `SafetyZone`(래치 / 자동 복귀 구분)으로
**이미 로봇 층에 서 있다.** 즉 B20 은 「발행자 부재」가 아니라 **「배선 부재」**다.

⚠ **인터럽트 축은 아직 없다** — 우리는 `Interrupt`(Pause/Resume/EmergencyStop/CancelTask)를
**명령**으로만 들고 그 **진행 상태**를 원장에 두지 않는다. 인터럽트마다 요청→진행→완료 3단을
원장에 두는 설계가 가능하고(현장 관행 · Master), 그 축을 세우면 `paused` 불이 거기로 흡수된다.
근거·결정거리 전문 = [design_decisions_robot_state_axes.md](design_notes/design_decisions_robot_state_axes.md).

**로봇 층도 같은 세 축이다 (TASK-168 · Master #151)** — `probe-robot` 은 실행 · 모드 · 이상을
자기 타입으로 든다(`core/probe-robot/src/state.rs` `RobotRunState` · `RobotModeState` ·
`RobotFaultState`). 네 가지가 정해져 있다.

- **어휘는 로봇 층이 자기 것을 들고 어댑터가 번역한다.** 로봇 도메인이 관제 포트 크레이트에 매이지
  않게 하려는 것이다. 번역은 관제 링크의 전송 계약을 거친다 — 로봇 서버의 `fleet_link` 가 쓰고
  conduit 어댑터가 읽으며, 로봇 `fleet_link` 시험이 모드 · 실행의 모든 낱말이 관제에 같은 낱말로
  닿고 일 배정 판정이 바뀌지 않는지를 실제 경로에서 지킨다. 고장 축은 관제가 알람 등급으로 판정한다.
- **실행 축은 관제와 한 값 다르다.** 로봇 층에는 `Avoiding` 이 남는다 — 지역 회피는 로봇 자신에게는
  주행과 다른 일이다. `Working` 도 남긴다(작업 스텝이 로봇 층에 오는 자리).
- **모드는 전이가 아니라 입력이다.** 사람이 돌린 열쇠를 소프트웨어가 거절할 문법이 없다 — 모드는
  실행 상태 전이의 인자가 아니라 별도 칸이다.
- **작업을 받을 수 있는가는 허용 조건 한 줄이다** — 자동 모드 · 이상 없음 · 쉬는 중
  (`RobotRuntime::can_dispatch`). 거부 목록이 아니라서, 축에 값이 더해지면 안전한 쪽으로 떨어진다.

근거 전문 = [design_decisions_robot_layer_axes.md](design_notes/design_decisions_robot_layer_axes.md).

**도메인 이벤트:**

| 이벤트 | 트리거 조건 | 설명 |
|--------|-----------|------|
| `RobotStateUpdated` | 위치/속도/배터리/모드 변경 | Adapter를 통해 Core에 전파 |
| `RobotTaskEvent` | Task 시작/진행/완료/실패 | Adapter를 통해 Core에 전파 |
| `EmergencyTriggered` | E-Stop 수신 | |
| `SafetyAlarmRaised` | 안전 감지 이벤트 | AlarmGrade 포함 |
| `InstructionStepReported` | 지시서 Step 완료/실패 | |

---

### 3.6 BC: Orchestration — `ports/probe-orchestration` (계약) + `servers/fleet` (구현)

> **작업 명령 레이어링(ADR-021):** L0 = VDA5050 3.0 경계(로봇 통신·factsheet·표준/커스텀 action) / L1 = Mission(다중스텝 잡, TaskDag) / L2 = 조율(자원·교통·에너지·다중로봇 결합) / L3 = 작업정의·워크플로우(작업지시서·템플릿) / L4 = 원천(상위계·상시규칙·수동). 기존 `Order`(트리거) / `Mission`(잡) / `Task`(스텝) 3-tier가 캐노니컬 척추 — 새 최상위 타입 없음. VDA5050 것은 `Vda5050Order`로 분리. **포괄 모델 ≠ 포괄 구현** — 모델엔 그룹/의존 포함, 코어 구현은 1임무=단일로봇부터.

#### Aggregate: Mission

**Root Entity:** `Mission`

운영자의 의도를 구조화한 실행 입력. 로봇 ID·경로·알고리즘을 포함하지 않는다.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Entity | `Task` | 최소 실행 단위 (type, target, constraints, parameters) |
| Value Object | `StepKind` | **Primitive**(고정작업 — VDA5050 표준 action) / **PackRef**(지시작업 — Work Instruction Pack 참조) (ADR-021) |
| Value Object | `MissionSpec` | Mission JSON 원본 |
| Value Object | `TaskDAG` | Task 간 의존성 방향 비순환 그래프 (분기·동기·보상 확장 = TASK-146) |
| Value Object | `TaskState` | Pending → Assigned → Dispatched → InProgress → Completed / Failed / Cancelled |
| Value Object | `MissionState` | Created → Running → Completed / Failed |
| Value Object | `TaskId` | UUID (Probe가 발급) |
| Value Object | `MissionId` | UUID |

**불변식 (Invariants):**

- Mission은 로봇 ID, 경로, 알고리즘을 포함하지 않음 — "누가, 어떻게"는 Plugin이 결정 (BR-008)
- Task ID는 Probe가 발급하는 UUID — 벤더 내부 Task ID는 Adapter 내부에서만 사용 (BR-007)
- TaskAllocation은 Capability 기반 — 선언되지 않은 Capability가 필요한 Task는 할당 불가 (BR-FLT-02)
- Task 취소는 `dispatch`가 아닌 `interrupt(Interrupt::CancelTask)` 경유 (BR-FLT-03)
- **Mission은 맵(층/CAD) 경계를 넘을 수 있으며 소유는 플릿 전역** — 맵 전환 = `ResourceLease{Elevator}` 등 공유 자원 예약·해제 경유(L2). "라이브"(관제 연결)는 뷰 축이며 임무 소유·라우팅 축과 분리 (ADR-022)
- 스텝 시퀀스는 Fleet에 항상 열려 있고, 불투명은 Pack 내부에만 허용 (ADR-021)

**Task 상태 전이:**

```
Pending → Assigned → Dispatched → InProgress → Completed
                                             → Failed → Reassigned → Dispatched
Assigned → Cancelled (interrupt 경유)
InProgress → Cancelled (interrupt 경유)
```

**도메인 이벤트:**

| 이벤트 | 트리거 조건 | 설명 |
|--------|-----------|------|
| `MissionStarted` | Orchestrator가 Mission 실행 시작 | |
| `MissionCompleted` | 모든 Task 완료 | |
| `MissionFailed` | 복구 불가능한 Task 실패 | |
| `TaskStarted` | RobotAdapter.dispatch 호출 | |
| `TaskCompleted` | Adapter에서 완료 이벤트 수신 | |
| `TaskFailed` | Adapter에서 실패 이벤트 수신 | |
| `TaskReassigned` | 실패 Task를 다른 로봇에 재할당 | |

#### Aggregate: Order

**Root Entity:** `Order`

상위 시스템(MES/WMS) 또는 상위 시뮬레이션 서버가 관제에 보내는 외부 명령.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `OrderId` | UUID |
| Value Object | `OrderSource` | MES / WMS / OrderSimulator (주문 시뮬레이션 서버, ADR-033) |
| Value Object | `OrderState` | Received → Processing → Completed / PartiallyCompleted / Failed |
| Value Object | `OrderSpec` | 출발지, 목적지, 운반물 타입, 우선순위 |

**불변식 (Invariants):**

- Order → Mission 변환은 Order Adapter 책임
- Order 결과는 상위 시스템에 보고

**도메인 이벤트:**

| 이벤트 | 트리거 조건 | 설명 |
|--------|-----------|------|
| `OrderReceived` | 상위 시스템에서 Order 수신 | |
| `OrderCompleted` | 연결된 Mission 전체 완료 | |
| `OrderFailed` | 연결된 Mission 실패 | |

#### Aggregate: MissionGroup / CompositeRobot (신규 — ADR-021, 모델 자리)

**Root Entity:** `MissionGroup`

다중로봇 결합(협동 이송·군집) 표현. 협동 그룹을 상위 계층엔 **단일 논리 AGV(`CompositeRobot`)로 캡슐화**한다 — 관제/스케줄러는 그룹을 한 대처럼 취급.

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `GroupId` | UUID |
| Entity | `CompositeRobot` | 멤버 로봇 집합 + 결합 기하/역할 — 상위엔 단일 논리 로봇 |
| Value Object | `CoordinationMode` | 결합 이동(동기) / 편대 등 (상세 = 구현 시) |

- **포괄 모델 ≠ 포괄 구현**: 실시간 결합 제어 구현은 후속(ADR-021 ⓓ). 클라 노출 = 관제 작업 명령 내부(메뉴 아님, design_decisions §7.1).

#### Plugin Traits (Published Language)

| Trait | 역할 | Required |
|-------|------|----------|
| `TaskAllocationPlugin` | Task → Robot 할당 (Capability 기반) | Required |
| `PathPlanningPlugin` | Task → Execution Plan 변환 | Required |
| `TrafficManagementPlugin` | Zone 진입 허가/거부/대기 | Optional |
| `EnergyOptimizationPlugin` | 배터리/충전 최적화 | Optional |
| `LoadBalancerPlugin` | 로봇 간 부하 분산 | Optional |

Plugin 결정론 원칙: wall-time 기반 랜덤 금지, Core 제공 RNG만 사용 (BR-004). Plugin은 Event Log를 직접 수정할 수 없다.

---

### 3.7 BC: Solution — `servers/solution`

#### Aggregate: User

**Root Entity:** `User`

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `UserId` | UUID |
| Value Object | `Credentials` | 아이디, bcrypt 해시 비밀번호 |
| Value Object | `Role` | Developer / Administrator / Manager / Operator |
| Value Object | `UserState` | Active / Locked / Deleted (논리 삭제) |

**불변식:**
- 삭제는 논리 삭제, 동일 ID 재등록 불가 (BR-SOL-05)
- 로그인 실패 연속 N회 시 일시 잠금 (BR-SOL-06)
- 비밀번호 bcrypt 해싱 (CON-009)

#### Aggregate: Map (배경) — 구 Layout 대체 (ADR-020)

**Root Entity:** `Map`

**전역 기준정보 마스터.** 원본(CAD/도면/BIM 등 소스 중립) + 파생 타일(래스터, 팬/줌 LOD) + 좌표계(CRS·원점·스케일)의 버전 계열. 물리 현장 1개 = 배경 1개(버전 계열). 여러 솔루션이 버전@해시로 핀 참조한다. UI 라벨 = **"배경"**(역할 기반 명명 — 소스 포맷·표현에 독립).

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `MapId` | UUID (버전 계열 식별) |
| Entity | `MapVersion` | 발행 단위 — 원본 + 파생 타일 + CRS. **발행되면 불변** |
| Value Object | `ContentHash` | SHA-256 콘텐츠 해시 — 핀·콘텐츠 주소화 대상 |
| Value Object | `CadSource` | DXF/DWG/BIM 원본 메타데이터 (소스 중립) |
| Value Object | `Crs` | 좌표계 (원점·축·단위·스케일) |

**불변식:**
- 배경 버전은 immutable-once-published — "변경" = 새 버전 발급 (기존 버전 보존, ADR-020 축 5)
- 핀은 버전 ID + 콘텐츠 해시로만 — 물리 복제 없음 (콘텐츠 주소화, 초대형 타일 저장소 폭발 회피)
- 새 버전 발행이 참조 솔루션에 자동 전파되지 않음 — 솔루션 측 명시적 "배경 업데이트" 액션(재핀 + Layout Integrity 재검증)만 존재

> **레이아웃 = 합성(composition):** 레이아웃은 애그리거트가 아니다. 솔루션이 [배경 버전 핀 + 자기 오버레이]를 조립한 결과/뷰. 관계: `Solution → Map (핀 참조, N:1)` + `Solution → Overlay (소유, 1:1)`. 구 `WorldPack`(합성 IR)은 이 합성의 산출물로 재해석 — World BC의 `WorldModel` IR 생성 입력.

#### Aggregate: RobotModel

**Root Entity:** `RobotModel`

| 타입 | 이름 | 설명 |
|------|------|------|
| Entity | `RobotInstance` | 시리얼 번호, 모델 상속 Capability, 인스턴스별 오버라이드 |
| Value Object | `RobotType` | AGV / AMR / Mobile-Manipulator / Humanoid / Quadruped / Fixed Robot |
| Value Object | `Capabilities` | `HashSet<CapabilityId>` + parameters (probe-fleet-interface 타입 공유) |
| Value Object | `RobotModelId` | UUID |

**불변식:**
- 인스턴스는 모델의 Capability를 상속, 인스턴스별 오버라이드 가능
- Capability 변경 시 할당된 솔루션 영향 분석 표시

#### Aggregate: Solution

**Root Entity:** `Solution`

솔루션 = [배경 핀 + 오버레이 + 트래픽 정책 + 규칙 + 로봇 배정 + SW 핀]의 합성 소유자 (ADR-020 핀 통일).

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `SolutionId` | UUID |
| Value Object | `MapPin` | 배경 버전@해시 핀 — **Draft부터 핀** ("움직이는 최신 참조" 상태 없음) |
| Entity | `Overlay` | **솔루션 소유 (1:1)** — 노드(정차/작업)·링크/엣지(경로)·포트/앵커(도킹·충전·픽)·존(교통규칙·속도·진입제한)·배치 |
| Value Object | `TrafficPolicy` | 트래픽 알고리즘/정책 — 오버레이(기하)와 독립 축 (같은 오버레이에 트래픽만 다른 변형 가능) |
| Value Object | `SolutionConfig` | 로봇 배정 + 관제 정책 + 소프트웨어 버전 핀 + 상시 규칙(OrderPattern) 참조 |
| Value Object | `PromotionState` | **Draft → (게이트 통과) → Live ⇄ (스위칭) → Retired/보존** (승격 축, ADR-020 축 3·4) |
| Value Object | `SolutionState` | Created / Running(Simulation) / Running(Live) / Stopped / Error (실행 축 — 승격 축과 별개) |
| Value Object | `EnvironmentProfile` | simulation / shadow / canary / live |
| Entity | `PromotionGate` | Replay, Benchmark, Contract Test, Compatibility Manifest, **Layout Integrity**(벽 통과 링크·도달 불가 노드 검출) 점검 결과 + 승인 이력 |

**불변식:**
- Running 상태에서 삭제 불가 — 먼저 정지 (BR-SOL-01)
- Environment Profile 전환은 Stopped 상태에서만 (BR-SOL-02)
- Promotion Gate 강제 승인 시 사유 필수 입력 + 감사 로그 (BR-SOL-03)
- **배경(CAD) 1개당 LIVE 솔루션의 "관제 연결" ≤ 1** (ADR-020 축 3을 ADR-022가 "관제 연결" 축으로 좁힘 — 임무 소유·라우팅과 무관)
- **게이트 = 검증 + active 전환** — 빌드/스냅샷 생성 단계 없음. Live = 게이트를 통과해 active 표시된 Draft(같은 핀)
- **재사용 = 복사(clone)** — 배경 핀 유지 + 오버레이/트래픽/정책/배정 deep copy → 이후 독립 수정. 공유되는 것은 배경뿐
- 롤백 = 직전 번들 재활성화 (별도 메커니즘 불필요)
- 배경 새 버전 적용 = 명시적 "배경 업데이트" 액션(재핀 + Layout Integrity 재검증) → 게이트 → 스위칭. 무음 전파 없음
- 게이트 = "무엇이 바뀌었든(SW/배경/오버레이/트래픽) 편집됨 → 프로덕션 적용 경계를 지키는 변경 승격 관문"으로 일반화 (ADR-020 축 6)

**상태 전이 (실행 축):**
```
Created → Running(Simulation) → Stopped
Created → Running(Live)       → Stopped
Running(*) → Error            → Stopped
Stopped → Running(*)          (재시작 가능)
```

- 돌고 있는 fleet의 원자적 런타임 전환(진행 임무 드레인·재경로·트래픽 규칙 교체)은 Fleet 서버(MS-005 계열) 영역 — 모델엔 두되 구현은 그쪽 (ADR-020 경계).

#### Aggregate: Equipment

**Root Entity:** `Equipment`

충전기, 셔터, 도어, 컨베이어, 엘리베이터, 워크스테이션 등 현장 고정 설비의 기준정보.

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `EquipmentId` | UUID |
| Value Object | `EquipmentKind` (구 `EquipmentType`) | Charger / SwapStation / Shutter / Door / Conveyor / Elevator / Workstation — **종류**. ADR-062(#182)부터 레퍼런스는 `EquipmentType` 애그리거트(`equipment_types` 행 = 종류 + 제조사 + 공유 spec, 종류마다 범용 시스템 행 시드) → 개체 `Equipment.type_id` |
| Value Object | `EquipmentProperties` | 타입별 속성 (JSON 유연 스키마) |

**불변식:**
- 참조 중인 Equipment 삭제 거부 (World Model에서 배치 중인 경우)
- World Model의 Equipment 배치 시 기준정보 ID와 매핑 필수
- **설비는 모델 층을 갖지 않는다 — 개체 한 층이다** (Master #146). 로봇은
  `RobotModel` ↔ `RobotInstance` 로 갈려 있지만 설비는 `Equipment` 하나이며,
  이는 미완이 아니라 **결정**이다. 근거는 §설비에 모델 층을 두지 않는 이유.
- **제조사는 개체가 든다** (`manufacturer_id`, ADR-030 Amendment 1) — 위 불변식의
  따름결과다. 붙일 모델 층이 없고, `EquipmentType` 은 종류이지 회사가 아니다.

##### ⚠ 대체됨 (2026-09-03 #182) — 설비는 세 층이다 ([ADR-062](adrs/ADR-062.md))

아래 #146 결정은 **"되살아나는 트리거"가 발동해 대체되었다**: 같은 *사양*(제조사·전원·치수)을 여러 설비에 반복
입력하는 것이 현장에서 실제로 아프다(1라인·2라인… 12라인·20라인 공장, Master #182). 트리거 문구대로 반복되는
것이 *사양*이면 모델(타입) 층이고, *통신 방식*이면 어댑터·프로파일(ADR-061)이다 — 둘을 그대로 갈랐다. 아래
본문은 결정의 이력으로 보존한다(`equipments.rs` 모듈 doc 개정 = TASK-173 S1).

##### 설비에 모델 층을 두지 않는 이유 (2026-08-09 #146, Master) — ⚠ ADR-062 로 대체

> *"모델 층을 가진다는 건 어느 정도 표준화 가능하다는 말인데, 설비는 어떤 제조업이냐,
> 어떤 공장이냐에 따라 모두 천차만별이라 모델을 가지면 오히려 복잡도만 높아질 것 같아서."*
> *"스피드 셔터, 충전기, 배터리 교체장치 등 모두 **인터페이스가 표준화하기 어려운 구조**야."*
> *"우리 쪽에서 설비한테 필요한 정보는 **가동 중이냐, 진입 허가** 등 단순성을 띈다."*

**모델 층은 「같은 것이 여럿」일 때 공유 사실을 한 곳에 두는 장치다.** 로봇은 그것이
실물로 돈다 — 모델을 고치면 재정의하지 않은 개체 전부가 상속하고 도는 플릿에 즉시
내려간다(ADR-039 ⑦, `robot_models` 갱신 경로). **설비는 그 조건이 서지 않는다:**

- **상속시킬 공유 사실이 없다.** `EquipmentProperties` 는 타입별 유연 스키마이고
  능력은 **개체가 선언한다**(ADR-038 — 판정은 (로봇 × 설비) 쌍마다). 실측상 이 애그리거트에
  모델로 올릴 칸이 **이미 없다.**
- **필요한 축이 개체의 현재 상태다.** *가동 중인가* · *진입을 허가하는가* 는 지금 그 한 대의
  사실이지 종류나 모델의 성질이 아니다.
- **표준화되지 않는 인터페이스는 어댑터가 받는다.** 그것이 포트·플러그인 아키텍처가 있는
  이유이고(ADR-016), 모델 층을 세우면 **같은 일을 두 곳에서** 하게 된다.

**되살아나는 트리거** — 같은 사실을 여러 설비에 반복 입력하는 것이 실제로 아플 때. 다만
그때 필요한 것이 「모델」인지 **어댑터 바인딩**인지를 먼저 가른다: 반복되는 것이 *사양*이면
모델이고, *통신 방식*이면 어댑터다. 지금까지 나온 것은 전부 후자다.

**그 어댑터가 살 자리는 이미 있다 — `device` 가 아니라 `facility` 다** (Master 질의
*"device 처럼?"*). 두 축이 이미 갈려 있다:

| 축 | 무엇 | 실물 |
| --- | --- | --- |
| **device** | **로봇 안**에 붙은 장치 | `ports/probe-device/` (brake · contactor · bms · joystick · protective_stop) |
| **facility** | **로봇 밖**, Fleet 이 직접 상대하는 현장 설비 | `ports/probe-charger/` — 주석이 *"as **facility** infrastructure (not robot devices)"* 로 명시 |

`ChargerPort` 는 **상태 기반·멱등**이다(매 틱 desired 재선언 → 드라이버가 그쪽으로 몬다,
`ContactorPort` 와 같은 철학 — 놓친 edge 가 설비를 잘못된 상태에 가두면 안 된다). 셔터·
배터리 교체장치·스토커가 전부 이 축이고, **`plugins/adapters/facilities/` 는 지금 README
하나만 있는 빈 자리**다. 모델군을 세우면 이 자리와 **같은 일을 두 곳에서** 하게 된다.

##### ⚠ 어휘가 현장을 다 담지 못한다 (2026-08-09 #146, Master 현장 지식)

Master: *"설비에 해당하는 **스토커, STK** 로 많이 부르는데 제조 완성품이나 반제품 등을
저장하는 창고 역할을 하는 이런 것들도 설비에 속하거든?"* · *"**STK-01에서 가져다 MCH-02번
설비에 가져다놔** 이런 건데."*

현재 `EquipmentType` 7종(`Charger` · `SwapStation` · `Shutter` · `Door` · `Conveyor` ·
`Elevator` · `Workstation`)에 **스토커도 가공설비(MCH)도 없다.**

**그리고 넓히는 것으로는 안 된다** (Master 후속): *"무궁무진하게 많지, 포장, 패키징,
폴리싱, 프레스 등 등등… **공장의 거의 모든 자동화 기계는 설비**라 볼 수 있지."* 몇 개를
더 넣어도 다음 공장에서 또 모자란다. **닫힌 어휘로는 설 수 없는 축이다.**

**대신 Master 가 표준화 지점을 지목했다:**

> *"대신 설비로 **입출력이 몇 개**씩 있을 수 있고, 설비 **내부에 버퍼를 몇 개**쯤 둘 수
> 있느냐? 의 차이일 수 있는 **그런 지점을 우리는 표준화 공략** 시켜야지."*

| 축 | 표준화되나 | 어디에 살아야 하나 |
| --- | --- | --- |
| **종류** (포장 · 폴리싱 · 프레스 · STK · MCH …) | ❌ 무궁무진 | **라벨** — 열어 둔다 |
| **로봇이 어떻게 주고받는가** (입출력 수 · 내부 버퍼 수) | ✅ **공략 지점** | **능력 + `Capacity`** |

**즉 종류는 열고, 판정은 능력이 든다.** 실측이 이를 지지한다 — `equipment_type` 을
**판정에** 쓰는 곳은 `fleet/src/bin/serve.rs` 의 `CHARGER` 문자열 비교 **두 줄뿐**이고
그것도 원래 능력으로 물어야 맞다. 나머지 소비처는 필터·표시·동적 폼 스키마이며,
`equipment_types` 는 **정적 목록 + null 스키마 raw-JSON 폴백**을 이미 갖고 있다(TASK-058 §C).

⚠ **그런데 그 낱말이 지금 없다** — 능력 카탈로그 12종 중 **설비가 선언 가능한 것은
`payload-presence-detection` 하나**다(`def(id, robot, equipment)` 에서 `equipment: true`
인 항목이 그것뿐). 입출력 수·버퍼 수를 적을 자리가 **비어 있다.** 정량 축은
`task_command_domain_model` §E2 가 **`Capacity`/`Attribute` 2층**으로 이미 설계했고
(**「슬롯 수」가 곧 버퍼 수**) 매칭 2단도 적혀 있으나 **구현되지 않았다**(AB-2 —
현행 `can_perform` 은 이산 능력만 본다). → 이월 **B49**.

⚠ **스토커는 모델 층 결정을 뒤집지 않는다** — 스토커의 「여러 칸」은 *같은 물건이 여럿*이
아니라 **개체 하나 안의 구조**다. 그것은 모델이 아니라 `slot` 이고, `TaskBinding` 이 이미
그 이름으로 적어 두었다(아래).

**그리고 더 큰 것이 이 예시에 들어 있다** — *"STK-01에서 가져다 MCH-02에 놔"* 는 설비가
**작업의 출발지·목적지로 지목되는 것**이다. `task_command_domain_model` §E1 이 그 계약을
이미 설계했다(`TaskBinding { node?, zone?, equipment_id?, payload?, slot? }`). **그런데
구현이 없다** — `fleet/src/task.rs` 의 `target` 은 여전히 `Option<String>` 이고 Fleet 의
task 도메인은 설비를 참조하지 않는다. 지금 `"STK-01"` 은 **아무것과도 안 이어진 문자열**이라,
*가동 중인가 · 진입을 허가하는가* 를 물을 상대가 작업 쪽에 없다.

---

#### Aggregate: SwPackage

**Root Entity:** `SwPackage`

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `PackageId` | UUID |
| Value Object | `PackageSignature` | Ed25519 서명 |
| Value Object | `PackageHash` | SHA-256 무결성 해시 |
| Value Object | `TargetDeviceType` | 대상 장치 타입 |
| Value Object | `SwVersion` | SemVer |

**불변식:**
- OTA 서명 검증 실패 시 배포 즉시 거부 — 예외 없음 (BR-SOL-04)

#### Aggregate: WorkInstructionPack

**Root Entity:** `WorkInstructionPack`

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `PackId` | UUID |
| Value Object | `InstructionStep` | 이동 / 인식 / 조작 / 확인 순차 흐름 |
| Value Object | `PackHash` | SHA-256 무결성 해시 |
| Value Object | `ApprovalState` | Draft → Review → Approved |
| Value Object | `ZoneBinding` | Zone ID + Pack 버전 매핑 |

**불변식:**
- Approved 상태만 솔루션에서 사용 가능
- 해시 불일치 시 절대 실행하지 않음 — 안전 중단 (BR-ROB-06)
- Approved 시 이전 버전 자동 비활성 (BR-SOL-08)

#### Aggregate: Organization (신규 — #084/#086, 기준정보)

**Root Entity:** `Organization`

**용도 중립 그룹/식별 라벨.** 고객사로 고정하지 않는다 — 고객사일 수도, 고객사 내부 부서/팀일 수도 있으며 사용자가 자기 단위로 정해 쓴다(#086 §12). 벤더 내부 시뮬레이션 서버가 현장별 데이터셋(CAD·설비·작업)을 그룹화한다.

> **구현 현황(ADR-030, #112)**: 라벨 스레딩 **구현 완료**. #094 는 소비처 부재(YAGNI)를 근거로 스레딩을 미뤘고 그 판단은 그때 옳았다 — 기준정보 아홉 화면이 조직별 조회를 요구하면서 트리거가 도래했다. 아래 서술은 실제 형상이다.

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `OrgId` | UUID |
| Value Object | `OrgProfile` | 명칭 · 코드 · 연락처 · 메모 |
| Value Object | `OrgState` | `Active` / `Inactive` — 비활성 = **새 참조를 받지 않음**(기존 참조는 유지) |

**불변식:**
- **조직 = 라벨이다. 격리·권한·과금 경계가 아니다** — **어떤 쿼리도 조직으로 행을 숨기지 않는다.** 접근 통제는 전적으로 사용자 역할이 한다. 참조의 목적은 **필터링 편의**뿐이다 (실제 멀티테넌시는 별도 ADR 후속, 파킹)
- 조직에 **사람 필드(담당자)를 두지 않는다** — 조직이 권한을 가진 것처럼 읽혀 위 불변식을 스스로 무너뜨린다
- 각 엔티티의 org 참조는 **전부 선택적(nullable)**. 대상은 **현장·고객 데이터 8종**(사용자 · 배경 · 로봇 **개체** · 운반물 **개체** · 설비 · 작업지시서 · 작업양식 · 솔루션), **벤더 전역 카탈로그 3종은 제외**(로봇 모델 · 운반물 모델 · 소프트웨어). 판별 원칙 = *"특정 현장·고객의 것인가, 벤더 카탈로그인가"*
- 사용자의 조직은 **폼에서만 필수**다(운영 정책). 스키마 제약으로 올리지 않는다 — `NOT NULL` 은 조직 없는 모든 유입 경로에 sentinel 조직을 만들어 낸다
- 참조 삭제 정책은 **`RESTRICT`** — 라벨이 사라져도 데이터는 남아야 하는데 `SET NULL` 이면 어느 라벨이었는지가 조용히 증발한다. 대신 삭제를 막고 **무엇이 몇 건 참조 중인지 말한다**
- 솔루션의 조직과 그 솔루션이 핀한 배경의 조직은 **서로 다를 수 있다** — 독립된 객체에 붙은 독립된 라벨이며 일치 규칙은 없다
- 계층(상위 조직 참조)은 **이번 범위 밖**(ADR-030 축 5) — 재귀 필터가 조직 필터의 전 목록 쿼리를 바꾸므로 실제 트리와 소비처가 확인될 때 추가한다

#### Aggregate: JobTemplate (신규 — ADR-021, 기준정보)

**Root Entity:** `JobTemplate`

저장된 재사용 **임무 골격**(L3). 사용은 선택 — 관제에서 파라미터를 채워 임무를 생성한다("관제에서 임무 생성 →" 핸드오프, 인스턴스화 개념 없음). 작업지시서(WorkInstructionPack)와는 별개 레퍼런스 — 템플릿 스텝이 Pack을 참조할 수 있다(StepKind::PackRef).

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `TemplateId` | UUID |
| Value Object | `MissionSkeleton` | 스텝 시퀀스/DAG 골격 + 파라미터 슬롯 |
| Value Object | `TemplateVersion` | 버전 계보 (버전/승인 계보 서브컴포넌트 공유) |
| 참조 | `payload_id` | 이 작업양식의 주문이 싣는 운반물 타입 하나(선택 · ADR-086 D5). 비면 정하지 않음 |

**불변식:**
- 템플릿은 정의(기준정보) — 실행(Mission/Task)은 운영 소속. 인스턴스 tier 없음
- 스텝의 Pack 참조는 Approved Pack만 허용 (WorkInstructionPack 불변식 연동)

#### Aggregate: OrderPattern (상시 규칙 — 소유 이관 #084 §9.1, 구 §3.10 HostSim 소유)

> **구현 위치(#580 확인):** 이 애그리거트는 가상 주문 서버의 `Schedule`(`servers/order-sim/src/lib.rs` — 출발지 · 목적지 · 운반물 종류 · 주기 · 흔들림)로 구현되었다. 솔루션 소유 · Run Bundle 핀은 아직 없다(공개 뒤 비교 화면 · 새 시드 몫 · 이월 B60). 운영 > 규칙 메뉴는 지웠다(#580).

**Root Entity:** `OrderPattern`

"조건/시각 → 주문 자동 생성" 상시 규칙 묶음. **데이터 소유 = Solution BC** — 규칙은 솔루션 구성물이며 Run Bundle에 핀된다(트래픽 정책과 동일 취급 → 라이브 시 활성·복사 시 따라옴·Replay 결정론). 메뉴 배치 = 운영 > 규칙(접근 패턴 축, ui_spec §3.5). 소비자 = HostSim Generator(시뮬 시나리오)와 관제(라이브 자동 주문).

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `PatternId` | UUID |
| Entity | `OrderRule` | 개별 Order 생성 규칙 (아래 참조) |
| Value Object | `PatternName` | 시나리오 이름 (예: "물류센터 피크 시나리오") |

**OrderRule 구성:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `RuleId` | UUID |
| Value Object | `Source` | 출발지 (AnchorId 또는 ZoneId) |
| Value Object | `Destination` | 목적지 (AnchorId 또는 ZoneId) |
| Value Object | `GenerationPattern` | Uniform (간격) / Random (포아송) / Peak (시간대별) |
| Value Object | `Interval` | Duration (Uniform일 때 — 예: 20분) |
| Value Object | `PayloadSpec` | 운반물 타입, 무게 (optional) |
| Value Object | `Priority` | Low / Normal / High / Urgent |

**불변식:**
- Order 발생은 sim_time 기반 — wall-time 기반 타이머 사용 금지 (BR-OSIM-02)
- OrderRule은 OrderPattern 밖에서 독립적으로 존재하지 않음
- Source와 Destination은 World Model에 존재하는 Anchor 또는 Zone이어야 함
- 규칙은 솔루션 소유 — Run Bundle 핀 대상 (ADR-020 축 4)

---

### 3.8 BC: Fleet — `servers/fleet`

core 크레이트(World, Event, Clock, Adapter, Orchestration)를 조립하여 관제 서버를 구성하면서, 운영 중 발생하는 고유 도메인 객체를 소유한다. Orchestration BC의 Plugin이 **정책**(어떻게 판단할 것인가)을 담당한다면, Fleet BC는 **운영 사실**(무슨 일이 일어났는가)을 담당한다.

#### Aggregate: TrafficIncident

**Root Entity:** `TrafficIncident`

교통 교착(Deadlock), 혼잡(Congestion) 등 로봇 간 이동 충돌 상황이 실제로 발생했을 때 이를 추적·해소하는 객체.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `IncidentId` | UUID |
| Value Object | `IncidentType` | Deadlock / Congestion / ZoneBlockage |
| Value Object | `InvolvedRobot` | 관련 로봇 ID + 당시 위치 + 당시 Task |
| Value Object | `InvolvedZone` | 관련 Zone ID |
| Value Object | `IncidentState` | Detected → Resolving → Resolved |
| Value Object | `Resolution` | Yielded (양보) / Rerouted (우회) / Reassigned (재할당) / ManualIntervention (수동 개입) |
| Value Object | `DetectedAt` | SimTime |
| Value Object | `ResolvedAt` | SimTime (optional) |

**불변식 (Invariants):**

- 관련 로봇은 1대 이상
- Resolution 없이 Resolved 전환 불가
- 동일 로봇이 동시에 2개 이상 Deadlock Incident에 포함될 수 있음 (연쇄 교착)

**상태 전이:**
```
Detected → Resolving (해소 전략 선택)
Resolving → Resolved (해소 완료)
Resolving → Detected (해소 실패, 재탐지)
```

**도메인 이벤트:**

| 이벤트 | 트리거 조건 | 설명 |
|--------|-----------|------|
| `TrafficIncidentDetected` | DeadlockDetectionService가 교착/혼잡 탐지 | |
| `TrafficIncidentResolving` | 해소 전략 선택·실행 시작 | |
| `TrafficIncidentResolved` | 해소 완료 | |

#### Aggregate: ResourceLease

**Root Entity:** `ResourceLease`

충전기, 엘리베이터, 협소 구간 등 동시에 하나의 주체만 사용할 수 있는 상호배타 자원의 점유·해제 인스턴스.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `LeaseId` | UUID |
| Value Object | `ResourceId` | 대상 자원 (Equipment ID 또는 Zone ID) |
| Value Object | `ResourceType` | Charger / Elevator / NarrowPassage / DockingPoint |
| Value Object | `LeaseholderRobotId` | 점유 로봇 UUID |
| Value Object | `LeaseState` | Reserved → Active → Released / Expired |
| Value Object | `LeaseTimeout` | Duration — 만료 시 자동 해제 |
| Value Object | `AcquiredAt` | SimTime |
| Value Object | `ExpiresAt` | SimTime |

**불변식 (Invariants):**

- 동일 자원에 동시 Active lease는 최대 1개 (상호 배제)
- Timeout 만료 시 자동 Released + 점유 로봇에 경고 (BR-FLT-08)
- lease 없이 상호배타 자원 진입 불가

**상태 전이:**
```
Reserved → Active (로봇이 자원 도착)
Active → Released (로봇이 자원 사용 완료)
Active → Expired (timeout 만료, 자동 해제)
Reserved → Cancelled (취소)
```

**도메인 이벤트:**

| 이벤트 | 트리거 조건 | 설명 |
|--------|-----------|------|
| `ResourceLeaseAcquired` | 로봇이 자원 예약 | |
| `ResourceLeaseActivated` | 로봇이 자원 도착·사용 시작 | |
| `ResourceLeaseReleased` | 사용 완료·해제 | |
| `ResourceLeaseExpired` | timeout 만료 | |

#### Aggregate: EnergySchedule

**Root Entity:** `EnergySchedule`

운영 중 생성되는 에너지 보충 계획 인스턴스. 어떤 로봇이 언제 어느 스테이션에서 어떤 방식으로 에너지를 보충할지를 결정·추적한다.

**구성 요소:**

| 타입 | 이름 | 설명 |
|------|------|------|
| Value Object | `ScheduleId` | UUID |
| Value Object | `RobotId` | 대상 로봇 |
| Value Object | `StationId` | 배정된 스테이션 (Equipment ID — Charger 또는 SwapStation) |
| Value Object | `ReplenishmentType` | Charge (충전) / BatterySwap (배터리 교체) |
| Value Object | `ScheduleTrigger` | Scheduled (지정 시간) / AutoSOC (SOC 임계치) / Opportunistic (대기 시간) |
| Value Object | `ScheduleState` | Planned → MovingToStation → Replenishing → Completed / Cancelled |
| Value Object | `TriggerSOC` | 보충 트리거 SOC (%) |
| Value Object | `TargetSOC` | 목표 SOC (%) |

**불변식 (Invariants):**

- 스테이션 가용성 확인 후에만 Planned 가능 (ResourceLease와 연동)
- 보충 중 로봇 상태는 Busy (Task 할당 대상에서 제외)
- BatterySwap 시 SwapStation의 배터리 재고 확인 필요

**상태 전이:**
```
Planned → MovingToStation (스테이션 이동 Task dispatch)
MovingToStation → Replenishing (도착, 충전 또는 교체 시작)
Replenishing → Completed (목표 SOC 도달 또는 교체 완료)
* → Cancelled (긴급 Task, 스테이션 장애 등)
```

**도메인 이벤트:**

| 이벤트 | 트리거 조건 | 설명 |
|--------|-----------|------|
| `EnergyScheduled` | 보충 계획 생성 | |
| `EnergyReplenishStarted` | 충전 또는 교체 시작 | |
| `EnergyReplenishCompleted` | 목표 SOC 도달 또는 교체 완료 | |
| `EnergyScheduleCancelled` | 취소 | |

---

### 3.9 BC: Agent — `servers/agent`

#### Aggregate: AgentRegistration

**Root Entity:** `AgentRegistration`

| 타입 | 이름 | 설명 |
|------|------|------|
| Entity | `ManagedSw` | 관리 대상 SW (이름, 현재 버전, 상태) |
| Value Object | `DeviceInfo` | 디바이스 타입, 시리얼 번호 |
| Value Object | `RolloutChannel` | canary / live |
| Value Object | `DeviceHealth` | CPU, 메모리, 저장장치 사용량 |
| Value Object | `UpdateState` | Idle → SafetyCheck → Downloading → Installing → HealthCheck → Completed / RollingBack |

**불변식:**
- 안전 조건 미충족 시 업데이트 절대 진행하지 않음 (BR-AGT-01)
- 헬스체크 실패 시 자동 롤백 (BR-AGT-02)
- canary 채널 성공 후 live 채널 진행 (BR-AGT-03)
- 에이전트 ↔ 관리 대상 SW 통신은 양방향 (BR-AGT-04)

**업데이트 상태 전이:**
```
Idle → SafetyCheck → Downloading → Installing → HealthCheck → Completed
                                                            → RollingBack → RollbackCompleted
                                                                         → RollbackFailed
SafetyCheck → Rejected (안전 조건 미충족)
Downloading → Failed (다운로드/검증 실패)
Installing → Failed → RollingBack
```

---

### 3.10 BC: HostSim — `servers/host-sim`

#### Order Generator (OrderPattern 소유 이관 — #084 §9.1)

`OrderPattern` 애그리거트의 **소유는 Solution BC로 이관**되었다(§3.7 참조 — 규칙 = 솔루션 구성물, Run Bundle 핀 대상). HostSim은 솔루션이 소유한 OrderPattern을 소비하는 **Generator 서비스**다: sim_time 기준으로 모든 Rule을 순회하며 Order를 생성해 관제(Orchestration)에 전송한다(Conformist).

| 서비스 | 책임 | 입력 | 출력 |
|--------|------|------|------|
| `OrderGenerator` | Rule 순회 → sim_time 기반 Order 생성 | OrderPattern (Solution 소유, Run Bundle 핀) + SimClock | Order (gRPC → Orchestration) |

**불변식:**
- Order 발생은 sim_time 기반 — wall-time 기반 타이머 사용 금지 (BR-OSIM-02)
- Generator는 OrderPattern을 수정하지 않는다 (읽기 전용 소비)

---

## 4. 컨텍스트 간 관계

### 4.1 관계 맵

| 관계 | Upstream (제공) | Downstream (소비) | 패턴 | 통신 |
|------|----------------|-------------------|------|------|
| World ← Solution | Solution (WorldPack 생성 — 배경 핀 + 오버레이 합성, ADR-020) | World (IR 로딩) | OHS | gRPC (fleet 서버 경유) |
| Solution → HostSim | Solution (OrderPattern — 솔루션 소유, Run Bundle 핀) | HostSim (Generator가 읽기 전용 소비) | Customer/Supplier | gRPC |
| Adapter ← Orchestration | Adapter (Trait 정의) | Orchestration (dispatch/interrupt 호출) | Published Language | in-process |
| Adapter ← Robot | Adapter (Trait 정의) | Robot (Trait 구현, 도메인 로직) | Published Language | in-process |
| World ← Robot | World (IR 질의 API) | Robot (경로계획 시 Zone/Route 참조) | Shared Kernel | in-process |
| Robot → World | Robot (인지 데이터) | World (Operational Layer 갱신) | Shared Kernel | Event 경유 |
| World → Robot | World (동기화 상태) | Robot (로컬 월드 갱신) | OHS | Fleet → MQTT 브로드캐스트 |
| Event ← Robot | Event (이벤트 기록 API) | Robot (RobotStateUpdated 등 발행) | Shared Kernel | in-process |
| World ← Orchestration | World (Zone/Route 질의 API) | Orchestration (경로·Zone 기반 의사결정) | Shared Kernel | in-process |
| Event ← Orchestration | Event (EventLog 쓰기 API) | Orchestration (이벤트 기록) | Shared Kernel | in-process |
| Clock ← Event | Clock (sim_time 제공) | Event (이벤트 타임스탬프) | Shared Kernel | in-process |
| Clock ← Orchestration | Clock (sim_time 제공) | Orchestration (실행 타이밍) | Shared Kernel | in-process |
| Fleet ← Orchestration | Orchestration (Mission/Task 타입) | Fleet (운영 도메인에서 사용) | Shared Kernel | in-process |
| Solution → Fleet | Solution (기동/정지 명령) | Fleet (실행) | Customer/Supplier | gRPC |
| Solution → Simulation | Solution (가상 로봇 구성) | Simulation (실행) | Customer/Supplier | gRPC |
| Solution ↔ Agent | Solution (OTA 배포 명령, 등록 관리) / Agent (헬스 보고, 버전 보고) | 양방향 | Customer/Supplier | gRPC + HTTP (파일) |
| HostSim → Orchestration | HostSim (Order 전송) | Orchestration (Order 수신) | Conformist | gRPC |
| Adapter ← Fleet | Adapter (VDA5050/Sim 구현) | Fleet (Adapter 인스턴스 조립) | OHS | MQTT / in-process |
| Client → core/* | core/* (WASM 공개 API) | Client (호출) | Published Language | WASM |

### 4.2 Anti-Corruption Layer

| ACL | 위치 | 변환 책임 |
|-----|------|----------|
| **Protocol Abstraction Layer** | `plugins/adapters/*` | Probe 내부 모델(Level 1) ↔ Protocol 메시지(Level 2: VDA5050/ROS2/Custom) |
| **Order Adapter** | `servers/fleet` (Orchestration 구현) 내부 | 외부 Order → Probe Mission 변환 |

---

## 5. 도메인 서비스

### 5.1 Core 도메인 서비스

| 서비스 | BC | 책임 | 입력 | 출력 |
|--------|-----|------|------|------|
| `WorldQueryService` | World | IR 질의 (Zone 검색, Route 탐색, 충돌/점유/접근성) | WorldModel + 질의 조건 | Zone 목록 / 경로 / bool |
| `ReplayEngine` | Event | Run Bundle 기반 재생 (Step/Pause/Fast-forward) | RunBundle + 제어 명령 | Event 스트림 재생 |
| `KpiCalculator` | Event | KPI 3축 산출 | EventLog | KpiReport (Makespan, Utilization, Autonomy) |
| `OrchestrationEngine` | Orchestration | Mission을 sim_time 위에서 실행 상태로 전개 | Mission + Plugin Set | Task dispatch + Events |
| `DualWriteService` | Event | Event를 파일(1차) + DB(2차)에 동시 기록 | ProbeEvent | 쓰기 완료 |

### 5.2 Fleet BC 도메인 서비스

| 서비스 | BC | 책임 | 관련 Aggregate |
|--------|-----|------|---------------|
| `DeadlockDetectionService` | Fleet | 경로·자원 점유 그래프 분석, 교착 상태 예측·해소 | TrafficIncident |
| `ResourceReservationService` | Fleet | 상호배타 자원 lease 발급·만료·해제 | ResourceLease |
| `EnergyService` | Fleet | SOC 모니터링, 에너지 보충 스케줄링 (충전/배터리 교체), 스테이션 배정 | EnergySchedule |
| `CircuitBreakerService` | Fleet | 연속 실패 로봇 자동 격리·복귀 | — (상태 패턴) |
| `WorldSyncService` | Fleet | 로봇 인지 데이터 수집 → World Operational Layer 갱신 → 타 로봇에 브로드캐스트 | — (WorldModel 경유) |

### 5.3 Robot BC 도메인 서비스

| 서비스 | BC | 책임 | 저장소 |
|--------|-----|------|--------|
| `TelemetryService` | Robot | 센서 데이터 수집·기록 (위치, 속도, 배터리, LiDAR 등 time-series) | InfluxDB (7일 보존) |
| `LocalStateService` | Robot | 로봇 설정·실행 이력 관리 | SQLite |
| `ManualControlService` | Robot | 수동 조작 입력 수신 → 안전 제약 적용 → MotorController 전달. InputSource 추상화 (LocalJoystick / OnboardInput / RemoteInput) | — |

### 5.4 서버 Application 서비스

| 서비스 | 서버 | 책임 |
|--------|------|------|
| `SolutionLifecycleService` | solution | 솔루션 생성·시작·정지·모니터링, Environment Profile 전환 |
| `OtaDeploymentService` | solution | 소프트웨어 검증·배포 명령 발행 |
| `PromotionService` | solution | Promotion Gate 자동 점검 + 승인 처리 |

---

## 6. 공유 커널 (Shared Kernel)

### 6.1 WASM 공유 대상 크레이트

| 크레이트 | WASM target | 클라이언트 용도 |
|---------|-------------|---------------|
| `probe-world` | `wasm32-unknown-unknown` | IR 파싱, 좌표 변환, Zone 질의, 충돌 검사 |
| `probe-event` | `wasm32-unknown-unknown` | ProbeEvent 타입 공유, KPI 표시 |

**같은 판정 = 같은 시뮬레이션(ADR-112)** — 콘솔과 서버가 같은 검출 · 평가 코드를 쓰게 하려고 WASM 으로 공유한다 · 콘솔에서 같은 판정을 따로 구현하지 않는다 · 콘솔이 아직 부르지 않는 바인딩도 설계의 일부.

WASM 빌드 시 I/O, 네트워크, 파일 시스템 의존을 제거해야 한다. 크레이트 내부에서 `#[cfg(target_arch = "wasm32")]` 조건부 컴파일로 분리한다.

### 6.2 공유 타입 원칙

- `SimTime`, `WorldPackHash`, `MessageEnvelope`: probe-clock / probe-world / probe-fleet-interface에서 각각 정의하되, re-export로 단일 import 경로 제공
- `Capabilities`, `CapabilityId`: ports/probe-fleet-interface에서 정의, Solution BC에서 그대로 사용 (Conformist)
- `ProbeEvent` enum: probe-event에서 정의, 모든 BC에서 소비

---

## 7. 가정 (Assumptions)

| ID | 가정 | 영향 |
|----|------|------|
| ASM-DM-001 | `core/probe-robot` 크레이트로 robot/simulation 간 코드 공유가 Cargo workspace에서 정상 동작한다 | 크레이트 분리 전략 |
| ASM-DM-002 | probe-world, probe-event는 WASM 빌드가 가능한 수준으로 I/O 의존을 분리할 수 있다 | 크레이트 설계 |
| ASM-DM-003 | Plugin Trait 시그니처는 `&self` + Core 제공 컨텍스트만으로 충분하다 (side-effect 없는 pure function) | Plugin 인터페이스 |
| ASM-DM-004 | gRPC (tonic)가 서버 간 통신의 기본 프로토콜이다 (Design Phase 확정 대상) | proto/ 구조 |

---

## 8. 미확정 사항 (Open Questions)

| ID | 항목 | 질문 | 상태 |
|----|------|------|------|
| OQ-DM-001 | Event Log 2차 저장소 | TimescaleDB vs 대안 비교 → ADR-003 | Open |
| OQ-DM-002 | Plugin Trait 시그니처 | async 여부, 입출력 타입 상세 | Open — 해소 경로 = TASK-152 ③(알고리즘 포트 Result화, #091) |
| OQ-DM-003 | 클라이언트 ↔ 서버 통신 | gRPC-Web vs WebSocket vs 혼합 | Open |
| OQ-DM-004 | Fleet 서버 수평 확장 | Zone Affinity / Hand-off 크레이트 분리 여부 | Open (Fleet BC 확정으로 분리 기반 확보) |
| OQ-DM-005 | Robot [lib] 경계 | core/probe-robot으로 승격 완료. 전체 로봇 도메인 로직 포함 | Resolved |
| OQ-DM-006 | Equipment Aggregate | Solution BC 내 독립 Aggregate로 확정 | Resolved |
| OQ-DM-007 | Fleet/Robot 크레이트 분리 | Fleet 고유 도메인을 probe-fleet으로 분리할지 servers/fleet/src/domain/에 유지할지. Robot은 core/probe-robot으로 확정 | Open (Fleet만 미결) |
| OQ-DM-008 | ADR-020 데이터모델 상세 | 오버레이 소유 경계 최종형 · 복사 계보(provenance) 추적 여부 · 트래픽 정책 서브엔티티화 · 배경버전/번들 DB 스키마 | Open (TASK-141에서 이월 — 후속 데이터모델 설계 or MS-006 진입 시) |
| OQ-DM-009 | ADR-021 상세 | thin `Order`와 리치 수동 저작 정합(`OrderSource::Manual` 도입 여부) · TaskDag 제어흐름 확장(분기·동기·보상 = TASK-146) · MissionGroup 실시간 결합 제어 | Open (구현 시) |

---

## 9. 관련 근거 / 출처 (Evidence & Sources)

| ID | 근거 | 출처 문서 | 비고 |
|----|------|----------|------|
| SRC-DM-001 | RobotAdapter Trait dispatch/interrupt 이원 구조 | ADR-001 | §3.4 |
| SRC-DM-002 | Capability 동적 HashSet + Well-Known 상수 | ADR-002 | §3.4 |
| SRC-DM-003 | 크레이트 구조 원안 | INT-002 §제약조건, INT-003 §제약조건, INT-004 §제약조건 | §1 |
| SRC-DM-004 | 도메인 용어 | `domain_glossary.md` (39개 용어, 8개 도메인 규칙) | 전체 |
| SRC-DM-005 | 기능 명세 시나리오 | `functional_spec.md` (7 FUNC-*) | §3 Aggregate 도출 |
| SRC-DM-006 | 요구사항 명세 | `requirement_spec.md` (152건) | §3 불변식 도출 |
| SRC-DM-007 | 기술 스택 | `tech_stack.md` | §1 크레이트 구조 |
| SRC-DM-008 | 핀 통일 레이아웃 모델 (Map/Overlay/Run Bundle, 게이트 일반화) | ADR-020 (개정 #084) | §3.2, §3.7 (v1.2) |
| SRC-DM-009 | 작업 명령 도메인 (3-tier, StepKind, JobTemplate/MissionGroup, L0~L4) | ADR-021, `task_command_domain_model.md` | §3.6, §3.7 (v1.2) |
| SRC-DM-010 | 크로스맵 임무 / 라이브 = 관제 연결 축 | ADR-022 | §3.6, §3.7 (v1.2) |
| SRC-DM-011 | 조직 = 용도 중립 라벨 · 규칙 소유 = 솔루션 | `design_decisions_solution_client.md` §9.1/§10.6/§12 | §3.7, §3.10 (v1.2) |
