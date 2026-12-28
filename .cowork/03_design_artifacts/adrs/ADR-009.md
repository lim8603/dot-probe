# ADR-009: 3-Tier Navigation Architecture

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 정정됨 | ADR-010. 정정된 자리에는 그 줄에 표지가 있다 — 첫 판의 문장보다 표지를 따른다. |
| 날짜 | 2026-04-07 |
| 관련 Intent | INT-003, INT-004 |
| 관련 Milestone | MS-004 (Phase 3), MS-005 |
| 선행 ADR | ADR-006 (Port Architecture), ADR-007 (Algorithm Selection), ADR-008 (Local Costmap) |
| 결정자 | lim8603 (Master) |
| 제안자 | Forge (AI) |

---

## 컨텍스트

MS-004 Phase 3에서 네비게이션 관련 TASK가 4건 동시에 진행되고 있다:

| TASK | 알고리즘 | 계층 |
|------|---------|------|
| TASK-030 | Cost-Aware A* | 로봇 글로벌 |
| TASK-031 | Path Smoother | 로봇 글로벌 (후처리) |
| TASK-032 | MPPI Local Planner | 로봇 로컬 |
| TASK-033 | Node-Link 그래프 | Fleet 레벨 |

ADR-006은 Port Trait 인터페이스 설계, ADR-007은 알고리즘 선택, ADR-008은 costmap 크기 문제를 다루지만, **세 계층이 어떻게 협력하는지** — 책임 경계, 데이터 흐름, 실패 격리 전략 — 을 정리한 문서가 없다.

TASK-032(MPPI)와 TASK-033(Node-Link)을 구현하려면 이 계층 간 협력 프로토콜이 명확해야 한다.

---

## 결정

### 3계층 네비게이션 아키텍처

```
┌──────────────────────────────────────────────────────┐
│  Tier 1: Fleet Routing (Fleet Server)                │
│  Node-Link 그래프 A*/Dijkstra                         │
│  "어디로" — 루트 배정, 교통 관리                         │
└───────────────────────┬──────────────────────────────┘
                        │ TaskSpec { route: [Node-A, Node-B, Node-C] }
                        ▼
┌──────────────────────────────────────────────────────┐
│  Tier 2: Robot Global Planning (NavigationPort)      │
│  Cost-Aware A* on Local Costmap + Path Smoother      │
│  "어떤 길로" — 세그먼트 내 장애물 회피 경로              │
└───────────────────────┬──────────────────────────────┘
                        │ Vec<Waypoint> (smoothed)
                        ▼
┌──────────────────────────────────────────────────────┐
│  Tier 3: Robot Local Planning (NavigationPort)       │
│  MPPI Local Planner                                   │
│  "어떻게 피해서" — 동적 장애물 실시간 회피               │
└───────────────────────┬──────────────────────────────┘
                        │ VelocityCommand
                        ▼
                  VelocityShaper → Motor
```

---

### Tier 1: Fleet Routing

| 항목 | 내용 |
|------|------|
| 위치 | Fleet Server (`servers/fleet`, MS-005) |
| 입력 | Mission (출발지, 목적지, 우선순위) |
| 알고리즘 | Node-Link 그래프 A*/Dijkstra (TASK-047) |
| 출력 | `TaskSpec { route: Vec<NodeId> }` — 순서화된 노드 시퀀스 |
| 데이터 | NavigationLayer의 RouteNode/RouteLink (WorldModel) |
| 주기 | 미션 할당 시 1회 + 교통 충돌 시 재배정 |
| 범위 | 전체 맵 토폴로지 |

**책임:**
- 다중 로봇 루트 배정 및 충돌 회피 (Traffic Management)
- 리소스 예약 (좁은 통로, 충전소, 엘리베이터)
- 로봇이 특정 세그먼트 통과 불가 보고 시 대체 루트 배정

**책임 아님:**
- 셀 단위 장애물 회피 (Tier 2 담당)
- 실시간 속도 제어 (Tier 3 담당)

---

### Tier 2: Robot Global Planning

