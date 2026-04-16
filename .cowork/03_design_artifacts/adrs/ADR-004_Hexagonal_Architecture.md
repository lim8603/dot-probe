# ADR-004: Hexagonal Architecture + DDD 전술 패턴 채택

> 아키텍처 의사결정 기록 — 왜 이 결정을 했는가를 미래의 우리에게 남기는 문서

---

## ADR ID
`ADR-004`

## 제목
프로젝트 전체 아키텍처로 Hexagonal Architecture(Ports & Adapters) + DDD 전술 패턴 + Event Sourcing 하이브리드 채택

## 상태
`Accepted`

## 날짜
2026-04-04

---

## ADR 필요성 판단

- [x] 제약: 이 결정이 이후 선택 가능 범위를 장기적으로 좁히는가?
  — 모든 크레이트의 의존 방향, 모듈 구조, 테스트 전략을 규정한다.
- [x] 확장성: 이후 기능 확장, 성능 확장, 구조 분리에 장기 영향을 주는가?
  — 새 프로토콜 어댑터, 알고리즘 플러그인, 서버 추가 시 구조가 이 결정에 의존한다.
- [x] 위 축 중 하나라도 장기적이고 되돌리기 어렵거나, 두 축 이상이 함께 얽혀 있어 ADR로 남길 가치가 있다.

---

## Context (맥락)

Probe는 Define → Design → Build 단계를 거치며 10개 Bounded Context, 19개 Aggregate, 크레이트 의존 방향(domain_model.md §1.3)을 정의했다. 그러나 **전체 아키텍처 패턴**을 명시적으로 선언하지 않았다.

