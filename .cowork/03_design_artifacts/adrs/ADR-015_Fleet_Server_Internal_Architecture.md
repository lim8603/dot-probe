# ADR-015: Fleet Server Internal Architecture — Dual-Loop + Robot Session Actor

| 항목 | 내용 |
|------|------|
| 상태 | Accepted (§8 Amendment 2026-06-25 — 위치 정본 ADR-016 R2로 이관 · **§11 Amendment 2026-10-23 #346 — Fast Path 는 배차 응답 뒤에 줄 서지 않는다**, Master 「권고대로」) |
| 날짜 | 2026-04-13 (Amendment 2026-06-25) |
| 관련 Intent | INT-001 ~ INT-008 |
| 관련 Milestone | MS-005, MS-011 |
| 선행 ADR | ADR-004 (Hexagonal Architecture), ADR-006 (Robot Port Architecture), ADR-014 (Bundle Architecture) |
| 관련 ADR | ADR-001 (dispatch/interrupt), ADR-009 (3-Tier Navigation), ADR-013 (Port Slot Layout) |
| 결정자 | lim8603 (Master) |
| 제안자 | Forge (AI) + lim8603 |

---

## 컨텍스트

Robot 측은 ADR-005~014 로 촘촘하게 설계가 잡혀 있지만, **Fleet Server(Orchestrator, Scheduler, Traffic Manager) 내부의 런타임 협력 패턴**에 대한 ADR 이 없다. MS-005 (Fleet Server MVP) 진입 전에 결정이 필요하다.

세션 #022 ADR 회고에서 이 공백을 식별했고, lim8603 님이 핵심 통찰을 제공했다:

> "Fleet Server 는 FPS 게임 서버와 유사한 성격 — 매우 빠른 통신과 동기화 처리가 핵심인 아키텍처."

이 비유의 유효 범위를 검증했다:

| 관점 | FPS 게임 서버 | Fleet Server | 판단 |
|------|-------------|-------------|------|
| 다수 엔티티 동시 제어 | 64 명 플레이어 | 수십~수백 대 로봇 | 동일 |
| 서버 권위 상태 | 서버가 정답 (cheat 방지) | Fleet 이 정답 (교통, 자원) | 동일 |
| 고빈도 상태 수신 | 128 tick/s 입력 | 1~10 Hz 로봇 state | 유사 (스케일 다름) |
| 상태 브로드캐스트 | 월드 스냅샷 전체 전송 | worldSync 토픽으로 전 로봇 | 동일 |
| Dead Reckoning | 클라이언트 예측 + 서버 보정 | 로봇 위치 보간 + state 보정 | 유사 |
| 결정 복잡도 | 물리 시뮬 (단순 수학) | 조합 최적화 (배정, 경로, 교통) | 다름 |
| Task 수명 | 프레임 단위 (16ms) | 분~시간 단위 미션 | 크게 다름 |
| 안전 요구 | 최악 = 렉 | 최악 = 물리적 충돌/사고 | 크게 다름 |

**결론**: 핵심 패턴(권위 상태 + tick 루프 + 상태 동기화)은 차용하되, 안전 이벤트의 즉시 처리 경로가 추가로 필요하다.

### 산업 패턴 기반 (Industry Footprints)

이 아키텍처는 다음 검증된 산업 패턴의 조합이다:

| 패턴 | 출처 | 적용 요소 |
|------|------|----------|
| **Actor Model** | Erlang OTP (1986~), Akka | Robot Session Actor — 엔티티별 독립 태스크 + 메일박스 |
| **Digital Twin** | Industry 4.0, Azure/AWS IoT | Robot Session 이 물리 로봇의 서버 측 가상 복제본 |
| **Supervisor Tree** | Erlang OTP | Robot Supervisor — 계층적 장애 복구, Circuit Breaker |
| **SCADA Scan Cycle** | 산업 제어 (40년+) | Fleet Tick Loop — 고정 주기 스캔 → 판단 → 출력 |
| **Game Server Tick** | FPS/MMO 서버 | 권위 상태 + tick 기반 배치 결정 + 브로드캐스트 |

---

## 검토한 옵션

### Option A — Tick-Based Loop (순수 게임 서버 패턴)

고정 주기(5 Hz) 내에서 상태 수집 → 갱신 → 결정 → 발행 → 기록을 순차 실행.

- **장점**: 결정론적, 시뮬레이션 재현 완벽
- **단점**: 최악 1 tick(200ms) 지연. EmergencyStop 등 안전 명령도 tick 대기

### Option B — Event-Driven Reactive (순수 이벤트 반응형)

로봇 이벤트마다 즉시 World 갱신 → 영향 플러그인 트리거 → 즉시 Dispatch.

- **장점**: 최소 지연
- **단점**: 비결정적, 시뮬레이션 재현 어려움, 로봇 50 대 동시 보고 시 thundering herd (50 회 교통 재계산)

### Option C — Dual-Loop Hybrid ✅ (채택)

Fast Path (즉시, 이벤트 구동) + Fleet Tick (5 Hz, 배치 결정) 이원 구조.

- **장점**: 안전과 효율 분리. 결정론 유지. Thundering herd 방지. 기존 설계와 정합
- **단점**: 두 경로의 상태 일관성 관리 필요 (허용 가능한 복잡도)

---

## 결정

### 1. Dual-Loop 구조

```
┌─ Fast Path (즉시, 이벤트 구동) ─────────────────────────┐
│  • EmergencyStop, connection lost → 즉시 처리           │
│  • Safety-critical 이벤트만 해당                        │
│  • World Model 의 safety layer 즉시 갱신                │
│  • EventLog 에 기록 (시뮬레이션 재현용)                  │
└────────────────────────────────────────────────────────┘

┌─ Fleet Tick (5 Hz = 200ms, 배치 결정) ────────────────┐
│  1. Gather   : 로봇 리스트 순회, 각 Session 의 최신 상태 │
│  2. Reconcile: Dead Reckoning 보정 + World Model 갱신   │
│  3. Decide   : Plugin Pipeline (동기 + 비동기 결과 수신) │
│  4. Dispatch : 로봇별 명령 전달                         │
│  5. Broadcast: worldSync delta 브로드캐스트              │
│  6. Record   : EventLog tick snapshot                  │
└──────────────────────────────────────────────────────┘
```

Tick Rate 는 **5 Hz (200ms)** 로 확정. probe-clock 기반으로 시뮬레이션 시 가속/정지 가능.

### 2. Robot Session Actor (Digital Twin)

lim8603 님의 제안: **"로봇 인스턴스가 자기 상태를 갱신하고, 외부는 그걸 읽기만 한다."**

이는 Actor Model + Digital Twin 패턴과 동일하다.

```
RobotSessionActor (tokio task 1 개 = 로봇 1 대)
├── MQTT 구독 관리 (state, connection, visualization)
├── 자기 상태 보관 (latest RobotSnapshot)
├── Dead Reckoning (마지막 보고 속도 기반 선형 보간)
├── 명령 큐 수신 (Fleet Tick 이 보낸 order)
├── MQTT 발행 (order, instantActions)
└── 안전 이벤트 → Fast Path 로 즉시 전달
```

**tokio task 선택 근거**: 로봇 세션은 I/O 중심 (MQTT 수신/발행 대기). OS thread (~8MB × 200 = 1.6GB) 대비 tokio task (~수 KB × 200) 가 자원 효율적. CPU-heavy 작업 (PathPlanning) 은 spawn_blocking 으로 분리.

### 3. Rust 채널 설계

```
RobotSessionActor → Fleet Tick:  watch::channel<RobotSnapshot>
                                  └ "항상 최신 값만" — 중간 값 자동 skip

Fleet Tick → RobotSessionActor:  mpsc::channel<Command>
                                  └ "명령은 손실 불가" — 큐에 쌓이고 순서대로

RobotSessionActor → Safety:     mpsc::channel<SafetyEvent>
                                  └ "안전 이벤트는 손실 불가" — 즉시 처리
```

- `watch` 선택 이유: 로봇이 10 Hz 보고, Tick 이 5 Hz 읽기 → 중간 값은 자연스럽게 skip. 최신 상태만 필요
- `mpsc` 선택 이유: 명령과 안전 이벤트는 하나도 빠지면 안 됨

### 4. Robot Supervisor

Robot Session Actor 의 생명주기를 관리하는 별도 서비스.

- 로봇 등록/연결 시도/재연결/제거 관리
- 연결 성공 → RobotSessionActor spawn
- ~~연결 실패 3 회~~ **연속 태스크 실패 3 회**(#350 정정 — `runtime.rs` `DEFAULT_CIRCUIT_BREAKER_THRESHOLD`) → Circuit Breaker 발동 (domain_model 의 CircuitBreakerService)
- ~~안정적으로 연결된 로봇만 Fleet Tick 순회 대상에 포함~~ **차단된(`tripped`) 로봇은 배차에서 빠지고 쥔 일은 실패로 끝난다**(#350 정정 — `fleet_core.rs` 배차 후보 `!input.tripped` · `fail_tripped_robots_work`)

### 5. Threading Model

```
Fleet Server Process
├── [Main / Dedicated Thread]  Fleet Tick Loop (5 Hz)
│     probe-clock 기반, 배치 결정 + dispatch
│
├── [Tokio Runtime]
│   ├── FleetRuntime (로봇 세션 감독 · 서킷 브레이커)
│   ├── RobotSessionActor × N (로봇당 1 task)
│   ├── Safety Monitor (highest priority)
│   ├── gRPC Server (SubmitMission, CancelMission 등)
│   ├── WebSocket Fanout (fleet.robots.positions 등)
│   └── EventLog Writer (tick snapshot + safety event)
│
└── [spawn_blocking Pool]
    └── PathPlanning (비동기 분리, 결과는 다음 tick 에서 반영)
```

### 6. Plugin Pipeline — 동기/비동기 분리

5 Hz tick 의 200ms 예산 내에서 안전하게 완료되어야 하는 플러그인과, 백그라운드로 분리해야 하는 플러그인을 구분한다.

| 플러그인 | 50 대 기준 | 200 대 기준 | 실행 방식 | 빈도 |
|---------|----------|-----------|----------|------|
| TrafficCheck | 1~5 ms | 5~15 ms | **Tick 내 동기** | 매 tick |
| Allocation | 1~3 ms | 5~10 ms | **Tick 내 동기** | 새 미션 시만 |
| EnergyOptimization | 1~3 ms | 3~8 ms | **Tick 내 동기** | 수 초 간격 |
| PathPlanning (1 대) | 5~50 ms | 5~50 ms | **비동기 (spawn_blocking)** | 경로 변경 시 |

**비동기 분리 근거**: 최악 상황 (대형 장애물 출현 → 10 대 동시 재계획) 에서 동기 PathPlanning 은 50ms × 10 = 500ms 로 tick 초과. TrafficCheck (안전) 이 함께 밀림. 비동기 분리 시 tick 은 항상 200ms 내 완료되고, 경로 결과만 1~2 tick 지연 (200~400ms).

### 7. Dead Reckoning

Fleet 레벨에서 로봇 위치를 보간하는 기법. 로봇의 state 보고 간격 사이에 Fleet 이 교통 판단을 위해 위치를 추정한다.

- **방식**: 선형 보간 (직선 예측) — `predicted_pos = last_pos + velocity × dt`
- **선형 선택 근거**: Fleet 교통 판단의 해상도는 존/구간 단위. 코너에서의 곡선 보간 오차보다 존 크기가 충분히 크다. 로봇 자체의 로컬라이제이션 (probe-robot) 은 이미 정밀한 원호 적분을 사용하므로, Fleet 레벨에서 중복할 필요 없음
- **전환 경로**: 교통 해상도가 올라가서 문제가 되면 곡선 보간 (arc integration) 으로 전환 가능. 데이터 (`angular_vel`) 는 이미 RobotSnapshot 에 포함

### 8. Fleet 도메인 크레이트 위치

> **위치 정본: `servers/fleet/` — ADR-016 R2 (Amendment 2026-06-25).**

**Amendment 2026-06-25 (#069, R0 hard-reset 정신):** 원안은 `core/probe-fleet/` 별도 코어 크레이트였으나, **ADR-016 R2가 본 결정을 supersede 한다.** Fleet 도메인 (Mission, Order, TrafficIncident, ResourceLease, EnergySchedule) 은 **`servers/fleet/` hexagon 내부 도메인**에 위치한다.

근거:

- ADR-016 R2 는 `core/` 를 "**공유 커널만**"(probe-world / probe-event / probe-clock / probe-math / probe-filter)으로 재정의했다. 원안이 인용하던 ADR-004 의 "core = pure domain, no I/O" 정의는 ADR-016 에 의해 hard reset 되었다 ("위치 정본 본 ADR 로 일원화").
- **공유 소비자 테스트**: Fleet 도메인 타입의 실질 소비자는 Fleet hexagon **하나뿐**이다 (Solution·Robot·Simulation·Order-sim 은 API/proto/경계 계약으로 참조하지 내부 도메인 타입을 import 하지 않는다). 따라서 커널 자격 미달 → hexagon-내부 도메인.
- 원안의 "Robot 이 `core/probe-robot` 이니 **대칭으로** Fleet 도 core" 논리는 ADR-016 R1 "**대칭 강요 금지**" 에 저촉된다. 또한 ADR-016 D2 가 `probe-robot`/`probe-runtime` 위치를 잠정·미확정으로 남겼으므로 대칭의 기준점 자체가 불확정이다.

> **참고 (대비)**: `probe-robot` 은 robot + simulation 두 hexagon 이 공유(ADR-016 트리 "simulation = robot 코드 공유")하므로 커널 자격을 통과한다. 현재 `core/probe-robot` 잔류는 오배치가 아니라 ADR-016 D2 의 결정 보류 상태이며, 최종 거취는 MS-006(Simulation) 에서 확정한다. Fleet 과 Robot 의 차이는 "규칙"이 아니라 **공유 소비자 유무**라는 일관된 원리에서 갈린다.

### 9. Host System 연동

#### 흐름

```
[Host System]                    [Fleet Server]                     [Robots]
     │                                │                                │
     │  ① Order 제출                  │                                │
     │  (HostInterfacePort)           │                                │
     ├───────────────────────────────→│                                │
     │                                │  ② Order → Mission 변환        │
     │                                │     (OrderAdapter)             │
     │                                │  ③ Mission → Task DAG 분해     │
     │                                │  ④ Task 할당 (tick Allocation)  │
     │                                │  ⑤ 경로 계획 (비동기 PathPlan)  │
     │                                │                                │
     │                                │  ⑥ order MQTT 발행             │
     │                                ├───────────────────────────────→│
     │                                │                                │
     │                                │  ⑦ 로봇 실행 + state 보고      │
     │                                │←───────────────────────────────┤
     │                                │                                │
     │  ⑧ Order 상태 갱신 통보        │  ⑨ Mission/Task 상태 집계      │
     │←───────────────────────────────┤                                │
     │                                │                                │
     │  ⑩ Order 완료/실패 통보        │                                │
     │←───────────────────────────────┤                                │
```

#### 이벤트 처리 경로

| Host → Fleet 이벤트 | 처리 위치 | Tick 의존 |
|---------------------|----------|----------|
| Order 제출 | gRPC → OrderAdapter → tick Allocation | 다음 tick |
| Order 취소 | gRPC → **Fast Path** (진행 중 로봇 즉시 중단) | 즉시 |
| 우선순위 변경 | gRPC → tick Allocation 에서 재배정 판단 | 다음 tick |

| Fleet → Host 이벤트 | 트리거 | 채널 |
|---------------------|--------|------|
| Order 접수 확인 | gRPC 응답 (동기) | gRPC |
| Order 상태 변경 | tick 에서 Mission 상태 집계 시 | gRPC streaming / webhook |
| Order 완료/실패 | 마지막 Task 완료 시 | gRPC streaming / webhook |
| 비정상 알림 | Fast Path 이벤트 | gRPC streaming / webhook |

#### Host 연결 장애 시 정책

- Host 연결 끊김 → **진행 중 Mission 은 계속 실행** (로봇을 중간에 세우면 더 위험)
- 재연결 시 미완료 Order 목록 + 현재 상태 동기화
- Supervisor 패턴: HostSession 끊김 → 재연결 시도, Fleet 운영은 중단하지 않음

### 10. Client 상호작용

#### WebSocket 채널 데이터 출처

| WebSocket 채널 | 데이터 출처 | 갱신 주기 |
|---------------|-----------|----------|
| `fleet.robots.positions` | Tick Gather (로봇 리스트 순회) | 매 tick (200ms) |
| `fleet.robots.{id}.state` | RobotSessionActor watch | 로봇 상태 변경 시 |
| `fleet.events` | EventLog (tick snapshot) | 이벤트 발생 tick |
| `fleet.traffic` | Tick Decide (TrafficCheck 결과) | 교통 사건 발생 시 |
| `fleet.alerts` | Safety Monitor (Fast Path) | 즉시 |
| `fleet.missions.{id}` | Tick 에서 Mission 상태 집계 | 상태 변경 시 |
| `fleet.kpi` | Tick Record (집계) | 매 tick 또는 매 N tick |

#### Client → Fleet 명령 처리

| 명령 | 진입점 | 처리 경로 |
|------|--------|----------|
| 미션 제출 | REST POST | → tick Allocation (다음 tick) |
| 미션 취소 | REST DELETE | → Fast Path (즉시) |
| 로봇 일시정지 | REST POST | → Fast Path → instantActions |
| 로봇 재개 | REST POST | → Fast Path → instantActions |
| 수동 경로 지정 | REST POST | → tick PathPlanning override |

**일관된 원칙**: 안전/중단 계열은 Fast Path, 운영/계획 계열은 다음 tick. Host 명령과 Client 명령 모두 동일한 패턴을 따른다.

#### 다수 Client 동시 접속

- Tick → `broadcast::channel` → 각 WebSocket task 가 구독
- Client 가 느려도 Tick 에 영향 없음 (lagging receiver 는 skip)
- 200 대 × 5 Hz = 초당 1,000 건 위치 업데이트 — 초기엔 전체 JSON 전송, 필요 시 바이너리/뷰포트 필터링

### 11. 장애 격리

장애 등급에 따라 다른 로봇에 대한 영향 범위가 결정되며, 이는 도메인 레벨에 종속된다. 상세 정책은 Fleet 도메인 모델 구현 시 별도 논의한다.

**기본 원칙**:
- RobotSessionActor 의 panic/crash → Supervisor 가 해당 로봇만 재시작, 다른 로봇 무영향
- 로봇 연결 끊김 → 해당 로봇 주변의 교통 판단에만 영향 (TrafficCheck 에서 처리)
- Fleet Tick Loop crash → 전체 Fleet 영향 (단일 장애점) → 프로세스 레벨 재시작 (systemd/k8s)

**Amendment 2026-10-23 (#346 · TASK-232 S2 · Master 「권고대로」) — Fast Path 는 배차 응답 뒤에 줄 서지 않는다.**

- **결함(리뷰 2026-10-23 002 R1)**: 액터는 `select!` 하나로 명령 · 폴링 · `estop_rx` 를 받는데, 배차는 포트의 `dispatch`(`&mut self`)가 로봇의 답을 받을 때까지 막힌다(conduit MQTT 최대 10 s). 그동안 그 로봇에게는 관제의 비상정지 · 인터럽트 · 상태 폴링이 닿지 않는다.
- **결정 ①(포트)**: 배차를 「보내기」와 「답」으로 나눌 수 있게 한다 — `FleetInterfacePort::send_dispatch(&mut self, &TaskSpec) -> DispatchReceipt`. 영수증은 이미 온 답이거나, 답이 올 자리 + 마감이다. **기본 구현 = `dispatch` 를 불러 온 답**이라 곧바로 답하는 어댑터(시뮬레이터 · 시험 포트)는 그대로이고, 네트워크로 답을 기다리는 어댑터(conduit gRPC · MQTT · 내장 브로커)만 보내고 곧바로 돌아온다. `dispatch` 는 남는다(어댑터가 구현하는 메서드이고 `send_dispatch` 의 기본 구현이 부른다). 기본 구현이 있는 메서드 추가라 포트 API 의 호환 변경이다(ADR-019).
- **결정 ②(액터)**: 액터는 배차를 보낸 뒤 답을 막혀 기다리지 않는다 — **관제의 비상정지(Fast Path)와 상태 폴링은 배차 답과 무관하게 바로 처리된다.** 다른 명령(인터럽트 · 인계 · 정리)은 지금처럼 그 답 뒤에서 순서를 지킨다: 교통 일시정지가 자기가 멈출 배차를 앞질러 로봇에 닿으면 안 되고(gRPC 는 요청을 나란히 보내 순서를 보장하지 않는다), 비상정지는 순서와 무관하게 로봇을 세운다. 답은 짧은 간격(5 ms)으로 영수증에서 거두어 틱에 넘기고(수락이면 그때 세션에 과제를 기록), 마감을 넘긴 영수증은 「답 없음」으로 넘긴다.
- **결정 ③(틱 · TASK-232 S1)**: 틱은 그 틱의 배차를 모두 넘긴 뒤 답을 한 마감으로 함께 기다리고, 답을 기다리는 과제는 어느 로봇에게도 다시 보내지 않으며, 늦은 답도 코어에 넘긴다.
- **어댑터 안 (conduit)**: MQTT · 내장 브로커는 배차 답을 과제 id 별로 기다리는 자리에 나눠 준다(여러 배차의 답이 서로를 집어 가지 않게) · gRPC 는 RPC 를 어댑터의 런타임에 띄운다. 비상정지 · 인터럽트는 이 Amendment 뒤에도 자기 답(`INTERRUPT_ACK_TIMEOUT`)을 기다린다 — 그것이 전하려는 일 자체다. 앞으로 오는 어댑터(VDA5050 등)도 로봇의 답을 네트워크로 기다리면 `send_dispatch` 를 구현한다 — 기본 구현에 맡기면 이 결함이 그 어댑터에서 되살아난다.
- **확인**: 단위(2 s 늦는 로봇 다섯 = 한 틱 < 120 ms · 비상정지 < 100 ms · 배차 한 번 · 늦은 수락 확정) · 실제 MQTT(내장 브로커 + 답이 5 s 늦는 시험 로봇 = 비상정지가 곧바로 닿음 · 막혀 기다리는 옛 액터로는 10.7 s 로 실패) · 실제 스택 드릴(배차가 끝까지 돎).
- **대안(기각)**: 포트를 `&self` 로 바꾸고 어댑터 안에서 잠금 — 어댑터 셋이 내부 동기화를 새로 가져야 하고, 배차가 잠금을 쥔 동안 인터럽트가 같은 잠금에 걸리면 같은 기아가 남는다.

**Amendment 2026-10-24 (#350 · Master 「절대 로봇 하나로 라인 전체를 세우면 안됩니다」 · 도메인 원칙 P17) — 로봇 한 대의 비상정지는 그 로봇만 세운다.**

- **결함**: §1 Fast Path 가 로봇 하나의 비상정지(`RobotFaultState::EmergencyStop` — 버튼 · 범퍼 · 보호 정지 포함)를 받으면 함대 걸쇠(`LatchCause::RobotEmergencyStop`)를 걸고 모든 액터에 `EmergencyStop` 을 방송했다 → 범퍼 한 번에 현장 전체가 서고 콘솔 해제까지 걸렸다. 범위를 함대로 정한 결정은 없었다(이 절 첫 문단 = 「별도 논의」 · ADR-088 D6 = 걸쇠라는 성질이지 범위가 아님) — 잠정 구현이 계약처럼 굳은 자리.
- **결정**: Fast Path 는 로봇의 안전 사건을 안전 기록에 남기기만 한다. 그 로봇은 스스로 서 있고(로봇 쪽 Emergency = 래치 · 사람 해제) 고장 상태로 배차에서 빠지며, 주변 로봇은 교통 판정 아래 계속 일한다. 함대 전체 정지 · 걸쇠는 범위가 함대인 입력 = 솔루션 즉시 정지(`LatchCause::ImmediateStop`)에만 남는다. `LatchCause::RobotEmergencyStop` 은 옛 빌드가 관제 DB 에 남긴 걸쇠를 읽기 위해서만 남는다.
- **확인**: `one_robots_estop_stops_only_that_robot`(다른 로봇 정상 · 걸쇠 없음) · `the_fleet_latch_stops_a_robot_that_joins_later`(즉시 정지 걸쇠) · conduit 실제 MQTT 둘(한 로봇 비상정지에 주변 conduit 로봇 계속 · 즉시 정지는 답이 늦은 로봇에도 바로 닿음).

### 12. Scalability — Zone Partitioning (대규모 Fleet 용, 미래 확장)

```
┌─────────────┐     ┌─────────────┐
│  Zone A Ctrl │     │  Zone B Ctrl │
│  (robots 1~25)│    │  (robots 26~50)│
└──────┬──────┘     └──────┬──────┘
       │                    │
       └── Fleet Coordinator ──┘
           (cross-zone 교통, 미션 라우팅)
```

- MS-005 (MVP) 는 **단일 프로세스**. Zone Partitioning 은 구조만 인지하고 분리는 나중에
- 향후 domain_model 의 "Zone Affinity/Hand-off" 미결 항목과 함께 결정

---

## 종합 아키텍처 다이어그램

```
                    [Host System]
                         │
                   HostInterfacePort
                    (gRPC/webhook)
                         │
                    OrderAdapter
                         │
    ┌────────────────────┼────────────────────┐
    │                    │                    │
    │             ┌──────┴──────┐             │
    │             │  Fleet Tick │             │
    │             │   (5 Hz)   │             │
    │             │             │             │
    │     ┌───── │  World Model│ ─────┐      │
    │     │      │  Plugins    │      │      │
    │     │      └──────┬──────┘      │      │
    │     │             │             │      │
    │  Safety        commands      WebSocket  │
    │  Monitor     ┌────┼────┐    Fanout     │
    │     │        │    │    │      │         │
    │     │      Actor Actor Actor  │         │
    │     │      [R1]  [R2]  [R3]   │         │
    │     │        │    │    │      │         │
    └─────┼────────┼────┼────┼──────┼─────────┘
          │        │    │    │      │
      Fast Path   MQTT MQTT MQTT   WS
      (즉시)     (robots)         (clients)
                         │
                    [Web Client]
```

3 개의 외부 접점 (Host, Robot, Client) 이 모두 Fleet Tick Loop 를 중심으로 연결되고, 안전 계열만 Fast Path 로 우회한다.

---

## 기존 ADR 과의 관계

| 기존 ADR | 이 ADR 에서의 역할 |
|---------|-------------------|
| ADR-001 (dispatch/interrupt) | dispatch → tick 의 Dispatch 단계, interrupt → Fast Path. HostInterfacePort 적용 여부는 별도 검토 |
| ADR-004 (Hexagonal) | Tick Loop 가 Application Layer. Plugin 은 Port trait. Fleet 도메인 크레이트 위치는 `servers/fleet/` (§8 Amendment 2026-06-25, ADR-016 R2) |
| ADR-006 (Port Architecture) | FleetInterfacePort/HostInterfacePort 가 tick 의 입출력 경계 |
| ADR-009 (3-Tier Navigation) | Tier 1 (Fleet Routing) 이 tick 의 PathPlanning 단계와 직결 |
| ADR-013/014 (Slot/Bundle) | fleet-bundle 이 이 아키텍처를 조립하는 단위 |

---

## 결과

- Fleet Server 내부 런타임이 명시적으로 정의됨
- Robot 측 (ADR-005~014) 과 Fleet 측의 아키텍처 공백이 해소됨
- MS-005 구현 시 이 ADR 을 기준으로 크레이트 구조와 런타임을 설계
- 안전 이벤트의 즉시 처리 경로가 보장됨
