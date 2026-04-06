# TASK-008: Core 크레이트 통합 테스트

| 항목 | 내용 |
|------|------|
| Task ID | TASK-008 |
| 관련 Milestone | MS-001 |
| 담당 | Sage |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #010 |

---

## 의도

크레이트 간 통합 검증과 ADR-004 아키텍처 리팩터링을 수행한다.
core 크레이트가 올바르게 협력하는지 end-to-end 시나리오로 확인한다.

## 구현 내용

- world_pipeline 통합 테스트 (5개)
- clock_event 통합 테스트 (5개)
- simulation_lifecycle 통합 테스트 (3개)
- determinism 통합 테스트 (5개)
- `crates/` → `core/` 디렉토리 재구조화 (ADR-004)

## 주요 결정

- ADR-004 채택 — Hexagonal + DDD + ES hybrid 아키텍처
- CQRS 미채택 (현 단계에서 과도)
- `core/adapters/plugins/servers` 4-tier 디렉토리 구조 확정

## 산출물

- `core/probe-tests/src/` (4개 통합 테스트 모듈)
- 디렉토리 재구조화: `crates/` → `core/`

## 테스트

- 18개 통합 테스트 → MS-001 최종 120 tests 달성