| 항목 | 내용 |
|------|------|
| 위치 | Robot Runtime (`core/probe-robot`) |
| 입력 | 현재 위치 + 목표 노드 좌표 (Tier 1에서 수신) |
| 알고리즘 | Cost-Aware A* (TASK-030) + Path Smoother (TASK-031) |
| 출력 | `Vec<Waypoint>` — smoothed 경로 |
| 데이터 | TraversalGrid (Local Costmap, 50m×50m) |
| 주기 | 100~500ms (세그먼트 시작 시 1회 + 장애물 변화 시 재계획) |
| 범위 | 로봇 주변 50m 윈도우 |

**책임:**
- 현재 위치 → 다음 노드까지의 장애물 회피 경로 생성
- Static + Dynamic 장애물 반영 (inflation costmap)
- 비홀로노믹 제약 반영 (arc_radius via Smoother, 향후 Hybrid A* via TASK-040)
- 경로 실패 시 Tier 1에 보고

**책임 아님:**
- 전체 맵 루트 결정 (Tier 1 담당)
- 실시간 속도/방향 미세 조정 (Tier 3 담당)

**운영 모드 2가지:**

| 모드 | 글로벌 경로 소스 | 설명 |
|------|----------------|------|
| **Node-Link 모드** | Tier 1이 노드 시퀀스 제공 → 세그먼트 단위로 A* 실행 | AGV 정형 환경 (창고, 공장) |
| **Free-Nav 모드** | 직접 목적지 좌표 수신 → A* 단독 실행 (max_expansions 제한) | AMR 비정형 환경, Node-Link 없는 경우 |

---

### Tier 3: Robot Local Planning

