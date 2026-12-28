# TASK-007: Core 크레이트 단위 테스트

| 항목 | 내용 |
|------|------|
| Task ID | TASK-007 |
| 관련 Milestone | MS-001 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #010 |

---

## 의도

3개 core 크레이트(probe-world, probe-event, probe-clock)의 포괄적 단위 테스트를 작성한다.
모듈별 gap 분석 후 누락된 테스트 케이스를 보강한다.

## 구현 내용

- probe-world: 31개 테스트 (IR 레이어, Zone, RouteGraph, WorldPack)
- probe-event: 13개 테스트 (ProbeEvent, EventLog, RunBundle)
- probe-clock: 14개 테스트 (SimClock, RNG, DeterminismLevel)
- 13개 모듈에 테스트 추가

## 주요 결정

- 모듈별 gap 분석 수행 후 우선순위 기반 테스트 작성
- clippy clean 통과 필수

## 산출물

- `core/probe-world/src/` 내 테스트 모듈
- `core/probe-event/src/` 내 테스트 모듈
- `core/probe-clock/src/` 내 테스트 모듈

## 테스트

- 58개 신규 → 누적 102개 (기존 44 + 신규 58)
