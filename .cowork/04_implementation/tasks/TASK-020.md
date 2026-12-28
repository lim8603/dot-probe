# TASK-020: Forward/Inverse Kinematics 전 타입 보강

| 항목 | 내용 |
|------|------|
| Task ID | TASK-020 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #013 |

---

## 의도

4종 드라이브 타입(Differential, SingleSteer, DoubleSteer, Mecanum)의 순기구학/역기구학을 완전 구현하고, 포화 보상 로직을 추가하여 실차 수준의 오도메트리 정밀도를 확보한다.

## 구현 내용

- `ForwardKinematics` trait 정의 + 4종 구현체 (DifferentialFK, SingleSteerFK, DoubleSteerFK, MecanumFK)
- `Pose`, `RobotVelocity`, `DoubleSteerMode` 타입 보강
- 포화 보상 로직 내장

## 주요 결정

- Exact arc 적분 채택 (Euler 근사 대신) — 곡선 주행 오차 최소화
- SingleSteer의 drive_speed를 물리 휠 속도로 변경 — 엔코더 직결 매핑

## 산출물

- `core/probe-robot/src/kinematics.rs` (신규)
- `core/probe-robot/src/types.rs` (수정)

## 테스트

- 15개 통합 테스트 (kinematics_integration.rs)
