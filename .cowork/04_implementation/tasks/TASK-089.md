# TASK-089 — RecordingTask + MaintenanceTask + DeviceInfo 확장

| 항목 | 내용 |
|------|------|
| Task ID | TASK-089 |
| Milestone | MS-010 (데이터 기록 + 예지보전) |
| Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done (2026-06-24 #065)** |
| 선행 | TASK-082 (DeviceManager) |
| 관련 ADR | ADR-006 §2 (RecordingTask/MaintenanceTask), §7 (데이터 기록 전략), ADR-016 R2/R3 |

## 목표

로봇 로컬 데이터 기록 2종(ADR-006 §7): 실시간 시계열(InfluxDB) + 예지보전 누적집계(SQLite). "로봇은 기록만, 분석은 로봇 밖".

## Essence (Human 승인)

- **InfluxDB = Port + 실 line-protocol 드라이버**(`plugins/`, mock 서버 테스트). SQLite = 내장형 실 구현.
- **환경 발견**: 머신이 VS2026 Community C++ 툴체인 보유(cl.exe via vswhere) → rusqlite bundled 빌드 가능 확인. InfluxDB 는 로컬 평문 HTTP 라 TLS 불필요 → reqwest `default-features=false`.

## 산출물

### DeviceInfo 확장 (`ports/probe-device`)
- `MaintenanceCounters{total_hours, cycle_count, error_count}` + `DeviceInfo::maintenance()` default `ZERO` (기존 impl 회귀 0).

### 포트 (`ports/probe-recording` 신규 크레이트)
- `recording`: `RecordPoint`(measurement/tags/fields/ts 빌더) + `FieldValue`(Float/Int/UInt/Bool/Str) + `RecordingSink`(async-trait) + `RecordingError` + `MemorySink`.
- `maintenance`: `MaintenanceRecord` + `MaintenanceStore`(async-trait) + `MaintenanceError` + `MemoryStore`(latest-wins/device).
- deps: async-trait, thiserror (경량 — heavy dep 는 plugins 로 격리, ADR-016 R2/R3).

### 런타임 태스크 (`core/probe-runtime`)
- `recording.rs`: `RecordingTask`(tokio task) — bounded 채널 drain → 배치(size/interval) → `sink.write`. **best-effort**(채널 full=드롭, write 실패=배치 드롭, 로봇 절대 미블록). 종료 시 final drain+flush.
- `maintenance.rs`: `MaintenanceTask` 동형 → `store.upsert`.
- `process.rs`: `attach_recording`/`attach_maintenance` post-spawn + `recording()`/`maintenance()` 접근자 + shutdown 시 **마지막에 join**(생산자 정지 후 tail drain).

### 실 드라이버 (`plugins/adapters/`)
- `recording/probe-recording-influxdb`: 순수 line-protocol 인코더(이스케이핑/타입 suffix `i`/`u`/`t`f`/quoted, 검증) + `InfluxSink`(reqwest, `/api/v2/write?precision=ms`, `Authorization: Token`). **mock TcpListener 서버 테스트**(line protocol/auth/204/non-2xx/conn-fail).
- `maintenance/probe-maintenance-sqlite`: `SqliteStore`(rusqlite bundled, `Arc<Mutex<Connection>>`, async upsert=spawn_blocking + 트랜잭션 ON CONFLICT upsert) + `open`/`open_in_memory`/`get`/`count`.

## 검증

- probe-recording 8 + influxdb 15 + sqlite 6 + runtime recording 3/maintenance 2 + process 1. clippy 0, fmt clean.
- 전체 워크스페이스 1533 → 1586 (TASK-089/103S/110 합산 +53).

## 후속

- 생산자 와이어링(control 루프 pose/속도 → RecordingTask, device `maintenance()` 폴링 → MaintenanceTask)은 control 통합/integration milestone-scope.
- InfluxDB HTTPS(원격) 필요 시 reqwest TLS feature 추가(빌드툴 보유).
