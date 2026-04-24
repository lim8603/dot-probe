# TASK-081C: Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081C |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 Layer 1 |
| 상위 TASK | TASK-081 (umbrella) |
| Phase 시리즈 | TASK-081A (Done) · TASK-081B (Planned) · **TASK-081C (본, Done)** · TASK-081D (크레이트 해체, Planned) |
| 관련 ADR | ADR-006 §1.2 · ADR-013 Amendment 2026-04-18 (slot 모듈 패턴) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done (2026-04-24 #052 — 단일 세션 Phase A → B → C)** |
| 시작일 | 2026-04-24 (#052) |
| 완료일 | 2026-04-24 (#052) |
| 의존 | TASK-081A (DeviceInfo supertrait 확정 ✅) · TASK-034 (Scanner/IMU 산출물 존재 ✅) |
| 후속 차단자 해제 | TASK-081B (VisionPort 신규 slot 모듈 참조 패턴 확보 ✅) / TASK-081D (모듈 → 크레이트 해체 단순화 ✅) 전제 충족 |

---

## 의도

MS-010 Phase 1 에서 BMS / Contactor / Brake 가 모두 `probe-device::{slot}/{mod,types,port,stub}.rs` 4-파일 slot 모듈 구조로 일관화된 반면, TASK-034 (2026-04-09 #019) 에서 도입된 `sensor.rs` 는 **single-file 에 ScannerPort + ImuPort 2 slot 이 혼재**한 상태로 남아있다. `types.rs` 도 공통 타입 (`SensorHealth` / `MountingPosition`) 과 scanner/imu domain 타입 (`LaserScan2D` / `PointCloud3D` / `DepthImage` / `ImuData` 등) 이 섞여 있다.

### 이 TASK 가 필요한 이유

1. **일관성** — BMS/Contactor/Brake slot 모듈 패턴 (ADR-013 Amendment 2026-04-18 명문화) 이 5개 slot (Scanner/IMU/BMS/Contactor/Brake) 중 3개에만 적용된 비대칭 해소
2. **TASK-081B 선행** — VisionPort/IoMapPort 를 `vision/` / `iomap/` slot 모듈로 만들 때 `scanner/` / `imu/` 선례가 있어야 패턴 확립
3. **TASK-081D 단순화** — 크레이트 해체 시 "모듈 분리 + 크레이트 분리" 2 작업을 한 TASK 에 묶으면 위험 집중. 모듈 분리를 먼저 끝내두면 TASK-081D 는 "Cargo workspace 재편" 단일 축 작업으로 축소
4. **DeviceInfo supertrait 흡수 완성** — TASK-081A 는 BMS/Contactor/Brake 3종만 대상이었음. `ScannerPort` + `ImuPort` 도 동일 supertrait 로 흡수하여 5 Port 전부 `: DeviceInfo` 로 통일

## 범위

### 파일 구조 (목표)

```
core/probe-device/src/
├── lib.rs                             # re-export 갱신
├── device_info.rs                     # (이미 있음)
├── error.rs                           # (공통) 유지
├── common.rs (or types.rs 축소)        # SensorHealth / SensorStatus / MountingPosition 만
├── scanner/                           # (신규)
│   ├── mod.rs                         # re-export + tests
│   ├── types.rs                       # LaserScan2D / PointCloud3D / DepthImage / ScanData / SafetyFieldStatus / ScannerType / CameraIntrinsics / Point3D
│   ├── port.rs                        # ScannerPort trait (: DeviceInfo)
│   └── stub.rs                        # StubScanner (impl DeviceInfo + impl ScannerPort)
├── imu/                               # (신규)
│   ├── mod.rs
│   ├── types.rs                       # ImuData / ImuCapability
│   ├── port.rs                        # ImuPort trait (: DeviceInfo)
│   └── stub.rs                        # StubImu
├── bms/ · contactor/ · brake/         # (이미 있음)
```

### 핵심 작업

1. **sensor.rs → scanner/ + imu/ 분리** — TASK-034 산출물 이식. trait / Stub / test 전체
2. **types.rs 재분류** — 공통 타입 (`SensorHealth` / `SensorStatus` / `MountingPosition`) 만 유지, scanner/imu domain 타입은 각 `{slot}/types.rs` 로 이동
3. **ScannerPort + ImuPort `: DeviceInfo` supertrait 흡수** — `device_id()` / `update_rate_hz()` / `health()` 제거, `impl DeviceInfo for StubScanner/StubImu` 블록 분리 (TASK-081A 선례 답습)
4. **re-export 호환성** — `lib.rs` 에서 `pub use scanner::{LaserScan2D, PointCloud3D, ...}` 유지하여 기존 호출처 import 경로 보존 (점진 마이그레이션). 신규 코드는 slot 경로 사용 권장
5. **`Point3D` / `CameraIntrinsics` 위치 결정** — scanner + vision 공용 가능성 있음. Human Essence Q 에서 결정 (현재 안: `scanner/types.rs` 내부 → VisionPort 설계 시점에 `common.rs` 승격 재평가)

## 본질 결정 (Human 승인, 2026-04-24 #052)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** `Point3D` / `CameraIntrinsics` 위치 | **`scanner/types.rs` 로 이동** (common.rs 승격 보류) | 현재 유일한 소비자는 Scanner. VisionPort 설계 (TASK-081B) 시점에 재평가. YAGNI |
| **Q2** `ScannerPort` / `ImuPort` `: DeviceInfo` 흡수 | Full absorb (TASK-081A 동일 패턴). 3 메서드 제거, Stub 에 `impl DeviceInfo` 분리. `scanner_type()` / `capabilities()` 는 각 Port 고유 유지 | 3 시그니처 완전 동일. knowledge_base 패턴 #3 (N=3 수확) → 5 Port 전부 `: DeviceInfo` 통일 |
| **Q3** `sensor.rs` 처리 | **즉시 삭제** — `lib.rs` 에서 `pub mod sensor;` 제거. top-level `pub use scanner::{ScannerPort, StubScanner};` + `pub use imu::{ImuPort, StubImu};` 유지 | 호출처 중 `probe_device::sensor::` 직접 경로는 `probe-robot/src/lib.rs:51` 1곳. 해당 줄 top-level 전환으로 끝. 경과 기간 유지 가치 없음 |
| **Q4** test 모듈 분할 | 타입 소속 기준 slot-local 배치. `LaserScan2D / PointCloud3D / DepthImage / ScanData / StubScanner / MountingPosition` → `scanner/mod.rs`. `ImuCapability / ImuData / StubImu` → `imu/mod.rs`. `SensorHealth` 3 건 → `types.rs`. helper 는 slot-local 복제 허용 | BMS/Brake 선례. MountingPosition 은 현재 sensor mounting 실사용 기준 scanner 에 배치 |
| **Q5** 검증 기준 | workspace **1255 → 1255 (±0)**. clippy 0 warnings. 신규 테스트 0 (이동만) | 기존 test 이동만. supertrait 흡수 신규 테스트는 TASK-081A 에서 8건 추가 완료 |
| **Q6** 호출처 마이그레이션 | `core/probe-robot/src/lib.rs:51` 단 1줄 touch. top-level re-export 경로 유지 | 나머지 4 호출처 (reflector_detector / reflector / probe-localization / probe-perception / probe-robot::types) 는 `probe_device::X` top-level 경로 사용 → touch 0 |
| **Q7** 커밋 전략 | 단일 refactor 커밋 | TASK-081A 선례 답습. 이동만 + re-export 유지 → 중간 상태 빌드 깨짐 없음 |

**부가 결정**:
- `MountingPosition` 소속: Option A (`types.rs` 공통 유지, VisionPort 도 mounting 필요 예상)
- `types.rs` 이름 유지 + 내용 축소 (`SensorHealth` / `SensorStatus` / `MountingPosition` 3종만). `probe_device::SensorHealth` top-level re-export 경로 100% 보존

## 검증 기준

- `cargo test --workspace`: 1255 → 1255 (±신규 tests) passed / 0 failed
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings (Appendix C.8 regression-gate 유지)
- `cargo fmt --all -- --check`: clean
- ScannerPort + ImuPort `: DeviceInfo` supertrait bound 전환 확인
- `lib.rs` re-export 로 기존 호출처 (probe-robot / probe-runtime / probe-tests) touch 없음 목표

## 리스크

| 리스크 | 가능성 | 완화 |
|--------|--------|------|
| `types.rs` 공통/domain 경계 판단 실수 (예: `Point3D` 가 scanner 전용인지 vision 공용인지) | Medium | Phase A Essence Q1 에서 Human 결정. 경계 모호한 타입은 일단 `common.rs` 에 두고 VisionPort 설계 시점에 재평가 |
| 호출처 import 경로 대량 변경 (re-export 빠지면) | Medium | re-export 유지 필수. `lib.rs` `pub use` 로 기존 경로 호환성 보장, 신규 코드는 slot 경로 문서 권장 |
| TASK-034 test 모듈의 helper 가 scanner/imu 양쪽에서 공유되어 분할 어려움 | Low | 공용 helper 는 `common.rs` 또는 `tests/` 최상위로 이동 |

## Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| A | Scaffolding — Essence Q1~Q7 Human 승인 + task/milestone/state sync | **Done** |
| B | Code — sensor.rs 분리 + types.rs 재분류 + DeviceInfo supertrait 흡수 + re-export + workspace 검증 | **Done** |
| C | Docs & Sync — Done 마킹 + registry/milestone/state 동기화 | **Done** |

---

## 실제 산출물

### 파일 신규 (8)

| 파일 | 내용 |
|------|------|
| `core/probe-device/src/scanner/mod.rs` | scanner slot 모듈 진입점 + tests 45건 (ScanData / LaserScan2D / PointCloud3D / DepthImage / MountingPosition / StubScanner) |
| `core/probe-device/src/scanner/port.rs` | `trait ScannerPort: DeviceInfo` — `scanner_type() / latest_scan()` 2 메서드 (DeviceInfo 상속으로 3 메서드 제거) |
| `core/probe-device/src/scanner/stub.rs` | `StubScanner` + `impl DeviceInfo` + `impl ScannerPort` 분리 |
| `core/probe-device/src/scanner/types.rs` | scanner domain 타입 8종 (`ScannerType` / `LaserScan2D` / `SafetyFieldStatus` / `Point3D` / `PointCloud3D` / `CameraIntrinsics` / `DepthImage` / `ScanData`) |
| `core/probe-device/src/imu/mod.rs` | imu slot 모듈 진입점 + tests 18건 (ImuCapability / ImuData / StubImu, stub_imu_health_override 신규 1건 포함) |
| `core/probe-device/src/imu/port.rs` | `trait ImuPort: DeviceInfo` — `capabilities() / latest_reading()` 2 메서드 |
| `core/probe-device/src/imu/stub.rs` | `StubImu` + `impl DeviceInfo` + `impl ImuPort` 분리 |
| `core/probe-device/src/imu/types.rs` | imu domain 타입 2종 (`ImuCapability` + bitwise ops / `ImuData` + `validate_for_capabilities`) |

### 파일 수정 (3)

| 파일 | 변경 |
|------|------|
| `core/probe-device/src/types.rs` | 754 → 210 lines 축소. 공통 3종만 유지 (`SensorStatus` / `SensorHealth` / `MountingPosition`) + 3 SensorHealth tests. scanner/imu domain 타입 모두 각 slot 으로 이동 |
| `core/probe-device/src/lib.rs` | `pub mod sensor;` 제거 + `pub mod scanner;` + `pub mod imu;` 추가. top-level re-export 유지 (`probe_device::{ScannerPort, ImuPort, StubScanner, StubImu, ScannerType, LaserScan2D, ...}` 경로 보존) |
| `core/probe-robot/src/lib.rs` | `pub use probe_device::sensor::{...}` → `pub use probe_device::{...}` (top-level 경로) — 단 1줄 수정 |

### 파일 삭제 (1)

| 파일 | 사유 |
|------|------|
| `core/probe-device/src/sensor.rs` | 1252 lines — scanner/ + imu/ + types.rs 로 전량 이관 |

### 테스트 결과

- `cargo test -p probe-device --lib`: 262 → **263 passed** (+1 신규 `stub_imu_health_override` — 원래 sensor.rs 에 scanner 만 있던 test 를 imu 에도 대칭 추가)
- `cargo test --workspace`: 1255 → **1256 passed / 0 failed / 4 ignored** (+1)
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** (Appendix C.8 regression-gate at commit `55fa969` 유지). 초기 4건 doc_markdown (LiDAR / ToF backtick 누락) 해소
- `cargo fmt --all -- --check`: clean

### 핵심 설계 결정

1. **`Point3D` / `CameraIntrinsics` 배치**: `scanner/types.rs` 내부 유지. VisionPort 설계 (TASK-081B) 시점에 `crate::types` 승격 재평가.
2. **`MountingPosition` 배치**: 공통 `types.rs` 에 유지. scanner/imu 양쪽 및 추후 VisionPort 공용 대비.
3. **`DeviceInfo` 흡수 완성**: 5 Port 전부 (`BmsPort` / `ContactorPort` / `BrakePort` + `ScannerPort` + `ImuPort`) `: DeviceInfo` 통일. `scanner_type()` (Scanner 고유) / `capabilities()` (Imu / Bms / Contactor / Brake 각자 타입 파라미터 달라짐) 는 Port 고유 유지.
4. **호출처 touch 최소화**: top-level `lib.rs` re-export 유지 → 4 호출처 (reflector / probe-localization / probe-perception / probe-robot::types) 변경 없음. `probe-robot/src/lib.rs:51` 1줄만 수정.

### 후속 TASK 트리거

| 후속 | 트리거 | 상태 |
|------|--------|------|
| TASK-081B (VisionPort + IoMapPort) | 본 TASK Done 으로 slot 모듈 참조 패턴 확립. `Point3D` / `CameraIntrinsics` 공용화 재평가 시점 | Planned (TASK-081C 선행 만족) |
| TASK-081D (probe-device 크레이트 해체) | 본 TASK Done 으로 모든 slot 이 4-파일 모듈 구조 통일. "Cargo workspace 재편" 단일 축 작업으로 축소 | Planned (TASK-081C 선행 만족) |
| knowledge_base 인사이트 승격 후보 | "Slot 모듈 → 공통 types.rs 축소" 패턴 (이전 `sensor.rs` 처럼 single-file 에 여러 slot + 공통 타입 혼재했던 구조를 BMS/Contactor/Brake 선례 채택 이후 동일 형태로 수렴시킨 경로) | 선택 (보류) |
