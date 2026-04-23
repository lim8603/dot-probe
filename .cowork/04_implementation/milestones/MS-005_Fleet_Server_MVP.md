# MS-005: Fleet Server MVP

> 다중 로봇 오케스트레이션 서버 — Mission/Task DAG, Plugin 아키텍처, 트래픽 관리, 실시간 이벤트.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-005 |
| 관련 Intent | INT-004 (Fleet Management) |
| 관련 ADR | ADR-003 (EventLog Pipeline), ADR-004 (Hexagonal), ADR-006 (Robot Port Architecture) |
| 의존 | MS-001, MS-004 |
| 상태 | Planned |
| Task 범위 | TASK-044 ~ TASK-051 + TASK-104 |

---

## 배경 및 의도

Fleet Server는 Probe의 중앙 오케스트레이션 서버로, 로봇 N대를 관리한다. ADR-004의 Plugin Port Trait 패턴을 적용하여 스케줄러, 트래픽, 경로 계획 알고리즘을 교체 가능하게 설계한다.

ADR-006 논의에서 추가로 확인된 요구사항:
- **시설 연동** (FacilityPort): 차단문, 엘리베이터, 충전 스테이션 → Task DAG 자동 삽입
- **간이 MCS/WMS** (Plugin): 상위 시스템 없는 중소 고객용 올인원 옵션

---

## 설계 시 해소해야 할 Open Risks

본 Milestone 착수 시 다음 리스크가 자연스럽게 해소되는 지점이 포함되어야 한다. risk_register 에 등재된 Open 리스크 중 MS-005 설계가 커버해야 하는 항목:

| Risk | 내용 요약 | 해소 지점 | 연결 TASK |
|------|-----------|----------|----------|
| **RSK-010** | 충전 세션 중 `charge contactor Closed` → 항상 `AlarmGrade::Emergency` 로 표면화 (정상 충전이 Emergency 오탐). Interlock 의도는 맞지만 presentation 계층 contract 누락 | **TASK-104** spec 작성 시 `charging_session_active` 상태 기반 alarm routing 필터 / `InterlockStop` AlarmGrade 변형 신설 / 관제 UI expected-interlock 처리 중 택1 | TASK-104 |
| **RSK-011** | Fleet adapter 가 로봇 건강 스냅샷을 consistent tick 으로 읽기 어려움 — `SharedSafetyState` + `SharedHealthState::envelope` + `SharedHealthState::demand` 3 Mutex 분산. 순차 read 중 safety_thread 갱신 시 inconsistent view 가능 | **TASK-049** Fleet Server 조립 시 `RobotHealthSnapshot { grade, envelope, demand }` atomic-swap 래퍼 설계 검토. ADR-015 Robot Session Actor 경계 안에서 single-owner 로 해소 시 Mutex 자체 제거 가능 | TASK-049 |

> 참고: RSK-010 은 TASK-103 RV-103-02 승격 (2026-04-18), RSK-011 은 TASK-103 RV-103-05 승격. 상세 원인/영향은 `risk_register.md` 참조.

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-044 | probe-orchestrator (Mission, Task DAG, Order) | Forge | Planned | core 도메인 타입 |
| TASK-045 | Plugin Port Trait (Scheduler, Planner, Traffic) | Forge | Planned | core/에 Trait 정의, ADR-004 §1 |
| TASK-046 | probe-plugin-scheduler (참조 구현) | Forge | Planned | Greedy 알고리즘 |
| TASK-047 | probe-plugin-planner (참조 구현) | Forge | Planned | A* |
| TASK-048 | probe-plugin-traffic (참조 구현) | Forge | Planned | 기본 트래픽 관리 |
| TASK-049 | Fleet Server 조립 (core + plugins + WebSocket) | Forge | Planned | servers/fleet — **RSK-011 해소 지점** (`RobotHealthSnapshot` atomic-swap 설계) |
| TASK-050 | Redis Stream 연동 (실시간 이벤트 팬아웃) | Forge | Planned | ADR-003 |
| TASK-104 | ChargerPort + WirelessChargerPort + 충전 스케줄링 | Forge | Planned | BmsPort 연동 (구 TASK-050A) — **RSK-010 해소 지점** (charging-session-aware alarm routing) |
| TASK-051 | Fleet Server E2E 테스트 | Sage | Planned | 전체 플로우 검증 |

---

## ADR-006에서 추가된 범위 (MS-011 연계)

- FacilityPort 통합 (차단문/엘리베이터 Task DAG 삽입)
- Plugin MCS/WMS (간이 반송 관리, 간이 재고 관리)
- 이 항목들은 MS-011에서 상세 Task 분배 예정
