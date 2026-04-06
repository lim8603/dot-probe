# TASK-027B: 조향 케이블 보호 + 3단계 readiness 설정화

| 항목 | 내용 |
|------|------|
| Task ID | TASK-027B |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #014 |

---

## 의도

SingleSteer 조향축의 360° 회전을 방지하여 케이블 손상을 예방하고, 속도 감쇠를 3단계 readiness로 설정화한다.

## 구현 내용

- `SteeringServo` ±98° clamp 적용 (motor.rs)
- `SteeringReadiness` 3단계 정의 및 속도 감쇠 연동 (motor.rs)

## 주요 결정

- ±98° 물리 제한 — 실차 케이블 wrap 한계 기준
- 3단계 readiness(Ready/Approaching/NotReady)로 속도 감쇠 비율 설정화

## 산출물

- `core/probe-robot/src/motor.rs` (수정)

## 테스트

- 9개 단위 테스트
