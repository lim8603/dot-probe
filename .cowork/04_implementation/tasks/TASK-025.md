# TASK-025: DriveProfile 시스템 + DriveMethod/DriveCommand

| 항목 | 내용 |
|------|------|
| Task ID | TASK-025 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #013 |

---

## 의도

주행 모드별 가감속/속도 프로필을 정의하고, VelocityShaper를 통해 tick 파이프라인에 통합한다.

## 구현 내용

- `VelocityShaper` 구현 (motion.rs 신규)
- `DriveMethod`, `DriveProfile` 타입 정의 (types.rs)
- tick 파이프라인에 shaper 통합 (runtime.rs)

## 주요 결정

- Shaper를 runtime tick 안에서 호출 — 제어 주기 동기화 보장

## 산출물

- `core/probe-robot/src/motion.rs` (신규)
- `core/probe-robot/src/types.rs` (수정)
- `core/probe-robot/src/runtime.rs` (수정)

## 테스트

- 11개 단위 테스트
