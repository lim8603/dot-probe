# TASK-004: probe-event (ProbeEvent enum, EventLog, RunBundle)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-004 |
| 관련 Milestone | MS-001 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #009 |

---

## 의도

이벤트 소싱 기반 시뮬레이션 상태 기록 및 재생 시스템을 구현한다.
모든 시뮬레이션 변경을 이벤트로 기록하여 결정론적 재현을 가능하게 한다.

## 구현 내용

- ProbeEvent enum (18개 이벤트 타입)
- EventLog — 시간순 이벤트 기록/조회
- RunBundle — 시뮬레이션 실행 단위 (메타데이터 + 이벤트 로그)
- 에러 타입 정의

## 주요 결정

- Hybrid ES 채택 — 직접 상태 변경 + 이벤트 기록 병행
- Repository trait 지연 — YAGNI 원칙 (현 단계에서 불필요)

## 산출물

- `core/probe-event/src/` (5 모듈: event, event_log, run_bundle, error, lib)

## 테스트

- 12개 (이벤트 생성, 로그 기록/조회, RunBundle 라이프사이클)