| 항목 | 내용 |
|------|------|
| 위치 | Robot Runtime (`core/probe-robot`) |
| 입력 | Tier 2의 경로 + 현재 센서 데이터 |
| 알고리즘 | MPPI Local Planner (TASK-032) |
| 출력 | `VelocityCommand` (linear, lateral, angular) |
| 데이터 | TraversalGrid + PerceptionOutput (nearest_obstacle) |
| 주기 | 50ms default (NavigationPort 주기, 설정 가능 10~200ms) |
| 범위 | 로봇 전방 2~5m (~~DWA~~ **MPPI**(#350 정정 — ADR-010 이 바꿈) 시뮬레이션 범위) |

**책임:**
- Tier 2 경로를 추종하면서 동적 장애물 실시간 회피
- 10종 Cost Function (경로 추종, 장애물 거리, 목표 접근, 속도 등) 기반 최적 제어 시퀀스 선택
- 실행 불가 판단 시 Tier 2에 재계획 요청

**책임 아님:**
- 장거리 경로 결정 (Tier 2 담당)
- 다중 로봇 조율 (Tier 1 담당)

---

### 계층 간 데이터 흐름

```
Tier 1 (Fleet)
  │
  │  TaskSpec { route: [N1, N2, N3], goal_pose }
  │  ← SegmentFailure { robot_id, from: N1, to: N2, reason }
  ▼
Tier 2 (Robot Global)
  │
  │  Vec<Waypoint> (smoothed path from current pose to next node)
  │  ← ReplanRequest { reason: PathBlocked }
  ▼
Tier 3 (Robot Local)
  │
  │  VelocityCommand
  │  ← GoalReached | Stuck { duration_ms }
  ▼
safety_limit.apply() → VelocityShaper → Motor
    (#350 정정 — 원문 「VelocityShaper → SafetyMonitor → Motor」 · 안전 제한은 shaper 상류다 = ADR-005 §파이프라인 위치 · runtime.rs)
```

---

### 실패 격리 (Failure Escalation)

| 실패 상황 | 감지 계층 | 1차 대응 | 에스컬레이션 |
|----------|----------|---------|------------|
| 동적 장애물 출현 | Tier 3 (MPPI) | 로컬 회피 속도 조정 | — |
| MPPI가 2초 이상 Stuck | Tier 3 | — | → Tier 2: A* 재계획 요청 |
| A* 재계획 실패 (NoPath) | Tier 2 | TraversalGrid recompute 후 재시도 | → Tier 1: SegmentFailure 보고 |
| 세그먼트 완전 봉쇄 | Tier 1 | 대체 루트 배정 | Human 알림 (알람) |
| 대체 루트 없음 | Tier 1 | 로봇 대기 + Human 알림 | 수동 개입 |

---

### NavigationPort 구현 전략

ADR-006의 `NavigationPort` trait은 Tier 2와 Tier 3 모두를 구현할 수 있다.

| 구현체 | Tier | 역할 |
|--------|------|------|
| `GridAStarNav` | 2 | A* + Smoother → Vec<Waypoint> → 내부 PathPlanner로 VelocityCommand 생성 |
| `MppiNav` | 3 | MPPI → VelocityCommand 직접 생성 |
| `NodeLinkNav` | 2 | Node-Link 5-Node 윈도우 → 내부 PathPlanner로 VelocityCommand 생성 |
| `CompositeNav` | 2+3 | Tier 2 (경로 생성) + Tier 3 (~~DWA~~ **MPPI**(#350 정정 — ADR-010 이 바꿈) 추종) 결합 |

**실제 운영에서는 `CompositeNav`가 기본값**이 될 가능성이 높다:

```rust
pub struct CompositeNav {
    global: Box<dyn GlobalPlanner>,    // A* or NodeLink
    local: Box<dyn LocalPlanner>,      // MPPI
    replan_trigger: ReplanPolicy,
}
```

이 조합은 TASK-032(MPPI), 033(Node-Link) 구현 후 별도 TASK에서 조립할 수 있다.

---

## 고려한 대안

### 대안 1: 2계층 (Fleet + Robot 단일)

Fleet이 루트를 주고, 로봇이 A*+~~DWA~~ **MPPI**(#350 정정 — ADR-010 이 바꿈)를 하나의 NavigationPort에서 모두 처리.

**기각 사유:**
- A*(100~500ms)와 MPPI(50ms)의 주기와 관심 범위가 다름
- A*가 재계획 중일 때도 MPPI는 즉각 회피해야 함
- 단일 모듈에 넣으면 관심사 분리 불가, 테스트 어려움

### 대안 2: 4계층 (Fleet + 글로벌 + 로컬 + 반사적)

SafetyMonitor를 Tier 4로 독립.

**기각 사유:**
- SafetyMonitor는 이미 ADR-005에서 ~~VelocityShaper 하류에~~ **VelocityShaper 상류에(`safety_limit.apply() → VelocityShaper`)** 위치 (속도 제한기) (#350 정정 — ADR-005 를 거꾸로 인용했다 · 기각의 요지 「네비게이션이 아닌 안전 계층」은 위치와 무관하게 그대로)
- 네비게이션 계층이 아닌 안전 계층 — 아키텍처적으로 직교하는 관심사
- 3계층에 포함시키면 오히려 혼란

---

## TASK 매핑

| Tier | TASK | 상태 |
|------|------|------|
| Tier 1 | TASK-033 (Node-Link 그래프) | Planned |
| Tier 1 | TASK-047 (Fleet Plugin Planner) | Planned (MS-005) |
| Tier 2 | TASK-030 (Cost-Aware A*) | **Done** |
| Tier 2 | TASK-031 (Path Smoother) | **Done** |
| Tier 2 | TASK-040 (Hybrid A*) | Planned |
| Tier 3 | TASK-032 (MPPI Local Planner) | Planned |
| 조합 | CompositeNav 조립 | 미등록 (TASK-032 MPPI/033 완료 후) |

---

## 결과

- TASK-032(MPPI)는 **Tier 3 로컬 플래너**로서, Tier 2 경로를 추종하면서 동적 회피에 집중
- TASK-033(Node-Link)은 **Tier 1의 로봇 측 실행기**로서, Fleet이 배정한 노드 시퀀스를 5-Node 윈도우로 추종
- 두 TASK 모두 NavigationPort를 구현하되, 향후 CompositeNav로 결합 가능
- 실패 에스컬레이션 경로가 명확하여 각 계층이 독립 테스트 가능
