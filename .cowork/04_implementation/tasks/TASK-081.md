# TASK-081: DeviceInfo 공통 trait + Connectable lifecycle + VisionPort + IoMapPort (umbrella)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081 |
| 관련 Milestone | MS-010 |
| 담당 | Forge |
| 상태 | Done (#053) — §D Cancelled (#055) |

---

## 스텝

| 스텝 | 제목 | 상태 |
|---|---|---|
| §A | DeviceInfo supertrait 흡수 (BmsPort / ContactorPort / BrakePort 3종 통합) | Done (#051) |
| §B | VisionPort + IoMapPort 신규 정의 | Done (#053) |
| §C | Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈 | Done (#052) |
| §D | probe-device 크레이트 해체 (Cancelled) | Cancelled (#055) |

---

## §A — DeviceInfo supertrait 흡수 (BmsPort / ContactorPort / BrakePort 3종 통합) (옛 번호 `TASK-081A`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081 §A |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 Layer 1 행동 포트 |
| 상위 TASK | TASK-081 (umbrella: DeviceInfo + Connectable + VisionPort + IoMapPort) |
| Phase 시리즈 | TASK-081 §A (본) · TASK-081 §B (VisionPort + IoMapPort) · TASK-081 §D (probe-device 크레이트 해체) |
| 관련 ADR | ADR-006 (Robot Port Architecture) · ADR-012 (2-Layer Device) · ADR-013 Amendment 2026-04-18 (slot 모듈 패턴) |
| 관련 Intent | INT-003 (Robot Control & Simulation) |
| 담당 | Forge (Backend) |
| 상태 | **Done (2026-04-24 #051 — 단일 세션 Phase A → B → C)** |
| 시작일 | 2026-04-24 (#051) |
| 완료일 | 2026-04-24 (#051) |
| 의존 | TASK-101 (`BmsPort`) · TASK-102 (`ContactorPort`) · TASK-089 §B (`BrakePort`) 3종 전부 Done |
| 후속 차단자 해제 | 본 TASK Done 시 TASK-082 / TASK-084 / TASK-086 / TASK-087 / TASK-103 §S / TASK-107 / TASK-108 선행 조건 (DeviceInfo 공통 trait) 충족 |

---

### 의도

세션 #050 (2026-04-24, TASK-089 §B) 완료로 MS-010 Phase 1 Layer 1 Port 3종 (`BmsPort` / `ContactorPort` / `BrakePort`) 선례가 모두 확보되었다. 이제 **ADR-013 Amendment 2026-04-18 의 "슬롯 일괄 해체" 중 trait 계층 통합 부분**을 먼저 실행한다.

현재 3 Port 는 각자 독립적으로 다음 3 메서드를 노출한다:

| Port | `device_id()` | `update_rate_hz()` | `health()` |
|------|---------------|--------------------|-----------| 
| `BmsPort` | `-> &str` | `-> f64` | `-> SensorHealth` |
| `ContactorPort` | `-> &str` | `-> f64` | `-> SensorHealth` |
| `BrakePort` | `-> &str` | `-> f64` | `-> SensorHealth` |

시그니처가 **완전히 동일**하다. `DeviceInfo` supertrait 로 추출하면:

- **장점**: (1) 미래 신규 device Port (VisionPort, IoMapPort, ProtectiveStopPort 등) 에서 공통 계약 재사용, (2) `DeviceManager` / `SensorUpdateTask` (TASK-082) 에서 `&dyn DeviceInfo` 로 일괄 health check 가능, (3) 문서화 중복 제거
- **위험**: (1) trait object 다형성 깨짐 가능성 — `dyn BmsPort` 가 여전히 `dyn DeviceInfo` 로 up-cast 가능한지 확인 필요, (2) 호출처 (safety_thread, probe-runtime, probe-tests) 가 각 Port 의 3 메서드를 직접 호출하는 부분이 supertrait 메서드로 해석되는지

---

### 본질 결정 (Human 승인, 2026-04-24 #051)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** TASK 범위 축 분리 | TASK-081 umbrella 유지, 본 TASK 는 **TASK-081 §A (supertrait 흡수만)** 로 좁힘. VisionPort/IoMapPort 는 TASK-081 §B, 크레이트 해체는 TASK-081 §D 로 분리 | supertrait 흡수와 신규 Port 설계는 위험/검증 범위가 다름. Phase-series 규약 (TASK-123 §A–H, TASK-089 §B 선례) 일관성 |
| **Q2** 크레이트 해체 시점 | **후속 TASK-081 §D 로 미룸**. 현 `probe-device::{bms,contactor,brake}` 모듈 구조 유지 | (a) `SensorHealth` / `MountingPosition` / `ValidationError` 공통 타입이 `probe-device` 에 공유, (b) supertrait 흡수 선행 필요, (c) 해체는 별 TASK (TASK-081 §D 또는 MS-010 Phase 3 조립 시점) |
| **Q3** `DeviceInfo` 시그니처 | `pub trait DeviceInfo: Send + Sync { fn device_id(&self) -> &str; fn update_rate_hz(&self) -> f64; fn health(&self) -> SensorHealth; }` — **최소 공통만**. `capabilities()` 는 각 Port 에 유지 (타입 파라미터 다름) | associated type 도입은 trait object 사용을 복잡하게 만듦. `capabilities()` 는 각 도메인별 bitflags 이므로 공통 추출 부적합 |
| **Q4** ADR-012 Layer 1 과의 관계 | `DeviceInfo` 는 **별개 개념**. ADR-012 Layer 1 = "도메인 행동 계약 (안전/전원/식별/표시/피드백)" · `DeviceInfo` = "디바이스 공통 메타 (id/rate/health)". 직교 축 | ADR-012 재해석 대신 ADR Amendment 로 별도 개념 추가. 향후 `ProtectiveStopPort: DeviceInfo`, `PowerStatePort: DeviceInfo` 등 Layer 1 행동 포트도 자연스럽게 `DeviceInfo` 상속 가능 |
| **Q5** `Connectable` lifecycle 포함 여부 | **TASK-082 로 위임**. 본 TASK 범위 밖 | 3 기존 Port 는 Stub 기반이라 현재 connect 의미 불명확. 실 디바이스 매핑 시점 (TASK-082 DeviceManager) 에 정의 자연스러움 |
| **Q6** `VisionPort` / `IoMapPort` 신규 정의 | **TASK-081 §B 로 분리**. 본 TASK 범위 밖 | Scope 1 TASK 로 좁혀 supertrait 흡수 회귀 위험 최소화 |
| **Q7** 검증 기준 | workspace 1247 → ~1252~1257 (+5~10 tests). clippy 0 warnings (Appendix C.8 regression-gate at `55fa969` 유지). fmt clean. 호출처 (safety_thread / runtime / probe-tests) 컴파일 통과 + 기존 테스트 회귀 0 | supertrait 흡수는 trait 메서드 이동만, 시맨틱 변화 없음. 신규 테스트는 trait object 다형성 + 3 Stub 의 `DeviceInfo` 호환성 검증 위주 |

---

### 산출물 계획

#### 파일 구조

```
core/probe-device/src/
├── lib.rs                 # + pub use device_info::DeviceInfo;
├── device_info.rs         # (신규) DeviceInfo trait + unit tests
├── bms/
│   └── port.rs            # (수정) trait BmsPort: DeviceInfo { ... } — 3 메서드 제거
├── contactor/
│   └── port.rs            # (수정) trait ContactorPort: DeviceInfo { ... } — 3 메서드 제거
└── brake/
    └── port.rs            # (수정) trait BrakePort: DeviceInfo { ... } — 3 메서드 제거
```

Stub 파일 (`bms/stub.rs`, `contactor/stub.rs`, `brake/stub.rs`) 은 `impl DeviceInfo for Stub*` 블록을 **별도로** 추가하거나 기존 `impl *Port for Stub*` 안의 3 메서드를 이동. Rust trait 상속 규칙상 supertrait 의 메서드 구현은 별도 `impl` 블록 필요.

#### `DeviceInfo` trait 초안

```rust
// core/probe-device/src/device_info.rs

use crate::types::SensorHealth;

/// Common metadata trait shared by all device-category Port traits.
///
/// Implementations expose identity, nominal update rate, and sensor-level
/// health to higher-level infrastructure (`DeviceManager`,
/// `SensorUpdateTask`) without requiring knowledge of the specific Port
/// category (BMS, Contactor, Brake, ...).
///
/// # Design
///
/// This trait intentionally carries only identity/metadata — domain
/// capabilities (`BmsCapability`, `ContactorCapability`, ...) stay on the
/// category-specific Port because their types differ and have no common
/// supertype.
///
/// See ADR-006 (Robot Port Architecture), ADR-012 (2-Layer Device),
/// ADR-013 Amendment 2026-04-18.
pub trait DeviceInfo: Send + Sync {
    /// Unique device identifier (e.g., `"bms_main"`, `"contactor_bank_main"`).
    fn device_id(&self) -> &str;

    /// Nominal telemetry update rate in Hz.
    fn update_rate_hz(&self) -> f64;

    /// Current health/freshness status (sensor-level — distinct from
    /// domain-level protection flags reported inside telemetry frames).
    fn health(&self) -> SensorHealth;
}
```

#### 호출처 영향 (예상)

1. `core/probe-robot/src/safety_thread.rs` — `SafetyInputs` 가 `BatteryStatus` / `ContactorBankStatus` 스냅샷만 보관 → **BmsPort/ContactorPort 를 직접 dispatch 하지 않음** → 영향 0
2. `core/probe-runtime/src/*.rs` — 유사하게 snapshot 경유 → 영향 0
3. `core/probe-tests/src/safety_bms_integration.rs` — `SafetyTestRig` 내부가 Stub* 를 `BmsPort`/`ContactorPort` 로 dispatch → supertrait 메서드 호출은 **자동으로 dispatch** (Rust supertrait 규칙)
4. **실제 touch 범위는 3 Port 정의 파일 + 3 Stub 구현 파일 + 신규 `device_info.rs` 1 파일** 추정

#### 테스트 계획

- `device_info.rs` 내부 단위 테스트 (신규):
  - `device_info_is_object_safe` — `dyn DeviceInfo` trait object 생성 가능성 검증
  - `device_info_upcast_from_bms_port` — `&dyn BmsPort` 를 `&dyn DeviceInfo` 로 up-cast (trait_upcasting feature 없이도 수동 메서드 재-exposure 로 검증)
  - `stub_bms_implements_device_info`
  - `stub_contactor_implements_device_info`
  - `stub_brake_implements_device_info`
  - `device_info_fields_match_port_methods` — 기존 Port 의 3 메서드와 DeviceInfo 경유 호출 결과 일치 검증

예상 테스트 추가: **5~8**. workspace 1247 → ~1252~1255.

주의: **Rust 의 trait upcasting 은 Rust 2024 edition 에서 안정화** (`trait_upcasting` feature). 현재 Cargo.toml edition 확인 필요. edition 2021 이면 명시적 up-cast 함수 (`fn as_device_info(&self) -> &dyn DeviceInfo`) 가 필요할 수 있음 — Phase B 에서 결정.

---

### Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| **A** | Scaffolding — task_registry TASK-081 §A/B/D 행 + tasks/TASK-081.md + 스켈레톤 TASK-081.md / TASK-081.md + MS-010 milestone 표 + project_state / my_state / 세션 로그 | **Done** |
| **B** | Code — `core/probe-device/src/device_info.rs` 신규 + `bms/port.rs` / `contactor/port.rs` / `brake/port.rs` 수정 + 각 Stub impl `DeviceInfo` + 단위 테스트 8 + workspace 회귀 0 검증 | **Done** |
| **C** | Docs & Sync — TASK-081 §A Done 마킹 + task_registry / MS-010 / project_state / my_state / 세션 로그 종료 + (선택) knowledge_base 인사이트 승격 | **Done** |

---

### 리스크

| 리스크 | 가능성 | 완화 |
|--------|--------|------|
| Rust trait upcasting (edition/feature flag) 이슈 | Medium | Phase B 시작 시 `Cargo.toml` edition 확인. 필요 시 수동 `fn as_device_info(&self) -> &dyn DeviceInfo` 메서드 추가로 우회 |
| Stub 구현의 `impl` 분리 시 기존 assertion 경로 파괴 | Low | Rust compiler 가 trait method resolution 통해 자동 dispatch — 기존 호출처가 `port.device_id()` 형태면 무변경 |
| 호출처 예상 외 touch 범위 확대 | Low | Phase B 1차 시도 후 workspace compile 실패 수 확인, 예상 범위 초과 시 Human 확인 |

---

### 실제 산출물

#### 파일 신규

| 파일 | 내용 |
|------|------|
| `core/probe-device/src/device_info.rs` | `DeviceInfo` trait (3 메서드) + 8 단위 테스트 (object safety / 각 Stub 호환성 / trait upcasting / 이종 컬렉션 / 건강상태 override) |

#### 파일 수정

| 파일 | 변경 |
|------|------|
| `core/probe-device/src/lib.rs` | `pub mod device_info;` + `pub use device_info::DeviceInfo;` |
| `core/probe-device/src/bms/port.rs` | `trait BmsPort: Send + Sync` → `trait BmsPort: DeviceInfo`. `device_id / update_rate_hz / health` 3 메서드 제거. import 변경 (SensorHealth → DeviceInfo) |
| `core/probe-device/src/bms/stub.rs` | `impl DeviceInfo for StubBms` 블록 신설 (3 메서드) + `impl BmsPort for StubBms` 에서 3 메서드 제거. import 추가 |
| `core/probe-device/src/contactor/port.rs` | 동일 패턴 — supertrait 전환 + 3 메서드 제거 |
| `core/probe-device/src/contactor/stub.rs` | `impl DeviceInfo for StubContactorBank` 블록 신설 + `impl ContactorPort` 블록 축소 |
| `core/probe-device/src/contactor/mod.rs` | test 모듈에 `use crate::device_info::DeviceInfo;` + MinimalPort test fixture 에 `impl DeviceInfo for MinimalPort` 분리 |
| `core/probe-device/src/brake/port.rs` | 동일 패턴 |
| `core/probe-device/src/brake/stub.rs` | `StubBrake` / `StubBrakeNone` 둘 다 `impl DeviceInfo` 분리 |
| `core/probe-device/src/brake/mod.rs` | test 모듈에 DeviceInfo import |
| `core/probe-device/src/bms/mod.rs` | test 모듈에 DeviceInfo import |

#### 테스트 결과

- `cargo test -p probe-device --lib`: 254 → **262 passed** (+8 신규 in `device_info::tests`)
- `cargo test --workspace`: 1247 → **1255 passed / 0 failed / 2 ignored** (+8)
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** (Appendix C.8 regression-gate at `55fa969` 유지)
- `cargo fmt --all -- --check`: clean

#### 핵심 설계 결정 확정

1. **`DeviceInfo: Send + Sync`** — 기존 `BmsPort: Send + Sync` 의 `Send + Sync` 는 supertrait `DeviceInfo` 로 이동 (trait 상속으로 자동 전파)
2. **`impl` 블록 분리** — Rust trait 상속 규칙: supertrait 메서드는 `impl SuperTrait for X` 블록에, subtrait 전용 메서드는 `impl SubTrait for X` 블록에 분리 (같은 블록에 섞을 수 없음)
3. **Trait upcasting (edition 2024)** — `Box<dyn BmsPort>` → `&dyn DeviceInfo` 자동 up-cast. 별도 `as_device_info()` 어댑터 메서드 불필요
4. **호출처 영향 0** — safety_thread / runtime / probe-tests 는 `BatteryStatus` / `ContactorBankStatus` snapshot 경유라서 Port 직접 dispatch 안 함. 추가 touch 없음

#### 후속 TASK 트리거 (이미 등록됨)

| ID | 상태 | 비고 |
|----|------|------|
| TASK-081 §B | Planned | VisionPort + IoMapPort 신설. `DeviceInfo` supertrait 상속 패턴 재사용 |
| TASK-081 §C | Planned (2026-04-24 #051 신규) | Scanner + IMU slot 모듈 분리 + ScannerPort/ImuPort `: DeviceInfo` 흡수 (TASK-081 §A 미완료 2 Port 포함) |
| TASK-081 §D | Planned | probe-device 크레이트 해체 (ADR-013 Amendment 2026-04-18). MS-010 Phase 3 목표 |
| TASK-082 | Planned | `Connectable` lifecycle + `DeviceManager`. `&dyn DeviceInfo` 기반 health aggregator 시점 |
| TASK-107 / TASK-108 | Planned | Layer 1 행동 포트 (ADR-012) 도 `DeviceInfo` 상속 가능 — 자연스럽게 확장 |

---

## §B — VisionPort + IoMapPort 신규 정의 (옛 번호 `TASK-081B`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081 §B |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 Layer 1 행동 포트 |
| 상위 TASK | TASK-081 (umbrella) |
| Phase 시리즈 | TASK-081 §A (Done) · **TASK-081 §B (본, Done)** · TASK-081 §C (Done) · TASK-081 §D (크레이트 해체, Planned) |
| 관련 ADR | ADR-006 §1.2 (Robot Port Architecture) · ADR-012 (2-Layer Device) · ADR-013 Amendment 2026-04-18 (slot 모듈 패턴) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done (2026-04-24 #053 — 단일 세션 Phase A → B → C)** |
| 시작일 | 2026-04-24 (#053) |
| 완료일 | 2026-04-24 (#053) |
| 의존 | TASK-081 §A (DeviceInfo supertrait 확정 ✅) · TASK-081 §C (slot 모듈 참조 패턴 확립 ✅) |

---

### 의도

MS-010 Phase 1 Layer 1 행동 포트 중 **시각 센서 (VisionPort)** 와 **I/O 매핑 (IoMapPort)** 2종을 ADR-006 §1.2 에 따라 신규 정의한다. TASK-081 §A 에서 확정된 `DeviceInfo` supertrait 를 상속한다.

### 범위

- `VisionPort` — RealSense / 스테레오 카메라 / RGB-D 카메라의 공통 계약. Layer 1 최소 (frame timestamp / intrinsics / latest frame handle). Layer 2 하드웨어 확장은 실로봇 시점
- `IoMapPort` — SoftPLC / EtherCAT / ModbusTCP IoMap 의 공통 계약. Relay 디바이스 (범퍼, 문열림, 램프) 일괄 폴링 인터페이스
- `crate::types` 공통 승격 — `Point3D` + `CameraIntrinsics` (TASK-081 §C Q1 승격 보류 조건 발동 — VisionPort 실제 소비자 확정)

### 본질 결정 (Human 승인, 2026-04-24 #053)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** VisionPort vs ScannerPort 경계 | **별도 Port 유지**. Scanner = 거리 측정 (LiDAR/ToF depth). Vision = RGB/Stereo 프레임. RGB-D 겸용 디바이스는 두 Port 동시 구현 | 도메인이 다름. Tier 1/2/3 경계 일치 |
| **Q2** VisionPort 프레임 타입 | `VisionFrame` enum 3 variant (`Rgb` / `RgbDepth` / `Stereo`) + `RgbFrame { width, height, format: PixelFormat, data, intrinsics, timestamp_ms }` + `PixelFormat::{Rgb8, Bgr8, Yuv420, Mono8, MonoIR}` | `ScanData` enum 선례 답습. Stereo 는 최소 (baseline + left/right) |
| **Q3** IoMapPort Layer 1 범위 | **최소 read-only 계약만** — `latest_map() -> &IoMap` + `DeviceInfo` + `IoMapCapability`. Write path 는 TASK-107/108/082 로 위임 | IoMap = container. 구체 signal mapping 은 driver 설정. Key = `String` (tag name 의미론적) |
| **Q4** Capability | VisionCapability (`RGB` / `DEPTH` / `INFRARED` / `STEREO` / `HW_TIMESTAMP`). IoMapCapability (`DIGITAL_IN/OUT` / `ANALOG_IN/OUT` / `ATOMIC_BLOCK_READ`) | ImuCapability / BmsCapability 선례 |
| **Q5** `Point3D` + `CameraIntrinsics` 승격 | 둘 다 `crate::types` 로 승격 | Human 명시. 장기 공용 (stereo 재구성 / PositionFeedback 3D 포함 대비) |
| **Q6** Stub | `StubVision` + `StubIoMap`. Scanner/Imu 선례. IoMap 에 `insert_signal(key, value)` | 테스트 용이성 |
| **Q7** 검증 기준 | workspace 1256 → 1256 + 25~35 tests, clippy 0, fmt clean, 호출처 touch 0. feat + docs 2 커밋 | TASK-089 §B / 081A 선례 |

#### 추가 결정

- **IoMapPort 존재 근거**: 진단 + TASK-107 ProtectiveStopPort / TASK-108 IndicatorPort 의 가능한 driver
- **SafetyZonePort 리네임 논의**: **Closed 2026-04-25 #054** — `ProtectiveStopPort` 로 확정 (HC-2026-04-24-001 Closed, ADR-012 Amendment 2026-04-25)

### 검증 기준

- `cargo test --workspace`: 1256 → ~1280~1290 (+25~35 신규)
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings (Appendix C.8 regression-gate 유지)
- `cargo fmt --all -- --check`: clean
- VisionPort / IoMapPort `: DeviceInfo` supertrait bound 확인
- `lib.rs` top-level re-export 로 신규 Port 외부 노출

### Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| A | Scaffolding — Essence Q1~Q7 Human 승인 + task/registry/milestone/state sync | **Done** |
| B | Code — (B.1) Point3D+CameraIntrinsics 승격 + scanner import 전환, (B.2) vision/ 신규, (B.3) iomap/ 신규, (B.4) lib.rs + 검증 | **Done** |
| C | Docs & Sync — Done 마킹 + registry/milestone/state 동기화 | **Done** |

---

### 실제 산출물

#### 파일 신규 (8)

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

#### 파일 수정 (3)

| 파일 | 변경 |
|------|------|
| `core/probe-device/src/types.rs` | `Point3D` + `CameraIntrinsics` 승격 (TASK-081 §C Q1 YAGNI 해제 발동 — VisionPort 실제 소비자 확정). Scanner/Vision 공용 |
| `core/probe-device/src/scanner/types.rs` | 내부 `Point3D` + `CameraIntrinsics` 정의 제거 → `use crate::types::{Point3D, CameraIntrinsics}` |
| `core/probe-device/src/scanner/mod.rs` | top-level re-export 에서 `Point3D` / `CameraIntrinsics` 제거 + test 모듈 import 조정 |
| `core/probe-device/src/lib.rs` | `pub mod vision;` + `pub mod iomap;` 추가. top-level re-export 에 `VisionPort / StubVision / VisionFrame / RgbFrame / StereoFrame / PixelFormat / VisionCapability / IoMapPort / StubIoMap / IoMap / IoSignalValue / IoMapCapability` 12종 추가. `Point3D` + `CameraIntrinsics` 는 `types::` 로부터 유지 |
| `core/probe-device/src/error.rs` | `ValidationError` 에 `VisionBufferLengthMismatch` + `StereoBaselineInvalid` + `IoMapEmptySignalKey` 3 variants 신규 |

#### 테스트 결과

- `cargo test -p probe-device --lib`: 263 → **317 passed** (+54 — vision 25 + iomap 29)
- `cargo test --workspace`: 1256 → **1310 passed / 0 failed / 6 ignored** (+54)
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** (Appendix C.8 regression-gate at commit `55fa969` 유지). 초기 31건 에러 해소 (doc_markdown `RealSense`/`Kinect`/`OpenCV`/`RGBD` 등 backtick 누락 + `IoMap`/`EtherCAT`/`Modbus` 구문 내 backtick 누락, redundant_closure `|k| k.is_empty()` → `String::is_empty`)
- `cargo fmt --all -- --check`: clean (`cargo fmt --all` 1회 자동 정렬 후)

#### 핵심 설계 결정

1. **VisionPort vs ScannerPort 경계**: 도메인 분리 유지. Scanner = 거리 측정 (LiDAR/ToF depth, SLAM/obstacle). Vision = RGB/Stereo 프레임 (인식/visual servoing). RGB-D 겸용 디바이스는 두 Port 동시 구현
2. **VisionFrame enum 3-variant**: `Rgb(RgbFrame)` / `RgbDepth { rgb, depth }` / `Stereo(StereoFrame)`. `RgbDepth` 는 Scanner 의 `DepthImage` 를 재사용 (타입 일관성)
3. **IoMapPort 최소 read-only 계약**: `latest_map() -> &IoMap` + `DeviceInfo` + `IoMapCapability`. Write path 는 TASK-107/108/082 로 위임
4. **`IoSignalKey` = `String`**: tag name 의미론적 접근. u32 address 는 driver 내부 매핑 테이블로만
5. **`Point3D` + `CameraIntrinsics` 공용 승격**: TASK-081 §C Q1 YAGNI 해제 조건 발동 — VisionPort 실제 소비자 확정. 이후 `PositionFeedbackPort` (TASK-108) / stereo 재구성 결과도 자연스럽게 공용
6. **`VisionFrame::timestamp_ms` 선택**: `RgbDepth` → RGB timestamp 우선 (driver 가 depth 정렬 책임), `Stereo` → left-eye timestamp

#### 후속 TASK 트리거

| 후속 | 트리거 | 상태 |
|------|--------|------|
| TASK-082 (SensorUpdateTask + DeviceManager) | IoMapPort fieldbus cycle 의 write path 도입 | Planned (의존 충족) |
| TASK-107 (ProtectiveStopPort + PowerStatePort) | IoMapPort 를 가능한 driver 로 의존 가능 (bumper 등) | Planned (의존 충족). 리네임 완료 2026-04-25 #054 (HC-2026-04-24-001 Closed) |
| TASK-108 (IndicatorPort + IdentificationPort + PositionFeedbackPort) | IoMapPort 를 가능한 driver 로 의존 가능 (lamp 출력, encoder 읽기) | Planned (의존 충족) |
| TASK-081 §D (probe-device 크레이트 해체) | 6 slot 모듈 (bms/contactor/brake/scanner/imu/vision/iomap) 모두 4-파일 구조 통일 완성 | Planned (선행 충족) |

---

## §C — Scanner + IMU slot 모듈 분리 + 공통 types.rs 정돈 (옛 번호 `TASK-081C`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081 §C |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 Layer 1 |
| 상위 TASK | TASK-081 (umbrella) |
| Phase 시리즈 | TASK-081 §A (Done) · TASK-081 §B (Planned) · **TASK-081 §C (본, Done)** · TASK-081 §D (크레이트 해체, Planned) |
| 관련 ADR | ADR-006 §1.2 · ADR-013 Amendment 2026-04-18 (slot 모듈 패턴) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done (2026-04-24 #052 — 단일 세션 Phase A → B → C)** |
| 시작일 | 2026-04-24 (#052) |
| 완료일 | 2026-04-24 (#052) |
| 의존 | TASK-081 §A (DeviceInfo supertrait 확정 ✅) · TASK-034 (Scanner/IMU 산출물 존재 ✅) |
| 후속 차단자 해제 | TASK-081 §B (VisionPort 신규 slot 모듈 참조 패턴 확보 ✅) / TASK-081 §D (모듈 → 크레이트 해체 단순화 ✅) 전제 충족 |

---

### 의도

MS-010 Phase 1 에서 BMS / Contactor / Brake 가 모두 `probe-device::{slot}/{mod,types,port,stub}.rs` 4-파일 slot 모듈 구조로 일관화된 반면, TASK-034 (2026-04-09 #019) 에서 도입된 `sensor.rs` 는 **single-file 에 ScannerPort + ImuPort 2 slot 이 혼재**한 상태로 남아있다. `types.rs` 도 공통 타입 (`SensorHealth` / `MountingPosition`) 과 scanner/imu domain 타입 (`LaserScan2D` / `PointCloud3D` / `DepthImage` / `ImuData` 등) 이 섞여 있다.

#### 이 TASK 가 필요한 이유

1. **일관성** — BMS/Contactor/Brake slot 모듈 패턴 (ADR-013 Amendment 2026-04-18 명문화) 이 5개 slot (Scanner/IMU/BMS/Contactor/Brake) 중 3개에만 적용된 비대칭 해소
2. **TASK-081 §B 선행** — VisionPort/IoMapPort 를 `vision/` / `iomap/` slot 모듈로 만들 때 `scanner/` / `imu/` 선례가 있어야 패턴 확립
3. **TASK-081 §D 단순화** — 크레이트 해체 시 "모듈 분리 + 크레이트 분리" 2 작업을 한 TASK 에 묶으면 위험 집중. 모듈 분리를 먼저 끝내두면 TASK-081 §D 는 "Cargo workspace 재편" 단일 축 작업으로 축소
4. **DeviceInfo supertrait 흡수 완성** — TASK-081 §A 는 BMS/Contactor/Brake 3종만 대상이었음. `ScannerPort` + `ImuPort` 도 동일 supertrait 로 흡수하여 5 Port 전부 `: DeviceInfo` 로 통일

### 범위

#### 파일 구조 (목표)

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

#### 핵심 작업

1. **sensor.rs → scanner/ + imu/ 분리** — TASK-034 산출물 이식. trait / Stub / test 전체
2. **types.rs 재분류** — 공통 타입 (`SensorHealth` / `SensorStatus` / `MountingPosition`) 만 유지, scanner/imu domain 타입은 각 `{slot}/types.rs` 로 이동
3. **ScannerPort + ImuPort `: DeviceInfo` supertrait 흡수** — `device_id()` / `update_rate_hz()` / `health()` 제거, `impl DeviceInfo for StubScanner/StubImu` 블록 분리 (TASK-081 §A 선례 답습)
4. **re-export 호환성** — `lib.rs` 에서 `pub use scanner::{LaserScan2D, PointCloud3D, ...}` 유지하여 기존 호출처 import 경로 보존 (점진 마이그레이션). 신규 코드는 slot 경로 사용 권장
5. **`Point3D` / `CameraIntrinsics` 위치 결정** — scanner + vision 공용 가능성 있음. Human Essence Q 에서 결정 (현재 안: `scanner/types.rs` 내부 → VisionPort 설계 시점에 `common.rs` 승격 재평가)

### 본질 결정 (Human 승인, 2026-04-24 #052)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** `Point3D` / `CameraIntrinsics` 위치 | **`scanner/types.rs` 로 이동** (common.rs 승격 보류) | 현재 유일한 소비자는 Scanner. VisionPort 설계 (TASK-081 §B) 시점에 재평가. YAGNI |
| **Q2** `ScannerPort` / `ImuPort` `: DeviceInfo` 흡수 | Full absorb (TASK-081 §A 동일 패턴). 3 메서드 제거, Stub 에 `impl DeviceInfo` 분리. `scanner_type()` / `capabilities()` 는 각 Port 고유 유지 | 3 시그니처 완전 동일. knowledge_base 패턴 #3 (N=3 수확) → 5 Port 전부 `: DeviceInfo` 통일 |
| **Q3** `sensor.rs` 처리 | **즉시 삭제** — `lib.rs` 에서 `pub mod sensor;` 제거. top-level `pub use scanner::{ScannerPort, StubScanner};` + `pub use imu::{ImuPort, StubImu};` 유지 | 호출처 중 `probe_device::sensor::` 직접 경로는 `probe-robot/src/lib.rs:51` 1곳. 해당 줄 top-level 전환으로 끝. 경과 기간 유지 가치 없음 |
| **Q4** test 모듈 분할 | 타입 소속 기준 slot-local 배치. `LaserScan2D / PointCloud3D / DepthImage / ScanData / StubScanner / MountingPosition` → `scanner/mod.rs`. `ImuCapability / ImuData / StubImu` → `imu/mod.rs`. `SensorHealth` 3 건 → `types.rs`. helper 는 slot-local 복제 허용 | BMS/Brake 선례. MountingPosition 은 현재 sensor mounting 실사용 기준 scanner 에 배치 |
| **Q5** 검증 기준 | workspace **1255 → 1255 (±0)**. clippy 0 warnings. 신규 테스트 0 (이동만) | 기존 test 이동만. supertrait 흡수 신규 테스트는 TASK-081 §A 에서 8건 추가 완료 |
| **Q6** 호출처 마이그레이션 | `core/probe-robot/src/lib.rs:51` 단 1줄 touch. top-level re-export 경로 유지 | 나머지 4 호출처 (reflector_detector / reflector / probe-localization / probe-perception / probe-robot::types) 는 `probe_device::X` top-level 경로 사용 → touch 0 |
| **Q7** 커밋 전략 | 단일 refactor 커밋 | TASK-081 §A 선례 답습. 이동만 + re-export 유지 → 중간 상태 빌드 깨짐 없음 |

**부가 결정**:
- `MountingPosition` 소속: Option A (`types.rs` 공통 유지, VisionPort 도 mounting 필요 예상)
- `types.rs` 이름 유지 + 내용 축소 (`SensorHealth` / `SensorStatus` / `MountingPosition` 3종만). `probe_device::SensorHealth` top-level re-export 경로 100% 보존

### 검증 기준

- `cargo test --workspace`: 1255 → 1255 (±신규 tests) passed / 0 failed
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings (Appendix C.8 regression-gate 유지)
- `cargo fmt --all -- --check`: clean
- ScannerPort + ImuPort `: DeviceInfo` supertrait bound 전환 확인
- `lib.rs` re-export 로 기존 호출처 (probe-robot / probe-runtime / probe-tests) touch 없음 목표

### 리스크

| 리스크 | 가능성 | 완화 |
|--------|--------|------|
| `types.rs` 공통/domain 경계 판단 실수 (예: `Point3D` 가 scanner 전용인지 vision 공용인지) | Medium | Phase A Essence Q1 에서 Human 결정. 경계 모호한 타입은 일단 `common.rs` 에 두고 VisionPort 설계 시점에 재평가 |
| 호출처 import 경로 대량 변경 (re-export 빠지면) | Medium | re-export 유지 필수. `lib.rs` `pub use` 로 기존 경로 호환성 보장, 신규 코드는 slot 경로 문서 권장 |
| TASK-034 test 모듈의 helper 가 scanner/imu 양쪽에서 공유되어 분할 어려움 | Low | 공용 helper 는 `common.rs` 또는 `tests/` 최상위로 이동 |

### Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| A | Scaffolding — Essence Q1~Q7 Human 승인 + task/milestone/state sync | **Done** |
| B | Code — sensor.rs 분리 + types.rs 재분류 + DeviceInfo supertrait 흡수 + re-export + workspace 검증 | **Done** |
| C | Docs & Sync — Done 마킹 + registry/milestone/state 동기화 | **Done** |

---

### 실제 산출물

#### 파일 신규 (8)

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

#### 파일 수정 (3)

| 파일 | 변경 |
|------|------|
| `core/probe-device/src/types.rs` | 754 → 210 lines 축소. 공통 3종만 유지 (`SensorStatus` / `SensorHealth` / `MountingPosition`) + 3 SensorHealth tests. scanner/imu domain 타입 모두 각 slot 으로 이동 |
| `core/probe-device/src/lib.rs` | `pub mod sensor;` 제거 + `pub mod scanner;` + `pub mod imu;` 추가. top-level re-export 유지 (`probe_device::{ScannerPort, ImuPort, StubScanner, StubImu, ScannerType, LaserScan2D, ...}` 경로 보존) |
| `core/probe-robot/src/lib.rs` | `pub use probe_device::sensor::{...}` → `pub use probe_device::{...}` (top-level 경로) — 단 1줄 수정 |

#### 파일 삭제 (1)

| 파일 | 사유 |
|------|------|
| `core/probe-device/src/sensor.rs` | 1252 lines — scanner/ + imu/ + types.rs 로 전량 이관 |

#### 테스트 결과

- `cargo test -p probe-device --lib`: 262 → **263 passed** (+1 신규 `stub_imu_health_override` — 원래 sensor.rs 에 scanner 만 있던 test 를 imu 에도 대칭 추가)
- `cargo test --workspace`: 1255 → **1256 passed / 0 failed / 4 ignored** (+1)
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** (Appendix C.8 regression-gate at commit `55fa969` 유지). 초기 4건 doc_markdown (LiDAR / ToF backtick 누락) 해소
- `cargo fmt --all -- --check`: clean

#### 핵심 설계 결정

1. **`Point3D` / `CameraIntrinsics` 배치**: `scanner/types.rs` 내부 유지. VisionPort 설계 (TASK-081 §B) 시점에 `crate::types` 승격 재평가.
2. **`MountingPosition` 배치**: 공통 `types.rs` 에 유지. scanner/imu 양쪽 및 추후 VisionPort 공용 대비.
3. **`DeviceInfo` 흡수 완성**: 5 Port 전부 (`BmsPort` / `ContactorPort` / `BrakePort` + `ScannerPort` + `ImuPort`) `: DeviceInfo` 통일. `scanner_type()` (Scanner 고유) / `capabilities()` (Imu / Bms / Contactor / Brake 각자 타입 파라미터 달라짐) 는 Port 고유 유지.
4. **호출처 touch 최소화**: top-level `lib.rs` re-export 유지 → 4 호출처 (reflector / probe-localization / probe-perception / probe-robot::types) 변경 없음. `probe-robot/src/lib.rs:51` 1줄만 수정.

#### 후속 TASK 트리거

| 후속 | 트리거 | 상태 |
|------|--------|------|
| TASK-081 §B (VisionPort + IoMapPort) | 본 TASK Done 으로 slot 모듈 참조 패턴 확립. `Point3D` / `CameraIntrinsics` 공용화 재평가 시점 | Planned (TASK-081 §C 선행 만족) |
| TASK-081 §D (probe-device 크레이트 해체) | 본 TASK Done 으로 모든 slot 이 4-파일 모듈 구조 통일. "Cargo workspace 재편" 단일 축 작업으로 축소 | Planned (TASK-081 §C 선행 만족) |
| knowledge_base 인사이트 승격 후보 | "Slot 모듈 → 공통 types.rs 축소" 패턴 (이전 `sensor.rs` 처럼 single-file 에 여러 slot + 공통 타입 혼재했던 구조를 BMS/Contactor/Brake 선례 채택 이후 동일 형태로 수렴시킨 경로) | 선택 (보류) |

---

## §D — probe-device 크레이트 해체 (Cancelled) (옛 번호 `TASK-081D`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081 §D |
| 관련 Milestone | MS-010 (Device & Attachment Framework) |
| 상위 TASK | TASK-081 (umbrella) |
| 관련 Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Cancelled (2026-04-25 #055)** |
| Cancel 사유 | ADR-013 Amendment 2026-04-25: device 슬롯은 `probe-device` 단일 크레이트 내 모듈로 **영구 유지**. 분리 실익 없음 (trait 전용 경량 크레이트, monorepo, heavy dep 유입 경로 없음). core/ 디렉토리 오염 (16→29) + 13 Cargo.toml 유지 비용 대비 이득 없음. YAGNI 적용 |
| 참조 세션 | #055 (Cancel 결정), #058~#059 (TASK-127 §B 정리 — Phase 박스 제거 + 본문 stale 절 삭제) |

---

### 본 TASK 의 본질 (역사적 맥락)

TASK-081 umbrella 분할 시점 (2026-04-24 #051) 에 본 TASK 는 "MS-010 Phase 3 TASK-086 DeviceFactory 착수 직전 일괄 해체" 로 등록되었다.

세션 #055 에서 ADR-013 Amendment 2026-04-25 로 **분리 결정 자체가 영구 철회** 되었다. 이로써 본 TASK 는 Cancelled.

상세 사유와 영구 유지 결정의 본문은 **ADR-013** (Amendment trail 정리는 TASK-127 §C 의 일부로 hard reset 예정).

---

### 호출처 영향

- 본 TASK 가 Cancelled 되어 호출처 영향 없음. 기존 `probe-device::{slot}` 모듈 구조 유지.
- DeviceFactory (TASK-086) 는 단일 `probe-device` 크레이트 내 모듈을 직접 import.
