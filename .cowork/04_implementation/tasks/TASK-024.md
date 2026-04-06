# TASK-024: probe-math 유틸리티 크레이트

| 항목 | 내용 |
|------|------|
| Task ID | TASK-024 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #013 |

---

## 의도

각도 정규화, 좌표 변환, 교점 계산, Exact arc 적분 등 여러 크레이트에서 공유하는 수학 유틸리티를 독립 크레이트로 분리한다.

## 구현 내용

- `core/probe-math/` 크레이트 신규 생성
- 5개 모듈: angle, coord, distance, geometry, odometry

## 주요 결정

- 독립 크레이트로 분리 — 6개 하위 Task(TASK-020~025)에서 공유 사용
- no_std 호환 고려하여 외부 의존성 최소화

## 산출물

- `core/probe-math/` (신규 크레이트)

## 테스트

- 33개 단위 테스트
