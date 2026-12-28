# MS-002: Robot Adapter Layer

> RobotAdapter Port Trait, RobotRuntime Aggregate, 시뮬레이션 어댑터, VDA5050 도메인 타입.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-002 |
| 관련 Intent | INT-003 (Robot Control & Simulation) |
| 의존 | MS-001 |
| 상태 | Done |
| Task 범위 | TASK-009 ~ TASK-013 |
| 완료일 | 2026-04-04 |
| 테스트 | 272 tests (누적) |
| 세션 | #011 |

---

## 배경 및 의도

실차와 시뮬레이션이 동일한 도메인 로직을 공유하는 Adapter 패턴을 구축한다. ADR-001 (dispatch/interrupt 이원 구조)과 ADR-002 (Capability 동적 Set)가 핵심 설계 기반이다.

---

## 구현 결과

### 크레이트 구조

| 크레이트 | 역할 | 테스트 |
|----------|------|--------|
| `core/probe-adapter` | RobotAdapter Port Trait, Capabilities, TaskSpec | 21 |
| `core/probe-robot` | RobotRuntime (상태머신, 플래너, 모터, 안전) | 66 |
| `adapters/probe-adapter-sim` | tick 기반 가상 로봇 어댑터 | 22 |
| `adapters/probe-adapter-vda5050` | VDA5050 3.0 도메인 타입 + 매핑 | 25 |
| `core/probe-tests` | 통합 테스트 3모듈 | 15 추가 |

### 주요 결정 (세션 #011)

- `std::sync::mpsc` 채널 사용 (tokio-free core, ADR-004 준수)
- `Mutex<Option<Receiver>>` 패턴으로 Sync 준수
- 8-상태 `RobotInternalState` 머신 + 전이 가드
- Differential 키네마틱스 완전 구현; Mecanum/SingleSteer는 stub
- `SafetyMonitor` 배터리 임계치 기반 AlarmGrade (동적 스캐너 존은 MS-005로 지연)

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-009 | probe-adapter (RobotAdapter Trait) | Forge | Done | dispatch/interrupt, Capabilities, ADR-001/002 |
| TASK-010 | probe-adapter-sim (SimAdapter) | Forge | Done | tick 기반 가상 로봇, mpsc 채널 |
| TASK-011 | probe-robot (RobotRuntime) | Forge | Done | 상태머신, 플래너, 모터, 안전, FK |
| TASK-012 | probe-adapter-vda5050 초안 | Forge | Done | 도메인 타입 + 매핑 레이어 |
| TASK-013 | Adapter/Robot 통합 테스트 | Sage | Done | 3모듈 15 통합 테스트 |

---

## 후속 진화

- `RobotAdapter` trait은 MS-011 TASK-090에서 `FleetInterfacePort`로 확장 예정
- `adapters/` 디렉토리는 `interfaces/fleet-interfaces/`로 점진 통합 (ADR-013)
- 현장 조작은 `HmiRemotePort` / `HmiPanelPort`로 분리 (ADR-006 §1.4)
