# TASK-005: probe-clock (SimClock, DeterminismLevel, Seeded RNG)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-005 |
| 관련 Milestone | MS-001 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #009 |

---

## 의도

결정론적 시뮬레이션 시계와 크로스플랫폼 RNG를 구현한다.
동일 seed로 동일 결과를 재현할 수 있는 시뮬레이션 기반을 제공한다.

## 구현 내용

- SimClock — 시뮬레이션 시간 관리 (tick, pause, resume)
- DeterminismLevel enum — 결정론 수준 제어
- Seeded RNG — ChaCha8 기반 결정론적 난수 생성기
- 에러 타입 정의

## 주요 결정

- ChaCha8 채택 — 결정론 + 크로스플랫폼 + WASM 호환
- seed 기반 초기화 — 동일 seed → 동일 시뮬레이션 결과 보장

## 산출물

- `core/probe-clock/src/` (4 모듈: clock, rng, error, lib)

## 테스트

- 16개 (시계 tick/pause/resume, RNG 결정론 검증, seed 재현성)
