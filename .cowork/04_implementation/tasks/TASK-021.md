# TASK-021: Mecanum 3축 속도 벡터

| 항목 | 내용 |
|------|------|
| Task ID | TASK-021 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #013 |

---

## 의도

Mecanum 드라이브의 Y축 strafing 및 바퀴 위치 기반 omega를 지원하여 전방향 이동 기구학을 완성한다.

## 구현 내용

- Mecanum 3축 역기구학 구현 (motor.rs)
- `VelocityCommand.lateral` 필드 추가 (types.rs)

## 주요 결정

- TASK-020 커밋에 통합 — 기구학 전체를 하나의 커밋으로 구성

## 산출물

- `core/probe-robot/src/motor.rs` (수정)
- `core/probe-robot/src/types.rs` (수정)

## 테스트

- TASK-020 통합 테스트에 포함
