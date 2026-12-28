# MS-005: Fleet Server MVP

> 다중 로봇 오케스트레이션 서버 — Mission/Task DAG, Plugin 아키텍처, 트래픽 관리, 실시간 이벤트.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-005 |
| 관련 Intent | INT-004 (Fleet Management) |
| 관련 ADR | ADR-016 (Probe Variant Hexagonal — 현 구조 권위), ADR-017 (Simulation — Fleet sim-agnostic), ADR-003 (EventLog Pipeline), ADR-006 (Robot Port Architecture — ADR-016 으로 hard reset), ADR-013 (Superseded by ADR-016) |
| 의존 | MS-001, MS-004 |
| 상태 | **MVP Done (9/9, #073) · 후속 In Progress(#288 정정)** |
| Task 범위 | TASK-044 ~ TASK-051 + TASK-104 |

---

## 배경 및 의도

Fleet Server는 Probe의 중앙 오케스트레이션 서버(`servers/fleet`)로, 로봇 N대를 관리한다. ADR-016 룰북(R2 계약·구현·커널 3분리 / R3 plugins 종류 분류)을 적용하여 스케줄러·트래픽·경로 계획 알고리즘을 `plugins/strategies/orchestration/`(schedulers/routers/traffics)의 교체 가능한 전략으로 설계한다. Fleet 은 sim/실물을 구분하지 않는다 (sim-agnostic, ADR-017) — sim 로봇도 동일 `FleetInterfacePort` 로 통신.

ADR-006 논의에서 추가로 확인된 요구사항:
- **시설 연동** (FacilityPort): 차단문, 엘리베이터, 충전 스테이션 → Task DAG 자동 삽입
- **간이 MCS/WMS** (Plugin): 상위 시스템 없는 중소 고객용 올인원 옵션

---

## 설계 시 해소해야 할 Open Risks

본 Milestone 착수 시 다음 리스크가 자연스럽게 해소되는 지점이 포함되어야 한다. risk_register 에 등재된 Open 리스크 중 MS-005 설계가 커버해야 하는 항목:

| Risk | 내용 요약 | 해소 지점 | 연결 TASK |
|------|-----------|----------|----------|
| **RSK-010** | 충전 세션 중 `charge contactor Closed` → 항상 `AlarmGrade::Emergency` 로 표면화 (정상 충전이 Emergency 오탐). Interlock 의도는 맞지만 presentation 계층 contract 누락 | **TASK-104** spec 작성 시 `charging_session_active` 상태 기반 alarm routing 필터 / `InterlockStop` AlarmGrade 변형 신설 / 관제 UI expected-interlock 처리 중 택1 | TASK-104 |
| **RSK-011** | Fleet 이 `FleetInterfacePort` 를 통해 로봇 건강 스냅샷을 consistent tick 으로 읽기 어려움 — `SharedSafetyState` + `SharedHealthState::envelope` + `SharedHealthState::demand` 3 Mutex 분산. 순차 read 중 safety_thread 갱신 시 inconsistent view 가능. **Resolved (#171 · `risk_register.md`)** | **TASK-049** Fleet Server 조립 시 `RobotHealthSnapshot { grade, envelope, demand }` atomic-swap 래퍼 설계 검토. ADR-015 Robot Session Actor 경계 안에서 single-owner 로 해소 시 Mutex 자체 제거 가능 | TASK-049 |

> 참고: RSK-010 은 TASK-103 RV-103-02 승격 (2026-04-18), RSK-011 은 TASK-103 RV-103-05 승격. 상세 원인/영향은 `risk_register.md` 참조.

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-044 | probe-orchestrator (Mission, Task DAG, Order) | Forge | **Done (#069)** | fleet 도메인 타입 (`servers/fleet` 단일 크레이트 lib, 공유 커널 `core/` 아님 — ADR-015 §8 Amendment). Mission/Task/TaskDag/Order Rich 도메인, 26 tests, clippy 0 |
| TASK-045 | Plugin Port Trait (Scheduler, Planner, Traffic) | Forge | **Done (#069)** | `ports/probe-orchestration` 단일 크레이트: Scheduler/Planner/Traffic Port. 경계=Uuid, seam-first 최소 컨텍스트, object-safe. 5 tests, clippy 0 |
| TASK-046 | probe-scheduler-greedy (참조 구현) | Forge | **Done (#069)** | `GreedyScheduler` first-fit Capability 매칭, 로봇당 tick 1개, 결정적. 5 tests, clippy 0 |
| TASK-047 | probe-router-astar (참조 구현) | Forge | **Done (#069)** | `AstarRouter` 얇은 어댑터 — `probe-world::RouteGraph` A* 재사용, PlannerPort 구현. 4 tests, clippy 0 |
| TASK-048 | probe-traffic-basic (참조 구현) | Forge | **Done (#069)** | `BasicTrafficManager` 1구역 1로봇(occupancy 기반 순수함수). TrafficContext에 occupancy seam 확장. 6 tests, clippy 0 |
| TASK-049 | Fleet Server 조립 (ports 계약 + plugins 구현 + core 커널 + WebSocket) | Forge | **Done (#071, Sage Review Pass)** | servers/fleet 런타임 코어(#069): Dual-Loop 틱 + RobotSession + Supervisor + 3 plugin 결선 + **RSK-011 RobotHealthSnapshot atomic-swap** + EventLog. async 런타임 슬라이스(#070): `FleetCore`(순수 결정 코어) 추출 → `FleetServer`(동기)/`FleetRuntime`(async, 퍼-로봇 RobotActor + watch/mpsc, ADR-015 §2~§5) 공유. 브리지=sub-tick 폴링(KB #8). Fast Path seam + `interrupt_robot`(§10) + 포트 `advance()` sim-agnostic seam. (d) planner/traffic 자동결선 슬라이스(#070): Optional `with_world`(graph+zones) + `RouteGraph::nearest_node` + `WorldContext`(zone_of/next_hop_zone) + per-hop traffic 게이팅(occupancy/next-hop request→Grant=ZoneEntryGranted+Resume/Wait·Deny=Pause) + plan-at-dispatch(route 저장·spec 부착). `examples/serve.rs` 4노드 2로봇 큐잉 2/2 완주. (c) WebSocket+gRPC 슬라이스(#070): `serve` 피처(protoc 게이팅) — Command 채널(tick 단독 FleetRuntime + mpsc 명령 + broadcast fanout) + `FleetGrpc`(FleetService SubmitMission/CancelMission/GetFleetStatus 실구현) + axum `/ws` positions/events + `bin/serve.rs`. 도메인 MissionState::Cancelled + cancel_mission. 오케스트레이션 포트 `: Send`. **잔여 5종 + 리뷰(#070):** hard-cancel(task_robot→CancelTask), GetFleetStatus 리치+GetMissionStatus, ShutdownFleet, **Fast Path 실반응**(broadcast estop 버스, fail-safe), **probe-clock**(SimClock rate/pause). 4 RPC 타 마일스톤 unimplemented. `/code-review high` 5수정. default 44/serve 46, clippy 0, fmt clean. **Review Pass→Done 후보.** 잔여(후속): per-hop 재계획·데드락(TASK-134/135), 리뷰 노트 3건 |
| TASK-050 | Redis Stream 연동 (실시간 이벤트 팬아웃) | Forge | **Done (#071, Review Pass)** | ADR-003 layer 2 MVP=Producer+Live Rewind seam. 포트 `probe-event-stream`(EventStream publish/read_range + MemoryStream) + 어댑터 `probe-event-stream-redis`(XADD/XRANGE, 캐시드 conn) + serve.rs 디커플링 publisher(bounded mpsc→XADD, 베스트에포트) + bin REDIS_URL 게이트 + deploy redis. WSL 라이브 라운드트립 실측. `/code-review high` 4수정. TimescaleDB consumer/File SSOT는 후속 |
| TASK-104 | ChargerPort + WirelessChargerPort + 충전 스케줄링 | Forge | **Done (Part A/B/C/D, #072)** | A `ports/probe-charger` / B RSK-010 expected_interlock(Closed) / C RSK-012 max_regen_accel+ADR-005 Amd#4(Closed) / **D FleetCore 전용 에너지 정책** — charger 레지스트리 + ChargeAssignment 상태머신(저SoC→reserve→dock→charge→SoC목표→release→복귀), 커널 ChargingStarted/Completed, sim charge 거동, `SimAdapter` battery 보고 버그수정. 예제 충전 사이클 실측. 실드라이버(FINETECH/In2Power)는 후속 |
| TASK-051 | Fleet Server E2E 테스트 | Sage | Planned | 전체 플로우 검증 |

---

## 추가 범위 (MS-011 연계, ADR-016 R3 매핑)

- FacilityPort 통합 (차단문/엘리베이터 Task DAG 삽입) → `plugins/adapters/facilities/`
- 간이 MCS/WMS (간이 반송 관리, 간이 재고 관리) → `plugins/adapters/builtins/` (R3 잠정 분류, servers/order-sim 관계에 따라 재분류 여지)
- 이 항목들은 MS-011에서 상세 Task 분배 예정
