# TASK-081B: VisionPort + IoMapPort 신규 정의

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081B |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 Layer 1 행동 포트 |
| 상위 TASK | TASK-081 (umbrella) |
| Phase 시리즈 | TASK-081A (Done) · **TASK-081B (본, Done)** · TASK-081C (Done) · TASK-081D (크레이트 해체, Planned) |
| 관련 ADR | ADR-006 §1.2 (Robot Port Architecture) · ADR-012 (2-Layer Device) · ADR-013 Amendment 2026-04-18 (slot 모듈 패턴) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done (2026-04-24 #053 — 단일 세션 Phase A → B → C)** |
| 시작일 | 2026-04-24 (#053) |
| 완료일 | 2026-04-24 (#053) |
| 의존 | TASK-081A (DeviceInfo supertrait 확정 ✅) · TASK-081C (slot 모듈 참조 패턴 확립 ✅) |

---

## 의도

MS-010 Phase 1 Layer 1 행동 포트 중 **시각 센서 (VisionPort)** 와 **I/O 매핑 (IoMapPort)** 2종을 ADR-006 §1.2 에 따라 신규 정의한다. TASK-081A 에서 확정된 `DeviceInfo` supertrait 를 상속한다.

## 범위

- `VisionPort` — RealSense / 스테레오 카메라 / RGB-D 카메라의 공통 계약. Layer 1 최소 (frame timestamp / intrinsics / latest frame handle). Layer 2 하드웨어 확장은 실로봇 시점
- `IoMapPort` — SoftPLC / EtherCAT / ModbusTCP IoMap 의 공통 계약. Relay 디바이스 (범퍼, 문열림, 램프) 일괄 폴링 인터페이스
- `crate::types` 공통 승격 — `Point3D` + `CameraIntrinsics` (TASK-081C Q1 승격 보류 조건 발동 — VisionPort 실제 소비자 확정)

## 본질 결정 (Human 승인, 2026-04-24 #053)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** VisionPort vs ScannerPort 경계 | **별도 Port 유지**. Scanner = 거리 측정 (LiDAR/ToF depth). Vision = RGB/Stereo 프레임. RGB-D 겸용 디바이스는 두 Port 동시 구현 | 도메인이 다름. Tier 1/2/3 경계 일치 |
| **Q2** VisionPort 프레임 타입 | `VisionFrame` enum 3 variant (`Rgb` / `RgbDepth` / `Stereo`) + `RgbFrame { width, height, format: PixelFormat, data, intrinsics, timestamp_ms }` + `PixelFormat::{Rgb8, Bgr8, Yuv420, Mono8, MonoIR}` | `ScanData` enum 선례 답습. Stereo 는 최소 (baseline + left/right) |
| **Q3** IoMapPort Layer 1 범위 | **최소 read-only 계약만** — `latest_map() -> &IoMap` + `DeviceInfo` + `IoMapCapability`. Write path 는 TASK-107/108/082 로 위임 | IoMap = container. 구체 signal mapping 은 driver 설정. Key = `String` (tag name 의미론적) |
| **Q4** Capability | VisionCapability (`RGB` / `DEPTH` / `INFRARED` / `STEREO` / `HW_TIMESTAMP`). IoMapCapability (`DIGITAL_IN/OUT` / `ANALOG_IN/OUT` / `ATOMIC_BLOCK_READ`) | ImuCapability / BmsCapability 선례 |
| **Q5** `Point3D` + `CameraIntrinsics` 승격 | 둘 다 `crate::types` 로 승격 | Human 명시. 장기 공용 (stereo 재구성 / PositionFeedback 3D 포함 대비) |
| **Q6** Stub | `StubVision` + `StubIoMap`. Scanner/Imu 선례. IoMap 에 `insert_signal(key, value)` | 테스트 용이성 |
| **Q7** 검증 기준 | workspace 1256 → 1256 + 25~35 tests, clippy 0, fmt clean, 호출처 touch 0. feat + docs 2 커밋 | TASK-089B / 081A 선례 |

### 추가 결정

- **IoMapPort 존재 근거**: 진단 + TASK-107 ProtectiveStopPort / TASK-108 IndicatorPort 의 가능한 driver
- **SafetyZonePort 리네임 논의**: **Closed 2026-04-25 #054** — `ProtectiveStopPort` 로 확정 (HC-2026-04-24-001 Closed, ADR-012 Amendment 2026-04-25)

## 검증 기준

- `cargo test --workspace`: 1256 → ~1280~1290 (+25~35 신규)
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings (Appendix C.8 regression-gate 유지)
- `cargo fmt --all -- --check`: clean
- VisionPort / IoMapPort `: DeviceInfo` supertrait bound 확인
- `lib.rs` top-level re-export 로 신규 Port 외부 노출

## Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| A | Scaffolding — Essence Q1~Q7 Human 승인 + task/registry/milestone/state sync | **Done** |
| B | Code — (B.1) Point3D+CameraIntrinsics 승격 + scanner import 전환, (B.2) vision/ 신규, (B.3) iomap/ 신규, (B.4) lib.rs + 검증 | **Done** |
| C | Docs & Sync — Done 마킹 + registry/milestone/state 동기화 | **Done** |

---

## 실제 산출물

### 파일 신규 (8)

| 파일 | 내용 |
|------|------|
| `core/probe-device/src/vision/mod.rs` | vision slot 모듈 진입점 + tests 25건 (PixelFormat / RgbFrame validation / VisionFrame timestamp+validate / VisionCapability bitops / StubVision lifecycle) |
| `core/probe-device/src/vision/port.rs` | `trait VisionPort: DeviceInfo` — `capabilities() / latest_frame()` 2 메서드 |
| `core/probe-device/src/vision/stub.rs` | `StubVision` + `impl DeviceInfo` + `impl VisionPort` + `set_frame` (debug-assert) / `try_set_frame` (fallible) |
| `core/probe-device/src/vision/types.rs` | `PixelFormat` (5 variants) / `RgbFrame` + validate / `StereoFrame` + baseline / `VisionFrame` (3 variants) + `validate`+`timestamp_ms` / `VisionCapability` (5 flags + bitops) |
| `core/probe-device/src/iomap/mod.rs` | iomap slot 모듈 진입점 + tests 29건 (IoSignalValue 접근자 / IoMap insert+get+validate / IoMapCapability bitops / StubIoMap lifecycle) |
| `core/probe-device/src/iomap/port.rs` | `trait IoMapPort: DeviceInfo` — `capabilities() / latest_map()` 2 메서드 |
| `core/probe-device/src/iomap/stub.rs` | `StubIoMap` + `impl DeviceInfo` + `impl IoMapPort` + `insert_signal` / `set_timestamp` / `try_set_map` |
| `core/probe-device/src/iomap/types.rs` | `IoSignalValue` (5 variants) + `as_bool` / `try_as_*` 접근자 / `IoMap` (HashMap + validate) / `IoMapCapability` (5 flags + bitops) |

### 파일 수정 (3)

| 파일 | 변경 |
|------|------|
| `core/probe-device/src/types.rs` | `Point3D` + `CameraIntrinsics` 승격 (TASK-081C Q1 YAGNI 해제 발동 — VisionPort 실제 소비자 확정). Scanner/Vision 공용 |
| `core/probe-device/src/scanner/types.rs` | 내부 `Point3D` + `CameraIntrinsics` 정의 제거 → `use crate::types::{Point3D, CameraIntrinsics}` |
| `core/probe-device/src/scanner/mod.rs` | top-level re-export 에서 `Point3D` / `CameraIntrinsics` 제거 + test 모듈 import 조정 |
| `core/probe-device/src/lib.rs` | `pub mod vision;` + `pub mod iomap;` 추가. top-level re-export 에 `VisionPort / StubVision / VisionFrame / RgbFrame / StereoFrame / PixelFormat / VisionCapability / IoMapPort / StubIoMap / IoMap / IoSignalValue / IoMapCapability` 12종 추가. `Point3D` + `CameraIntrinsics` 는 `types::` 로부터 유지 |
| `core/probe-device/src/error.rs` | `ValidationError` 에 `VisionBufferLengthMismatch` + `StereoBaselineInvalid` + `IoMapEmptySignalKey` 3 variants 신규 |

### 테스트 결과

- `cargo test -p probe-device --lib`: 263 → **317 passed** (+54 — vision 25 + iomap 29)
- `cargo test --workspace`: 1256 → **1310 passed / 0 failed / 6 ignored** (+54)
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** (Appendix C.8 regression-gate at commit `55fa969` 유지). 초기 31건 에러 해소 (doc_markdown `RealSense`/`Kinect`/`OpenCV`/`RGBD` 등 backtick 누락 + `IoMap`/`EtherCAT`/`Modbus` 구문 내 backtick 누락, redundant_closure `|k| k.is_empty()` → `String::is_empty`)
- `cargo fmt --all -- --check`: clean (`cargo fmt --all` 1회 자동 정렬 후)

### 핵심 설계 결정

1. **VisionPort vs ScannerPort 경계**: 도메인 분리 유지. Scanner = 거리 측정 (LiDAR/ToF depth, SLAM/obstacle). Vision = RGB/Stereo 프레임 (인식/visual servoing). RGB-D 겸용 디바이스는 두 Port 동시 구현
2. **VisionFrame enum 3-variant**: `Rgb(RgbFrame)` / `RgbDepth { rgb, depth }` / `Stereo(StereoFrame)`. `RgbDepth` 는 Scanner 의 `DepthImage` 를 재사용 (타입 일관성)
3. **IoMapPort 최소 read-only 계약**: `latest_map() -> &IoMap` + `DeviceInfo` + `IoMapCapability`. Write path 는 TASK-107/108/082 로 위임
4. **`IoSignalKey` = `String`**: tag name 의미론적 접근. u32 address 는 driver 내부 매핑 테이블로만
5. **`Point3D` + `CameraIntrinsics` 공용 승격**: TASK-081C Q1 YAGNI 해제 조건 발동 — VisionPort 실제 소비자 확정. 이후 `PositionFeedbackPort` (TASK-108) / stereo 재구성 결과도 자연스럽게 공용
6. **`VisionFrame::timestamp_ms` 선택**: `RgbDepth` → RGB timestamp 우선 (driver 가 depth 정렬 책임), `Stereo` → left-eye timestamp

### 후속 TASK 트리거

| 후속 | 트리거 | 상태 |
|------|--------|------|
| TASK-082 (SensorUpdateTask + DeviceManager) | IoMapPort fieldbus cycle 의 write path 도입 | Planned (의존 충족) |
| TASK-107 (ProtectiveStopPort + PowerStatePort) | IoMapPort 를 가능한 driver 로 의존 가능 (bumper 등) | Planned (의존 충족). 리네임 완료 2026-04-25 #054 (HC-2026-04-24-001 Closed) |
| TASK-108 (IndicatorPort + IdentificationPort + PositionFeedbackPort) | IoMapPort 를 가능한 driver 로 의존 가능 (lamp 출력, encoder 읽기) | Planned (의존 충족) |
| TASK-081D (probe-device 크레이트 해체) | 6 slot 모듈 (bms/contactor/brake/scanner/imu/vision/iomap) 모두 4-파일 구조 통일 완성 | Planned (선행 충족) |
