# TASK-009: core/probe-adapter — RobotAdapter Port Trait, Capabilities, TaskSpec

| 항목 | 내용 |
|------|------|
| Task ID | TASK-009 |
| 관련 Milestone | MS-002 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #011 |

---

## 의도

Hexagonal Architecture의 Port를 정의한다. 실차와 시뮬레이션 모두 동일한 인터페이스로 연동할 수 있도록 RobotAdapter 트레이트와 공통 도메인 타입을 설계한다.

## 구현 내용

- `RobotAdapter` 포트 트레이트 정의 (adapter.rs)
- `CapabilityId`, `Capabilities` (HashSet 기반 + Well-Known &str 상수)
- `TaskSpec`, `AdapterAck`, `Interrupt` 도메인 타입
- `RobotOperatingMode`, `RobotStateUpdated`, `RobotTaskEvent` 이벤트 타입
- 에러 타입 정의 (error.rs)

## 주요 결정

- `std::sync::mpsc` 채택 — tokio-free core 유지 (ADR-004)
- Well-Known capability는 &str 상수로 정의
- ADR-001 (Hexagonal), ADR-002 (Event-Driven) 적용

## 산출물

- `core/probe-adapter/src/types.rs`
- `core/probe-adapter/src/state.rs`
- `core/probe-adapter/src/adapter.rs`
- `core/probe-adapter/src/error.rs`

## 테스트

- 21개 단위 테스트
