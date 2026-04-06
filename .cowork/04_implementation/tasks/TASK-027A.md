# TASK-027A: S-curve jerk-limited 속도 프로필

| 항목 | 내용 |
|------|------|
| Task ID | TASK-027A |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #014 |

---

## 의도

고속 AGV(8km/h) 환경에서 적재물 안전을 위해 가가속도(jerk) 제한이 포함된 S-curve 속도 프로필을 구현한다.

## 구현 내용

- S-curve jerk-limited 속도 프로필 구현 (motion.rs)
- `DriveProfile.linear_jerk`, `DriveProfile.angular_jerk` 필드 추가 (types.rs)

## 주요 결정

- 7구간 S-curve 프로필 채택 — 가속/정속/감속 각 구간의 jerk 연속성 보장

## 산출물

- `core/probe-robot/src/motion.rs` (수정)
- `core/probe-robot/src/types.rs` (수정)

## 테스트

- 6개 단위 테스트
