# TASK-081A: DeviceInfo supertrait 흡수 (BmsPort / ContactorPort / BrakePort 3종 통합)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-081A |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 Layer 1 행동 포트 |
| 상위 TASK | TASK-081 (umbrella: DeviceInfo + Connectable + VisionPort + IoMapPort) |
| Phase 시리즈 | TASK-081A (본) · TASK-081B (VisionPort + IoMapPort) · TASK-081D (probe-device 크레이트 해체) |
| 관련 ADR | ADR-006 (Robot Port Architecture) · ADR-012 (2-Layer Device) · ADR-013 Amendment 2026-04-18 (slot 모듈 패턴) |
| 관련 Intent | INT-003 (Robot Control & Simulation) |
| 담당 | Forge (Backend) |
| 상태 | **Done (2026-04-24 #051 — 단일 세션 Phase A → B → C)** |
| 시작일 | 2026-04-24 (#051) |
| 완료일 | 2026-04-24 (#051) |
| 의존 | TASK-101 (`BmsPort`) · TASK-102 (`ContactorPort`) · TASK-089B (`BrakePort`) 3종 전부 Done |
| 후속 차단자 해제 | 본 TASK Done 시 TASK-082 / TASK-084 / TASK-086 / TASK-087 / TASK-103S / TASK-107 / TASK-108 선행 조건 (DeviceInfo 공통 trait) 충족 |

---

## 의도

세션 #050 (2026-04-24, TASK-089B) 완료로 MS-010 Phase 1 Layer 1 Port 3종 (`BmsPort` / `ContactorPort` / `BrakePort`) 선례가 모두 확보되었다. 이제 **ADR-013 Amendment 2026-04-18 의 "슬롯 일괄 해체" 중 trait 계층 통합 부분**을 먼저 실행한다.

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

## 본질 결정 (Human 승인, 2026-04-24 #051)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** TASK 범위 축 분리 | TASK-081 umbrella 유지, 본 TASK 는 **TASK-081A (supertrait 흡수만)** 로 좁힘. VisionPort/IoMapPort 는 TASK-081B, 크레이트 해체는 TASK-081D 로 분리 | supertrait 흡수와 신규 Port 설계는 위험/검증 범위가 다름. Phase-series 규약 (TASK-123A~H, TASK-089B 선례) 일관성 |
| **Q2** 크레이트 해체 시점 | **후속 TASK-081D 로 미룸**. 현 `probe-device::{bms,contactor,brake}` 모듈 구조 유지 | (a) `SensorHealth` / `MountingPosition` / `ValidationError` 공통 타입이 `probe-device` 에 공유, (b) supertrait 흡수 선행 필요, (c) 해체는 별 TASK (TASK-081D 또는 MS-010 Phase 3 조립 시점) |
| **Q3** `DeviceInfo` 시그니처 | `pub trait DeviceInfo: Send + Sync { fn device_id(&self) -> &str; fn update_rate_hz(&self) -> f64; fn health(&self) -> SensorHealth; }` — **최소 공통만**. `capabilities()` 는 각 Port 에 유지 (타입 파라미터 다름) | associated type 도입은 trait object 사용을 복잡하게 만듦. `capabilities()` 는 각 도메인별 bitflags 이므로 공통 추출 부적합 |
| **Q4** ADR-012 Layer 1 과의 관계 | `DeviceInfo` 는 **별개 개념**. ADR-012 Layer 1 = "도메인 행동 계약 (안전/전원/식별/표시/피드백)" · `DeviceInfo` = "디바이스 공통 메타 (id/rate/health)". 직교 축 | ADR-012 재해석 대신 ADR Amendment 로 별도 개념 추가. 향후 `ProtectiveStopPort: DeviceInfo`, `PowerStatePort: DeviceInfo` 등 Layer 1 행동 포트도 자연스럽게 `DeviceInfo` 상속 가능 |
| **Q5** `Connectable` lifecycle 포함 여부 | **TASK-082 로 위임**. 본 TASK 범위 밖 | 3 기존 Port 는 Stub 기반이라 현재 connect 의미 불명확. 실 디바이스 매핑 시점 (TASK-082 DeviceManager) 에 정의 자연스러움 |
| **Q6** `VisionPort` / `IoMapPort` 신규 정의 | **TASK-081B 로 분리**. 본 TASK 범위 밖 | Scope 1 TASK 로 좁혀 supertrait 흡수 회귀 위험 최소화 |
| **Q7** 검증 기준 | workspace 1247 → ~1252~1257 (+5~10 tests). clippy 0 warnings (Appendix C.8 regression-gate at `55fa969` 유지). fmt clean. 호출처 (safety_thread / runtime / probe-tests) 컴파일 통과 + 기존 테스트 회귀 0 | supertrait 흡수는 trait 메서드 이동만, 시맨틱 변화 없음. 신규 테스트는 trait object 다형성 + 3 Stub 의 `DeviceInfo` 호환성 검증 위주 |

---

## 산출물 계획

### 파일 구조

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

### `DeviceInfo` trait 초안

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

### 호출처 영향 (예상)

1. `core/probe-robot/src/safety_thread.rs` — `SafetyInputs` 가 `BatteryStatus` / `ContactorBankStatus` 스냅샷만 보관 → **BmsPort/ContactorPort 를 직접 dispatch 하지 않음** → 영향 0
2. `core/probe-runtime/src/*.rs` — 유사하게 snapshot 경유 → 영향 0
3. `core/probe-tests/src/safety_bms_integration.rs` — `SafetyTestRig` 내부가 Stub* 를 `BmsPort`/`ContactorPort` 로 dispatch → supertrait 메서드 호출은 **자동으로 dispatch** (Rust supertrait 규칙)
4. **실제 touch 범위는 3 Port 정의 파일 + 3 Stub 구현 파일 + 신규 `device_info.rs` 1 파일** 추정

### 테스트 계획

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

## Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| **A** | Scaffolding — task_registry TASK-081A/B/D 행 + tasks/TASK-081A.md + 스켈레톤 TASK-081B.md / TASK-081D.md + MS-010 milestone 표 + project_state / my_state / 세션 로그 | **Done** |
| **B** | Code — `core/probe-device/src/device_info.rs` 신규 + `bms/port.rs` / `contactor/port.rs` / `brake/port.rs` 수정 + 각 Stub impl `DeviceInfo` + 단위 테스트 8 + workspace 회귀 0 검증 | **Done** |
| **C** | Docs & Sync — TASK-081A Done 마킹 + task_registry / MS-010 / project_state / my_state / 세션 로그 종료 + (선택) knowledge_base 인사이트 승격 | **Done** |

---

## 리스크

| 리스크 | 가능성 | 완화 |
|--------|--------|------|
| Rust trait upcasting (edition/feature flag) 이슈 | Medium | Phase B 시작 시 `Cargo.toml` edition 확인. 필요 시 수동 `fn as_device_info(&self) -> &dyn DeviceInfo` 메서드 추가로 우회 |
| Stub 구현의 `impl` 분리 시 기존 assertion 경로 파괴 | Low | Rust compiler 가 trait method resolution 통해 자동 dispatch — 기존 호출처가 `port.device_id()` 형태면 무변경 |
| 호출처 예상 외 touch 범위 확대 | Low | Phase B 1차 시도 후 workspace compile 실패 수 확인, 예상 범위 초과 시 Human 확인 |

---

## 실제 산출물

### 파일 신규

| 파일 | 내용 |
|------|------|
| `core/probe-device/src/device_info.rs` | `DeviceInfo` trait (3 메서드) + 8 단위 테스트 (object safety / 각 Stub 호환성 / trait upcasting / 이종 컬렉션 / 건강상태 override) |

### 파일 수정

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

### 테스트 결과

- `cargo test -p probe-device --lib`: 254 → **262 passed** (+8 신규 in `device_info::tests`)
- `cargo test --workspace`: 1247 → **1255 passed / 0 failed / 2 ignored** (+8)
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** (Appendix C.8 regression-gate at `55fa969` 유지)
- `cargo fmt --all -- --check`: clean

### 핵심 설계 결정 확정

1. **`DeviceInfo: Send + Sync`** — 기존 `BmsPort: Send + Sync` 의 `Send + Sync` 는 supertrait `DeviceInfo` 로 이동 (trait 상속으로 자동 전파)
2. **`impl` 블록 분리** — Rust trait 상속 규칙: supertrait 메서드는 `impl SuperTrait for X` 블록에, subtrait 전용 메서드는 `impl SubTrait for X` 블록에 분리 (같은 블록에 섞을 수 없음)
3. **Trait upcasting (edition 2024)** — `Box<dyn BmsPort>` → `&dyn DeviceInfo` 자동 up-cast. 별도 `as_device_info()` 어댑터 메서드 불필요
4. **호출처 영향 0** — safety_thread / runtime / probe-tests 는 `BatteryStatus` / `ContactorBankStatus` snapshot 경유라서 Port 직접 dispatch 안 함. 추가 touch 없음

### 후속 TASK 트리거 (이미 등록됨)

| ID | 상태 | 비고 |
|----|------|------|
| TASK-081B | Planned | VisionPort + IoMapPort 신설. `DeviceInfo` supertrait 상속 패턴 재사용 |
| TASK-081C | Planned (2026-04-24 #051 신규) | Scanner + IMU slot 모듈 분리 + ScannerPort/ImuPort `: DeviceInfo` 흡수 (TASK-081A 미완료 2 Port 포함) |
| TASK-081D | Planned | probe-device 크레이트 해체 (ADR-013 Amendment 2026-04-18). MS-010 Phase 3 목표 |
| TASK-082 | Planned | `Connectable` lifecycle + `DeviceManager`. `&dyn DeviceInfo` 기반 health aggregator 시점 |
| TASK-107 / TASK-108 | Planned | Layer 1 행동 포트 (ADR-012) 도 `DeviceInfo` 상속 가능 — 자연스럽게 확장 |
