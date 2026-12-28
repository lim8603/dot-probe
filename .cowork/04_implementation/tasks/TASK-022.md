# TASK-022: DoubleSteer 좌표 분리 + ICC 곡선 주행

| 항목 | 내용 |
|------|------|
| Task ID | TASK-022 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #013 |

---

## 의도

6종 DriveMethod 기반 ICC(Instantaneous Center of Curvature) 곡선 주행을 구현하여 DoubleSteer AGV의 전 주행 모드를 커버한다.

## 구현 내용

- DoubleSteerFK 구현 — 6종 모드 자동 선택 로직 (kinematics.rs)
- `DoubleSteerMode` enum 정의 (Straight, CounterSteer, FrontSteer, RearSteer, CrabSteer, PivotTurn)

## 주요 결정

- 6종 모드를 전·후 조향각 차이로 자동 분류 — 수동 모드 전환 불필요

## 산출물

- `core/probe-robot/src/kinematics.rs` (수정)
- `core/probe-robot/src/types.rs` (수정)

## 테스트

- TASK-020 통합 테스트에 포함
