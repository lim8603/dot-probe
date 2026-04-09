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

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-044 | probe-orchestrator (Mission, Task DAG, Order) | Forge | Planned | core 도메인 타입 |
| TASK-045 | Plugin Port Trait (Scheduler, Planner, Traffic) | Forge | Planned | core/에 Trait 정의, ADR-004 §1 |
| TASK-046 | probe-plugin-scheduler (참조 구현) | Forge | Planned | Greedy 알고리즘 |
| TASK-047 | probe-plugin-planner (참조 구현) | Forge | Planned | A* |
| TASK-048 | probe-plugin-traffic (참조 구현) | Forge | Planned | 기본 트래픽 관리 |
| TASK-049 | Fleet Server 조립 (core + plugins + WebSocket) | Forge | Planned | servers/fleet |
| TASK-050 | Redis Stream 연동 (실시간 이벤트 팬아웃) | Forge | Planned | ADR-003 |
| TASK-104 | ChargerPort + WirelessChargerPort + 충전 스케줄링 | Forge | Planned | BmsPort 연동 (구 TASK-050A) |
| TASK-051 | Fleet Server E2E 테스트 | Sage | Planned | 전체 플로우 검증 |

---

## ADR-006에서 추가된 범위 (MS-011 연계)

- FacilityPort 통합 (차단문/엘리베이터 Task DAG 삽입)
- Plugin MCS/WMS (간이 반송 관리, 간이 재고 관리)
- 이 항목들은 MS-011에서 상세 Task 분배 예정
