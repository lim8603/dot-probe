# MS-001: Core Framework

> Probe 시스템의 기반 크레이트 — World Model IR, Event Log, SimClock, Proto, WASM 파이프라인.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-001 |
| 관련 Intent | INT-002 (Probe Core Framework) |
| 의존 | 없음 (최초 마일스톤) |
| 상태 | Done |
| Task 범위 | TASK-001 ~ TASK-008 |
| 완료일 | 2026-04-04 |
| 테스트 | 120 tests (단위 102 + 통합 18) |
| 세션 | #009, #010 |

---

## 배경 및 의도

Probe 프레임워크의 모든 서버/클라이언트가 공유하는 핵심 도메인 크레이트를 구축한다. 시뮬레이션 결정론(determinism)과 WASM 호환성이 핵심 제약조건이다.

---

## 구현 결과

### 크레이트 구조

| 크레이트 | 역할 | WASM |
|----------|------|------|
| `proto/probe-proto` | gRPC 서비스 5개 (tonic-build codegen) | N |
| `core/probe-world` | IR 4-Layer (Floor, Zone, Route, Equipment), A* 경로 탐색 | Y |
| `core/probe-event` | ProbeEvent enum, EventLog, RunBundle, KPI | Y |
| `core/probe-clock` | SimClock, DeterminismLevel, ChaCha8 SeededRng | N |
| `core/probe-tests` | 통합 테스트 18건 | N |

### 주요 결정 (세션 #009~010)

- Workspace는 필요한 4 크레이트만 (YAGNI)
- System protoc 사용 (protobuf-src는 Windows MSVC 비호환)
- RouteGraph에 A* 알고리즘 (Human 요청)
- ChaCha8 for SeededRng — 결정론적, 크로스플랫폼, WASM 호환
- wasm feature flag 격리 (네이티브 빌드에 wasm-bindgen 미포함)
- ADR-004 채택: Hexagonal + DDD + Event Sourcing 하이브리드
- Repository trait은 서버 구현으로 지연 (YAGNI)
- 폴더 구조: `crates/` → `core/`, `proto/probe-proto` 분리

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-001 | Cargo workspace + CI | Forge | Done | 3-OS 빌드 매트릭스 |
| TASK-002 | Proto 정의 (gRPC 5개) | Forge | Done | tonic-build codegen |
| TASK-003 | probe-world (IR 4-Layer) | Forge | Done | Zone, RouteGraph, A* |
| TASK-004 | probe-event (EventLog) | Forge | Done | ProbeEvent, RunBundle |
| TASK-005 | probe-clock (SimClock) | Forge | Done | DeterminismLevel, SeededRng |
| TASK-006 | WASM 빌드 파이프라인 | Forge | Done | wasm-pack + CI |
| TASK-007 | Core 단위 테스트 | Forge | Done | 102 tests |
| TASK-008 | Core 통합 테스트 | Sage | Done | 18 integration tests |
