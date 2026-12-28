# TASK-011: core/probe-robot — RobotRuntime Aggregate

| 항목 | 내용 |
|------|------|
| Task ID | TASK-011 |
| 관련 Milestone | MS-002 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #011 |

---

## 의도

로봇 도메인의 핵심을 구현한다. 상태머신, 키네마틱스, 경로 플래너, 모터 제어, 안전 모니터를 포함하는 RobotRuntime Aggregate Root를 구축한다.

## 구현 내용

- 8-상태 `RobotInternalState` 상태머신 (가드 전이)
- `KinematicsModel` 4종: Differential, Ackermann, Mecanum, DoubleSteer
- `VelocityCommand`, `WheelVelocities` 모터 타입
- Differential FK 완전 구현 (나머지 stub)
- `SafetyMonitor` 배터리 기반 안전 감시
- `RobotRuntime` Aggregate Root + tick() 기반 진행

## 주요 결정

- 8-상태 머신 채택 (가드 전이로 불법 전이 방지)
- Differential FK만 완전 구현, 나머지 키네마틱스는 stub
- SafetyMonitor는 배터리 수준 기반
- DoubleSteer — 세션 중 Human 요청으로 first-class variant 추가

## 산출물

- `core/probe-robot/src/types.rs`
- `core/probe-robot/src/state.rs`
- `core/probe-robot/src/localization.rs`
- `core/probe-robot/src/planner.rs`
- `core/probe-robot/src/motor.rs`
- `core/probe-robot/src/safety.rs`
- `core/probe-robot/src/runtime.rs`
- `core/probe-robot/src/error.rs`

## 테스트

- 66개 단위 테스트
