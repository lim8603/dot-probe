# TASK-082 — SensorUpdateTask + DeviceManager (Connectable lifecycle)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-082 |
| 관련 Milestone | MS-010 (Device & Attachment Framework) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **In Progress** |
| 의존 | TASK-081A (Done), TASK-028 (Done) |
| 시작일 | 2026-04-25 |
| 완료일 | — |
| 참조 세션 | #055 (2026-04-25) |

---

## 개요

ADR-006 §2 디바이스 갱신 구조의 runtime 인프라 구현.

- **DeviceDriver trait**: `read()` / `write()` 주기적 cycle 계약
- **Connectable trait**: transport lifecycle (connect/disconnect)
- **DeviceManager**: driver health 모니터링 + reconnect 관리
- **SensorUpdateTask**: relay 디바이스 공유 cycle (IoMap 경유)
- **DeviceTask**: connectable 디바이스 개별 cycle

driver 인스턴스 생성(Factory)은 TASK-086 범위. 본 TASK는 Stub driver로 검증.

---

## Essence (Human 승인, 2026-04-25 #055)

| Q | 결정 | 근거 |
|---|------|------|
| **소유권** | **B(상태 분리)** — DeviceTask가 driver 단독 소유. cross-thread는 SharedState 경유 | driver `&mut self` 자유, 소비자 블로킹 없음 |
| **trait 배치** | DeviceDriver + Connectable + DeviceError → `probe-device` | driver 크레이트가 probe-device만 의존 |
| **두 유형** | Relay = SensorUpdateTask (공유 1개) / Connectable = DeviceTask (디바이스별) | ADR-006 §1.2 |
| **Factory** | TASK-086으로 위임. TASK-082는 Stub으로 검증 | trait 먼저 → Stub 검증 → 실제 구현 패턴 |

---

## Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| **A** | `probe-device`: DeviceDriver trait + Connectable trait + DeviceError | In Progress |
| **B** | `probe-runtime`: DeviceTask + SensorUpdateTask + DeviceManager | Planned |
| **C** | 통합: RobotProcess에 DeviceManager 연결 + Stub 기반 lifecycle 테스트 | Planned |
| **R** | 셀프 리뷰 + Human 리뷰 → 승인 후 Done | Planned |
| **D** | Docs & Sync | Planned |
