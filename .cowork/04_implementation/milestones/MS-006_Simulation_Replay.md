# MS-006: Simulation & Replay

> 시뮬레이션 서버, Event Log 3계층 파이프라인, Replay 엔진, 결정론 검증.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-006 |
| 관련 Intent | INT-002 (Core Framework), INT-003 (Robot Control) |
| 관련 ADR | ADR-003 (EventLog Pipeline), ADR-004 (Hexagonal), ADR-006 (Robot Port Architecture) |
| 의존 | MS-002, MS-004 |
| 상태 | Planned |
| Task 범위 | TASK-052 ~ TASK-056 |

---

## 배경 및 의도

Probe의 핵심 가치 중 하나는 "Simulation-First". 실제 로봇 배치 전에 시뮬레이션으로 검증하고, 운영 중에는 Event Log를 Replay하여 문제를 재현한다. 동일 seed → 동일 결과(결정론)가 보장되어야 한다.

ADR-006에서 추가된 범위:
- 가상 디바이스 구현 (`probe-device-virtual`) — MS-010 연계
- 시뮬레이션에서도 동일한 Device/Attachment Port Trait 사용

---

## Task 요약

| Task | 제목 | 담당 | 상태 | 핵심 산출물 |
|------|------|------|------|------------|
| TASK-052 | Simulation Server 조립 | Forge | Planned | servers/simulation, probe-robot + 가상 센서 |
| TASK-053 | Event Log 3계층 파이프라인 | Forge | Planned | File → Redis → TimescaleDB, ADR-003 |
| TASK-054 | Replay 엔진 | Forge | Planned | RunBundle 로드, SimClock 재생 |
| TASK-055 | Benchmark 비교 | Forge | Planned | Plugin 조합별 KPI 측정 |
| TASK-056 | Determinism 검증 테스트 | Sage | Planned | 동일 seed → 동일 결과 |
