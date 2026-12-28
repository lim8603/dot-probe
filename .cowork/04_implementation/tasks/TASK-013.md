# TASK-013: Adapter/Robot 통합 테스트

| 항목 | 내용 |
|------|------|
| Task ID | TASK-013 |
| 관련 Milestone | MS-002 |
| 담당 | Sage |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #011 |

---

## 의도

어댑터-로봇 파이프라인 전체를 검증하고, DoubleSteer 키네마틱스를 보강하여 MS-002의 품질 기준을 충족한다.

## 구현 내용

- adapter_robot 통합 테스트 5건
- vda5050_mapping 통합 테스트 5건
- adapter_determinism 테스트 8건 (동일 seed → 동일 결과)
- DoubleSteer 키네마틱스 추가 (types.rs, motor.rs)

## 주요 결정

- 결정론 테스트 도입 — 동일 seed 입력 시 동일 결과를 보장
- DoubleSteer를 first-class variant로 추가 (stub → 구현)

## 산출물

- `core/probe-tests/src/` (adapter_robot 5, vda5050_mapping 5, adapter_determinism 8)
- `core/probe-robot/src/types.rs` (DoubleSteer 추가)
- `core/probe-robot/src/motor.rs` (DoubleSteer FK 추가)

## 테스트

- 15개 통합 테스트 + 3개 단위 테스트 = 18개
- MS-002 최종 누적: 272 tests