현재 문제:
1. **아키텍처 패턴 미선언** — DDD 전략 패턴(BC, Context Map)은 있지만, 전술 패턴(Aggregate Root, Repository, Domain Service)과 아키텍처 레이어 규칙이 없음
2. **의존성 방향 규칙 비명시적** — domain_model.md에 다이어그램은 있으나 "위반 시 컴파일 에러" 수준의 강제 규칙이 없음
3. **폴더 구조 불일치** — 설계는 `core/` / `plugins/` / `adapters/` / `servers/` 분리를 정의했으나, 실제 구현은 `crates/` flat 구조
4. **Event Sourcing 위치 미정** — 개념설계(직무발명신고서 발명 #3)에서 이벤트 소싱 기반 결정론적 상태 재현을 핵심 기능으로 정의했으나, 구현 아키텍처에서의 역할이 명확하지 않음

MS-002(Robot Adapter Layer)부터 adapter, plugin, server가 등장하므로, 지금 확정하지 않으면 구조 혼란이 커진다.

---

## Decision (결정)

### 1. Hexagonal Architecture (Ports & Adapters) 채택

```
                    ┌─────────────────────────────────────┐
                    │         Driving Side (외부 → 도메인)  │
                    │   servers/*, client/                  │
                    │   (gRPC handlers, REST, WebSocket)   │
                    └──────────────┬──────────────────────┘
                                   │ uses
                    ┌──────────────▼──────────────────────┐
                    │        Application Layer              │
                    │   Use Cases / Command Handlers        │
                    │   (서버 크레이트 내부)                  │
                    └──────────────┬──────────────────────┘
                                   │ depends on
            ┌──────────────────────▼──────────────────────────┐
            │                  Domain (Core)                    │
            │   core/* — 순수 도메인 로직, 외부 I/O 없음          │
            │                                                   │
            │   Ports (Trait 정의):                              │
            │   ├ RobotAdapter (ADR-001)                        │
            │   ├ PluginScheduler, PluginPlanner, PluginTraffic │
            │   └ Repository Trait — 서버 구현 시점에 추출 (YAGNI) │
            │                                                   │
            │   Domain Types:                                   │
            │   ├ WorldModel, RouteGraph, Zone, Equipment       │
            │   ├ ProbeEvent, EventLog, RunBundle, KpiReport    │
            │   ├ SimClock, SeededRng, DeterminismLevel         │
            │   ├ Mission, TaskDAG, Order                       │
            │   └ RobotState, Capability, TaskSpec              │
            └──────────────────────┬──────────────────────────┘
                                   │ implemented by
                    ┌──────────────▼──────────────────────┐
                    │        Driven Side (도메인 → 외부)     │
                    │   plugins/*  — 알고리즘 구현체         │
                    │   adapters/* — 프로토콜 구현체         │
                    │   (DB, Redis, MQTT, File I/O)        │
                    └─────────────────────────────────────┘
```

**핵심 규칙: 의존성은 안쪽을 향한다.**
- `servers/` → `core/`, `plugins/`, `adapters/` (조립)
- `plugins/` → `core/` (Trait 구현)
- `adapters/` → `core/` (Trait 구현)
- `core/` → 외부 크레이트 없음 (std, serde 등 유틸리티만 허용)
- `client/` → `core/` (WASM)
- `proto/probe-proto` → 독립 (proto만 참조하는 외부 프로젝트 가능)

### 2. DDD 전술 패턴 적용 기준

| 패턴 | 적용 | Probe에서의 표현 |
|------|------|-----------------|
| **Aggregate Root** | O | `WorldModel`, `EventLog`, `SimClock`, `Mission`, `RobotState` — 각 BC의 일관성 경계 |
| **Value Object** | O | `Pose`, `Polygon`, `SimTime`, `EventId`, `WorldPackHash` — 불변, 동등성 비교 |
| **Domain Event** | O | `ProbeEvent` 18종 — 이미 구현됨, Event Sourcing의 기록 단위 |
| **Repository (Port)** | △ | 서버 구현 시점에 필요한 Trait을 core에서 추출 (YAGNI — 미리 정의하지 않음) |
| **Domain Service** | O | `RouteGraph::shortest_path()`, KPI 계산 — 단일 Aggregate에 속하지 않는 도메인 로직 |
| **Factory** | △ | `RunBundle::new()`, `WorldModel::from_json()` — 복잡한 생성 로직이 있을 때만 |
| **Application Service** | O | 서버 크레이트의 Use Case 핸들러 — 도메인 객체 조합, 트랜잭션 경계 |

**적용하지 않는 것:**
- Specification 패턴 — 현재 복잡한 질의 조건 불필요
- CQRS — 시뮬레이션은 단일 프로세스 순차 처리. 쓰기/읽기 모델 분리의 실익 없음

### 3. Event Sourcing — 하이브리드 채택

개념설계(직무발명신고서 발명 #3)에서 "이벤트 소싱 기반 결정론적 상태 재현"을 핵심 기능으로 정의했다. Probe는 순수 Event Sourcing도 아니고 단순 이벤트 로깅도 아닌 **하이브리드 모델**을 채택한다.

#### 3.1 실행 시점과 재생 시점의 역할 분리

```
실행 시점 (Simulation Runtime)
─────────────────────────────────────────────
  SimClock.tick()
    → Domain Objects 직접 변이 (WorldModel, RobotState 등)
    → ProbeEvent 발행 → EventLog 기록
  
  Domain Objects = 현재 상태의 SSOT (실행 중)
  EventLog = 모든 상태 변화의 완전한 기록 (append-only)

재생 시점 (Replay / Analysis)
─────────────────────────────────────────────
  Level 0: DeterminismInputSet으로 시뮬레이션 재실행 → 동일 EventLog 재생성
  Level 1: EventLog의 external_inputs 포함 이벤트 재생 → 상태 재구성
  Rewind:  Snapshot + 부분 이벤트 재생 → 특정 시점 고속 복원
  
  EventLog = 과거 상태의 SSOT (재생 시)
```

#### 3.2 순수 Event Sourcing과의 차이

| | 순수 Event Sourcing | Probe 하이브리드 |
|---|---|---|
| **현재 상태** | 이벤트를 fold하여 재구성 | Domain Objects가 직접 보유 |
| **상태 변경** | Command → Event → Projection | tick() → 직접 변이 → Event 발행 |
| **이벤트 역할** | 상태 원천 (유일한 진실) | 실행 중: 기록 / 재생 시: 상태 원천 |
| **이벤트 없이 현재 상태?** | 불가 | 가능 (Domain Object에서 즉시 조회) |

#### 3.3 채택 근거

1. **성능** — 시뮬레이션은 10Hz+ 틱에서 수십 로봇의 상태를 갱신. 매 틱마다 이벤트 fold로 상태를 재구성하면 성능 부담
2. **Determinism Level 0** — 동일 입력(seed + WorldPack + MissionSpec)으로 재실행하면 동일 결과. 이벤트 재생이 아닌 시뮬레이션 재실행이 기본 재현 방식
3. **Determinism Level 1** — 외부 입력(조이스틱, 수동 개입)이 포함된 경우, `DeterminismInputSet.external_inputs`에 기록된 이벤트를 재생해야 재현 가능. 이때는 Event Sourcing의 재생 메커니즘 필요
4. **Snapshot** — 분석 뷰의 Live Rewind, 특정 시점 복원을 위해 주기적 Snapshot + 부분 이벤트 재생 구조 (MS-005 TASK-029에서 구현 예정)
5. **직무발명 정합** — 발명 #3의 "Event Sourcing 기반 결정론적 상태 재현"과 일관성 유지

#### 3.4 CQRS 불채택

CQRS(Command Query Responsibility Segregation)는 채택하지 않는다.
- 시뮬레이션은 **단일 프로세스 내부에서 순차 처리** — 쓰기/읽기 부하 분리의 실익 없음
- 서버 API(REST/gRPC) 노출 시점에는 일반 Repository 패턴으로 충분
- CQRS가 빛나는 상황(수천 사용자 동시 쓰기/읽기)과 Probe(단일 시뮬레이션 프로세스)의 요구가 다름

> **Amendment 2026-04-10 (ADR-013)**: 본 §4 에 정의된 디렉토리 구조 — 특히 `plugins/` 의 *알고리즘 플러그인* 정의 — 는 ADR-013 (Port Slot Layout & Directory Convention) 에 의해 갱신됨. ADR-013 에서는 책임 카테고리를 `plugins/` 아래에 배치하고 (`plugins/localizations/`, `plugins/devices/`, `plugins/attachments/`, `plugins/kinematics/`, `plugins/orchestration/`, `plugins/facilities/`, `plugins/builtins/`, `plugins/services/`, `plugins/streams/`, `plugins/interfaces/` 등), core 크레이트 구조는 trait 단위 (`core/probe-{slot}/`) 로 세분화됨. 본 §4 의 코드 블록은 historical reference 로만 의미가 있고, 현재 디렉토리는 ADR-013 의 카테고리 세트를 따른다. **Hexagonal Architecture 패턴, core/plugin/adapter 분리 원칙, DDD 전술 패턴은 모두 유효**. 단지 그 표현 형식이 ADR-013 으로 진화한 것.

### 4. 폴더 구조 확정

domain_model.md §1.1의 설계를 그대로 적용한다. `probe-proto`는 독립 위치에 배치:

```
probe/
├── proto/                    gRPC 정의 + Codegen
│   ├── *.proto                 .proto 소스 파일
│   └── probe-proto/            Rust codegen 크레이트 (독립 참조 가능)
├── core/                     순수 도메인 크레이트 (외부 I/O 없음)
│   ├── probe-world/
│   ├── probe-event/
│   ├── probe-clock/
│   ├── probe-adapter/          ← MS-002에서 생성
│   ├── probe-robot/            ← MS-002에서 생성
│   ├── probe-orchestrator/     ← MS-004에서 생성
│   └── probe-tests/            통합 테스트
├── plugins/                  알고리즘 플러그인 (core Trait 구현)
│   ├── probe-plugin-scheduler/ ← MS-004에서 생성
│   ├── probe-plugin-planner/   ← MS-004에서 생성
│   └── probe-plugin-traffic/   ← MS-004에서 생성
├── adapters/                 프로토콜 어댑터 (core Trait 구현)
│   ├── probe-adapter-sim/      ← MS-002에서 생성
│   └── probe-adapter-vda5050/  ← MS-002에서 생성
├── servers/                  서버 바이너리 (조립 레이어)
│   ├── solution/               ← MS-003에서 생성
│   ├── fleet/                  ← MS-004에서 생성
│   ├── robot/                  ← MS-002에서 생성
│   ├── simulation/             ← MS-005에서 생성
│   ├── agent/                  ← MS-007에서 생성
│   └── host-sim/               ← MS-008에서 생성
├── client/                   React + TS (기존 유지)
└── docs/                     공식 산출물
```

### 5. core 크레이트 내부 레이어 규칙

core 크레이트 내부는 **모듈 단위로 관심사를 분리**하되, 폴더 깊이를 강제하지 않는다:

```
core/probe-world/src/
├── types.rs          Value Objects (Pose, Polygon, ZoneTaxonomy)
├── entity.rs         Entities (Zone, Equipment, Anchor, RouteNode, RouteLink)
├── layer.rs          Sub-aggregates (GeometryLayer, SemanticLayer, ...)
├── world_model.rs    Aggregate Root (WorldModel)
├── world_pack.rs     Factory/Value Object (WorldPack, WorldPackHash)
├── route_graph.rs    Domain Service (A* pathfinding)
├── error.rs          Domain Errors
├── wasm.rs           Infrastructure (WASM FFI — feature-gated)
└── lib.rs            Public API
```

**규칙:**
- Aggregate Root는 파일명으로 식별 가능하게 유지
- Domain Error는 각 크레이트의 `error.rs`에 집중
- Infrastructure 코드(WASM, DB 연동)는 feature gate 또는 별도 크레이트로 격리
- `pub use`로 flat한 공개 API 유지 (내부 모듈 구조 노출 최소화)

### 6. 의존성 위반 방지

Cargo workspace의 `[dependencies]`가 곧 의존 방향이다. 위반하면 컴파일 에러.

| 규칙 | 위반 예시 | 방지 방법 |
|------|----------|----------|
| core → 외부 I/O 금지 | core/probe-world가 tokio에 의존 | Cargo.toml에 추가하지 않음 (PR 리뷰) |
| core → adapter/plugin/server 금지 | probe-event가 servers/fleet에 의존 | 역방향 의존은 Cargo가 순환으로 거부 |
| plugin → 다른 plugin 금지 | scheduler가 planner에 의존 | 각 plugin은 core Trait만 구현 |
| adapter → plugin 금지 | adapter-sim이 plugin-scheduler에 의존 | 조립은 servers에서만 |

**허용되는 core 외부 의존성 (유틸리티):**
- `serde`, `serde_json` — 직렬화
- `thiserror` — 에러 타입
- `uuid` — ID 생성
- `sha2`, `hex` — 해시
- `rand`, `rand_chacha` — 결정론적 RNG
- `wasm-bindgen` 등 — feature-gated WASM 전용

---

## Consequences (결과)

### 긍정적
- **테스트 용이성** — core가 외부 I/O에 의존하지 않으므로 mock 없이 순수 단위 테스트 가능 (이미 120 tests 확인)
- **교체 용이성** — 알고리즘(plugin), 프로토콜(adapter), 저장소(server) 교체 시 core 변경 불필요
- **WASM 호환성** — core가 `no_std` 호환 가능하므로 클라이언트와 로직 공유 가능 (TASK-006 완료)
- **의존 방향 컴파일 강제** — Cargo가 순환 의존을 거부하므로 아키텍처 위반이 빌드 에러로 잡힘
- **재현성 보장** — Event Sourcing 하이브리드로 Level 0 재실행 + Level 1 이벤트 재생 모두 지원
- **직무발명 정합** — 발명 #3의 기술 구현 구조와 일치

### 부정적 / 주의사항
- **Trait 정의 비용** — Plugin Trait을 core에 미리 정의해야 함 (구현 전에 인터페이스 설계 필요)
- **Repository Trait 시점** — 서버 구현 시점까지 지연 (YAGNI). 너무 늦으면 추출 비용 발생 가능
- **폴더 구조 변경** — 기존 `crates/` → `core/` 마이그레이션 필요 (현재 5 크레이트, 위험 낮음)
- **과도한 추상화 주의** — 구현체가 하나뿐인 Port에 Trait을 만들지 않도록 주의

### 마이그레이션 영향 (현재)
- `crates/probe-world` → `core/probe-world`
- `crates/probe-event` → `core/probe-event`
- `crates/probe-clock` → `core/probe-clock`
- `crates/probe-tests` → `core/probe-tests`
- `crates/probe-proto` → `proto/probe-proto` (독립 위치)
- Cargo.toml `members` 경로 업데이트
- probe-proto build.rs의 proto 참조 경로 업데이트

---

## Alternatives Considered (검토한 대안)

### A. Layered Architecture (전통 3/4-Layer)
- Presentation → Application → Domain → Infrastructure
- **불채택 이유:** 의존 방향이 위→아래로만 흐르는 구조에서, adapter/plugin 교체가 어려움. Infrastructure 레이어에 DB와 로봇 어댑터가 섞이면 관심사 분리가 흐려짐.

### B. Clean Architecture (Onion)
- Entities → Use Cases → Interface Adapters → Frameworks
- **불채택 이유:** Hexagonal과 본질적으로 동일하나, "Use Case 레이어"를 별도 크레이트로 분리하면 과도한 추상화. Probe의 Use Case는 서버 크레이트 내부 모듈로 충분.

### C. 현행 유지 (flat crates/)
- **불채택 이유:** MS-002 이후 20+ 크레이트가 되면 역할 구분이 불가능. 의존 방향 위반을 시각적으로 감지할 수 없음.

### D. 순수 Event Sourcing
- 모든 상태를 이벤트 fold로만 재구성.
- **불채택 이유:** 10Hz+ 시뮬레이션에서 매 틱마다 이벤트 fold는 성능 부담. Level 0에서는 재실행이 더 자연스러운 재현 방식. 하이브리드가 두 요구(성능 + 재현성)를 모두 충족.

### E. CQRS
- 쓰기 모델(Command)과 읽기 모델(Query) 분리.
- **불채택 이유:** 시뮬레이션은 단일 프로세스 순차 처리. 동시 읽기/쓰기 부하 분리의 실익 없음.

---

## References

- domain_model.md §1.1 ~ §1.4 (크레이트 구조, 의존 방향)
- 직무발명신고서 발명 #3 (이벤트 소싱 기반 결정론적 상태 재현)
- ADR-001 (RobotAdapter Trait — 핵심 Port 설계)
- ADR-002 (Capability 동적 모델)
- ADR-003 (EventLog 3계층 파이프라인)
- Alistair Cockburn, "Hexagonal Architecture" (2005)
- Vaughn Vernon, "Implementing Domain-Driven Design" (2013)
