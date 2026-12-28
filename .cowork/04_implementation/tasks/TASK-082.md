# TASK-082 — SensorUpdateTask + DeviceManager (Connectable lifecycle)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-082 |
| 관련 Milestone | MS-010 (Device & Attachment Framework) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done (2026-06-16 #063)** |
| 의존 | TASK-081 §A (Done), TASK-028 (Done) |
| 시작일 | 2026-04-25 |
| 완료일 | 2026-06-16 |
| 참조 세션 | #055 (Phase A), #056 (Phase B~D 구현+리뷰), #063 (Phase D 종결) |

---

## 개요

ADR-006 §2 디바이스 갱신 구조의 runtime 인프라 구현.

- **DeviceDriver trait**: `read()` / `write()` 주기적 cycle 계약
- **Connectable trait**: transport lifecycle (connect/disconnect/reset)
- **DeviceManager**: driver lifecycle 관리 (passive struct)
- **SensorUpdateTask**: relay 디바이스 공유 cycle (IoMap 경유)
- **DeviceTask**: connectable 디바이스 개별 cycle

driver 인스턴스 생성(Factory)은 TASK-086 범위. 본 TASK는 Stub driver로 검증.

---

## Essence (Human 승인, 2026-04-25 #055~#056)

### Phase A (trait 설계)

| Q | 결정 | 근거 |
|---|------|------|
| **갱신 구조** | `DeviceDriver::read()` → SharedState push → 소비자 snapshot | ROS 2 ros2_control + EtherCAT Process Image + 현장 3-signal 관례 |
| **소유권** | **B(상태 분리)** — DeviceTask가 driver 단독 소유, cross-thread는 SharedState 경유 | driver `&mut self` 자유, 소비자 블로킹 없음 |
| **trait 배치** | DeviceDriver + Connectable + DeviceError → `probe-device` | driver 크레이트가 probe-device만 의존 |
| **두 유형** | Relay = SensorUpdateTask / Connectable = DeviceTask | ADR-006 §1.2 |
| **Factory** | TASK-086 위임 | trait 먼저 → Stub 검증 → 실제 구현 |

### Phase B (runtime 인프라)

| Q | 결정 | 근거 |
|---|------|------|
| **스레드 모델** | `std::thread` | safety/control_thread 선례, HW I/O 블로킹 |
| **이중 카운터** | `connect_failures` / `cycle_failures` 별도 관리 | 연결 실패 ≠ 읽기/쓰기 실패 — 원인이 다름 |
| **disconnect 실패** | 로그 경고 + 진행 (dirty reconnect 계약) | driver의 connect()가 stale 리소스 정리 책임 |
| **reset()** | disconnect와 별개 독립 동작. Error 직전 자동 1회 시도 | 현장 1순위 조치 = 소프트웨어 리셋 |
| **auto_connect** | reconnect 제어 옵션. 현재 연결 불간섭, 다음 사이클 반영 | 1:1 원칙 — 옵션은 재연결 기능에만 영향 |
| **DeviceManager** | Passive struct (spawn + shutdown + query) | reconnect는 DeviceTask 내부 |
| **파일 배치** | `device_task.rs` + `device_manager.rs` | 기존 thread 패턴 |

### Phase C (RobotProcess 통합)

| Q | 결정 | 근거 |
|---|------|------|
| **위치** | RobotProcess 필드 `device_manager: DeviceManager` | 기존 handle 패턴 |
| **ShutdownSignal** | RobotProcess의 signal 공유 (`with_shutdown`) | 단일 shutdown |
| **디바이스 추가** | spawn 후 동적 추가 (`&mut DeviceManager` accessor) | hot-plug 대응 |
| **shutdown 순서** | DeviceManager → Supervisor → Control → Safety | 디바이스 먼저 |

---

## Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| **A** | `probe-device`: DeviceDriver + Connectable + DeviceError + reset() | **Done** (#055) |
| **B** | `probe-runtime`: DeviceTask + SensorUpdateTask + DeviceManager + 이중 카운터 + auto_connect | **Done** (#056) |
| **C** | RobotProcess에 DeviceManager 통합 + Stub 기반 lifecycle 테스트 | **Done** (#056) |
| **R** | 셀프 리뷰 + Human 리뷰 | **Done** (#056) |
| **D** | Docs & Sync | **Done** (#063) — registry/milestone/project_state 동기화. 재개 시 `cargo test -p probe-device -p probe-runtime` 그린 재확인 (probe-device 56 + probe-runtime 통과, 0 failed) |

---

## 산출물

| 파일 | 신규/수정 | 내용 |
|------|-----------|------|
| `probe-device/src/driver.rs` | 수정 | Phase A: DeviceDriver + Connectable + DeviceError (11 tests). Phase B: `reset()` + dirty reconnect 계약 (+3 tests) |
| `probe-runtime/src/device_task.rs` | **신규** | DeviceTask + SensorUpdateTask + SharedDeviceState + 이중 카운터 + graceful_disconnect + try_reset + auto_connect (17 tests) |
| `probe-runtime/src/device_manager.rs` | **신규** | DeviceManager passive struct (3 tests) |
| `probe-runtime/src/process.rs` | 수정 | DeviceManager 통합 + shutdown 순서 (1 test) |
| `probe-runtime/src/lib.rs` | 수정 | 2 module + 2 re-export |
| `probe-runtime/Cargo.toml` | 수정 | `probe-device` 의존성 |

**테스트 델타**: +24 (probe-device +3, probe-runtime +21). workspace 1408 → 1432.

---

## 알려진 제한/후속

| 항목 | 범위 | 비고 |
|------|------|------|
| 명시적 disconnect (외부 명령) | Phase C 이후 | RobotProcess 명령 체계와 함께 설계 |
| Error 상태 외부 복구 | Phase C 이후 | task 재시작 또는 수동 reset 경로 |
| 운영자 수동 reset 명령 | Phase C 이후 | DeviceManager에 reset_device() 추가 |
| DeviceFactory (driver 인스턴스 생성) | TASK-086 | trait 먼저 → Stub 검증 → 실제 구현 |
