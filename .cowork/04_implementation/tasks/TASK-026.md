# TASK-026: 비대칭 가감속 + 도착 감속

| 항목 | 내용 |
|------|------|
| Task ID | TASK-026 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #014 |

---

## 의도

4사분면 ramp zero-crossing 처리와 물리 기반 도착 감속을 구현하여, 실제 AGV 운용에 필요한 정밀 속도 제어를 완성한다.

## 구현 내용

- `ramp()` 비대칭 가감속 함수 구현 (motion.rs)
- `arrival_speed_limit()`, `apply_arrival_limit()` 도착 감속 함수 (motion.rs)
- `set_arrival_profile()`, `compute_velocity()` Planner 통합 (planner.rs)

## 주요 결정

- 물리 기반 공식 `v = √(v_min² + 2·decel·d)` 채택 — 거리 비례 감속
- 도착 감속은 Planner 레벨에서 처리 — motion 레이어와 책임 분리

## 산출물

- `core/probe-robot/src/motion.rs` (수정)
- `core/probe-robot/src/planner.rs` (수정)

## 테스트

- 20개 (motion 16 + planner 4)
