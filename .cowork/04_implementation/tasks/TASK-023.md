# TASK-023: SingleSteer 편심 오프셋 + 조향 PID

| 항목 | 내용 |
|------|------|
| Task ID | TASK-023 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #013 |

---

## 의도

실차 정밀도를 위해 편심축 보정과 조향 서보 PID를 추가하여 SingleSteer 기구학의 현실 적합도를 높인다.

## 구현 내용

- `SteeringServo` PID 제어기 구현 (motor.rs)
- 편심 오프셋 역기구학 적용 (motor.rs)
- `SingleSteerFK::with_offset` 순기구학 보정 (kinematics.rs)

## 주요 결정

- 편심축 보정을 순기구학과 역기구학 양쪽에 동시 적용 — 양방향 일관성 보장

## 산출물

- `core/probe-robot/src/motor.rs` (수정)
- `core/probe-robot/src/kinematics.rs` (수정)

## 테스트

- TASK-020 통합 테스트에 포함
