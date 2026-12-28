# TASK-110 — MS-010 통합 테스트

| 항목 | 내용 |
|------|------|
| Task ID | TASK-110 |
| Milestone | MS-010 |
| Intent | INT-003 |
| 담당 | Sage |
| 상태 | **Done (2026-06-24 #065)** |
| 선행 | TASK-081~089 + 103S |
| 비고 | 구 TASK-089A |

## 목표

MS-010 런타임 합성(Device/Attachment/Safety/Recording/Maintenance)을 하나의 `RobotProcess` 에서 end-to-end 검증.

## 산출물

- `core/probe-tests/src/ms010_device_attachment.rs` 신규 — `ms010_full_stack_boots_runs_and_shuts_down`:
  - **Device**: `VirtualBattery`(TASK-087) device_manager 부착, 사이클.
  - **Attachment**: `VirtualLift`(TASK-087) Direct-Control 서브런타임(TASK-085), `LiftUp` → `Active → Holding` 단언.
  - **Safety brake**: `StubBrake` 를 `BrakeBinding` 으로 safety thread 결선(TASK-103 §S), 종료 시 safe-rest engage(`desired=Engaged`) 단언.
  - **Recording**: `RecordingTask` 에 pose 포인트 5개 push → 종료 후 sink 캡처 단언(`MemorySink` 공유 어댑터).
  - **Maintenance**: **실 `SqliteStore::open_in_memory()`** 부착 → `MaintenanceRecord` upsert → 종료 후 `get`/`count` 로 영속 단언 (실 SQLite 플러그인을 라이브 런타임에서 실행).
- probe-tests deps 추가: probe-attachment/recording/localization/navigation/perception + virtual device/lift + maintenance-sqlite, dev: tokio/async-trait.

## 검증

- probe-tests 55 tests(ms010 포함) 0 failed. 전체 워크스페이스 1586 0 failed, clippy 0, fmt clean.

## 범위 노트

- toml→Factory 조립은 TASK-086/088(`servers/robot`)에서 검증됨(factory 5 tests + 바이너리 부팅). 본 TASK 는 **런타임 합성 통합**에 집중.
- InfluxDB 실 드라이버는 자체 크레이트에서 mock 서버 테스트로 검증(중복 회피). 본 통합은 recording 경로를 `MemorySink` 로, maintenance 경로를 실 SQLite 로 커버.
