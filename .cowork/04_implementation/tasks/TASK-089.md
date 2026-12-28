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

---

## 스텝

| 스텝 | 제목 | 상태 |
|---|---|---|
| §B | BrakePort + power-logic 옵션 | Done (#050) |

---

## §B — BrakePort + power-logic 옵션 (옛 번호 `TASK-089B`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-089 §B |
| 관련 Milestone | MS-010 (Device & Attachment Framework) — Phase 1 Layer 1 행동 포트 |
| 관련 ADR | ADR-006 (Robot Port Architecture) · ADR-013 Amendment 2026-04-18 (slot 모듈 패턴) |
| 관련 Intent | INT-003 (Robot Control & Simulation) |
| 담당 | Forge (Backend) |
| 상태 | **Done (2026-04-24 #050 — 단일 세션 Phase A → B → C)** |
| 시작일 | 2026-04-24 (#050) |
| 완료일 | 2026-04-24 (#050) |
| 의존 | TASK-102 (ContactorPort — state-based command pattern 선례) · TASK-101 (BmsPort — 모듈 구조 선례) |
| 후속 의존자 | Safety runtime 통합 (E-Stop → BrakeState::Engaged) 은 별도 TASK (MS-005 / MS-010 / ADR-005 Amendment 후속) — 본 TASK 는 Port 계약까지만 |

---

### 의도

세션 #035 (2026-04-18, TASK-103 Step 8 진행 중) 에서 Human 질문으로 발굴된 **"브레이크 전원 유형 (off/on) 미모델링"** 을 정식 착수한다.

현 Rust 코드의 브레이크 관련 표현:
- `DriveProfile.linear_decel` / `angular_decel` — **감속도 값만**, 하드웨어 engage/release 채널 없음
- `VelocityCommand::ZERO` + `shaper.stop()` — **software velocity command 계층 only**, hardware brake engage 없음
- E-Stop 시에도 software 레벨에서만 ZERO 명령 → 하드웨어 fail-safe 동작은 구현 밖

현장 관례도 브레이크를 **설치 형태만**(내장 / 외장 / 없음) 구분하고 **power-logic 은 구분하지 않는다**.

**본 TASK 범위**: Layer 1 BrakePort trait + types + Stub + unit tests (선례 TASK-101/TASK-102 동일 패턴). Safety runtime 통합은 **후속 TASK**.

---

### 용어 정리 (power-logic)

| 유형 | 다른 이름 | 전원 상태 → 브레이크 | Engage 조건 | 안전 특성 |
|------|----------|---------------------|-------------|----------|
| **Off-브레이크** | Fail-safe · Spring-engaged · Power-to-release | 전원 OFF → **Engaged** · 전원 ON → Released | 전원 **차단** 시 engage | **Fail-safe** — 전원 유실 / 배선 단선 / 비상정지 회로 개방 시 자동 engage (안전 쪽 실패). AGV/AMR holding brake 표준 |
| **On-브레이크** | Power-engaged · Active-engage | 전원 OFF → Released · 전원 ON → **Engaged** | 전원 **인가** 시 engage | Fail-safe 아님. 독립 UPS / 별도 안전회로 필수. 저속·저하중·정밀 release 타이밍 요구 응용 한정 |

ISO 13849 / IEC 60204-1 기능안전 설계에서 **Off-브레이크가 기본 선택**이다. 본 Port trait 는 이 사실을 **숨기지 않되 강제하지도 않는다** — driver 가 어느 쪽이든 구현할 수 있고, 소비자는 `desired=Engaged/Released` 의미 기반 API 만 사용한다.

---

### 본질 결정 (Human 승인, 2026-04-24 #050)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** power-logic 노출 방식 | **(b) 소비자는 `desired=Engaged/Released` 의미 기반 명령만**. `BrakeCapability::POWER_LOGIC_REPORTING` + `BrakePowerLogic::{SpringEngaged, PowerEngaged}` enum 으로 **reporting** 만 가능. driver 가 power-wiring 을 숨김 | Safety/Charge/MotionControl 소비자가 `if power_logic == OffEngaged { cut_power() } else { apply_power() }` 분기하면 추상화 실패 — hardware wiring 일관성은 driver 책임. Off-브레이크 driver 는 connection 끊김 = 소비자의 `desired=Engaged` 가 자연 유지 → fail-safe semantic 보존. On-브레이크 driver 는 `health=Degraded` 로 보고, 소비자는 상위 safety 정책으로 처리 |
| **Q2** command 모델 | **state-based `set_desired_state(id, RequestableBrakeState)` + idempotent + 주기적 re-assert**. Contactor (TASK-102) 선례 답습 | edge-triggered `engage()/release()` 는 missed-edge 로 wrong-state latch 위험. ISO 13849 기능안전 실무 패턴 — Contactor 와 동일 argument |
| **Q3** multi-brake 구조 | **Bank 추상화** — 하나의 `BrakePort` 가 복수 브레이크 (`BrakeId::{DriveAxleFront, DriveAxleRear, Parking, MotorIntegrated(axle_idx: u8), Custom(String)}`) 를 `supported_ids()` 로 노출 | 4륜 각자 / 단일 parking / 모터축 내장 모두 수용. Contactor Bank 와 동일 패턴. `MotorIntegrated(axle_idx)` 로 다축 차량 (예: 4륜 독립 구동 AGV) 각 모터축 브레이크 구분 가능 |
| **Q4** mounting 구분 | **`BrakeMounting::{Embedded, External}` enum**. 「없음」은 아예 Port 인스턴스를 만들지 않거나 `StubBrakeNone` (empty `supported_ids()`) 로 표현 | 현장 관례의 3분류를 따르되 「없음」은 변형이 아니다. 명시 표현 선택지 제공 (설정 파일 → `brake_installed = "none"` 파싱 시 `StubBrakeNone` 선택) |
| **Q5** telemetry 필드 | `BrakeTelemetry { timestamp_ms, snapshots: Vec<BrakeSnapshot>, protection_flags }` · `BrakeSnapshot { id, state, power_logic?, coil_current_ma?, coil_temp_c?, release_switch_feedback?, last_transition_result }`. Capability: `COIL_CURRENT` / `COIL_TEMPERATURE` / `RELEASE_SWITCH_FEEDBACK` / `POWER_LOGIC_REPORTING` / `REMOTE_RESET` | Contactor 선례의 `TransitionResult` / `ProtectionFlags` / cap-gated optional fields 구조 답습. `release_switch_feedback` 은 on-브레이크에서 "전원 인가했으나 실제 engage 되지 않음" 검출용 |
| **Q6** 현 TASK 범위 | **Port trait + types + Stub + unit tests 까지**. Safety runtime 통합 (E-Stop → `BrakeState::Engaged` trigger, Emergency alarm → parking latch, Critical 시 모든 브레이크 engage 요구) 은 **후속**. 문서에서 "후속 TASK 트리거" 만 명시 | BMS / Contactor 선례의 인프라 축적 패턴 동일. Port 먼저 확정해야 소비자 (safety.rs, control_thread, E-Stop 회로) wiring 을 안전하게 설계 가능. 현 시점엔 소비자 코드가 존재하지 않음 (MS-010 Phase 1 전체가 Port 선행) |
| **Q7** 검증 기준 | types 8~10 + stub 6~8 = **14~18 tests**. workspace **1213 → ~1227**. `cargo clippy --workspace --all-targets -- -D warnings` 0 warnings (Appendix C.8 regression-gate). `cargo fmt --all -- --check` clean. 통합 시나리오는 본 TASK 범위 밖 (Q6) | Contactor (83 tests), BMS (58 tests 후 amendment +8 = 66) 선례 대비 축소 — Brake 는 state 공간이 더 작고 (Engaged/Released/Transitioning/Fault 4개) protection flag 종류도 적음 |

---

### 산출물 계획

#### 파일 구조

```
core/probe-device/src/
├── lib.rs                 # + pub mod brake;
├── brake/                 # (신규)
│   ├── mod.rs             # re-export + 모듈 doc
│   ├── types.rs           # BrakeId, BrakeState, RequestableBrakeState, BrakeMounting,
│   │                      # BrakePowerLogic, BrakeCapability (bitflags),
│   │                      # BrakeProtectionFlags (bitflags), BrakeTelemetry,
│   │                      # BrakeSnapshot, TransitionResult, validate/validate_for_capabilities
│   ├── port.rs            # BrakePort trait + BrakeCommandError enum
│   └── stub.rs            # StubBrake + StubBrakeNone
```

#### trait 시그니처 (초안)

```rust
pub trait BrakePort: Send + Sync {
    fn device_id(&self) -> &str;
    fn capabilities(&self) -> BrakeCapability;
    fn supported_ids(&self) -> &[BrakeId];
    fn update_rate_hz(&self) -> f64;
    fn latest_telemetry(&self) -> Option<&BrakeTelemetry>;
    fn health(&self) -> SensorHealth;

    // Command (Contactor 선례)
    fn set_desired_state(
        &self,
        id: BrakeId,
        state: RequestableBrakeState,
    ) -> Result<(), BrakeCommandError>;
    fn desired_state(&self, id: BrakeId) -> Option<RequestableBrakeState>;

    // Optional — cap REMOTE_RESET 필요
    fn reset_bank(&self) -> Result<(), BrakeCommandError> {
        Err(BrakeCommandError::CapabilityMissing { capability: "REMOTE_RESET" })
    }
}
```

#### 타입 초안

```rust
pub enum BrakeId {
    DriveAxleFront,
    DriveAxleRear,
    Parking,
    MotorIntegrated(u8),  // axle_idx
    Custom(String),
}

pub enum BrakeState {
    Engaged,
    Released,
    Transitioning,
    Fault,
}

pub enum RequestableBrakeState {
    Engaged,
    Released,
}

pub enum BrakeMounting {
    Embedded,
    External,
}

pub enum BrakePowerLogic {
    SpringEngaged,  // off-브레이크
    PowerEngaged,   // on-브레이크
}

bitflags! {
    pub struct BrakeCapability: u16 {
        const COIL_CURRENT              = 1 << 0;
        const COIL_TEMPERATURE          = 1 << 1;
        const RELEASE_SWITCH_FEEDBACK   = 1 << 2;
        const POWER_LOGIC_REPORTING     = 1 << 3;
        const REMOTE_RESET              = 1 << 4;
    }

    pub struct BrakeProtectionFlags: u16 {
        const COIL_OVER_TEMPERATURE     = 1 << 0;
        const COIL_OVER_CURRENT         = 1 << 1;
        const COIL_OPEN_CIRCUIT         = 1 << 2;
        const RELEASE_TIMEOUT           = 1 << 3;  // on-브레이크 전원 인가했으나 release_switch_feedback 안 옴
        const ENGAGE_TIMEOUT            = 1 << 4;  // off-브레이크 전원 차단했으나 release_switch_feedback 유지
        const SUPPLY_VOLTAGE_LOW        = 1 << 5;
    }
}
```

---

### Phase 구성

| Phase | 내용 | 상태 |
|-------|------|------|
| **A** | Essence Q1~Q7 Human 승인 + task_registry + tasks/TASK-089.md + MS-010 milestone 표 + project_state / my_state / 세션 로그 | **Done (#050)** |
| **B** | Code — `core/probe-device/src/brake/{mod,types,port,stub}.rs` + `lib.rs` + 34 tests | **Done (#050)** |
| **C** | Docs & Sync — TASK-089 §B Done 마킹 + task_registry / MS-010 / project_state / my_state / 세션 로그 종료 + knowledge_base 인사이트 승격 (power-logic 추상화 원칙) | **Done (#050)** |

---

### 검증 기준

- [x] `cargo test -p probe-device` 신규 전부 pass — **254 passed / 0 failed**
- [x] `cargo test --workspace` — **1247 passed / 0 failed / 2 ignored** (1213 → 1247, **+34**)
- [x] `cargo clippy --workspace --all-targets -- -D warnings` 0 warnings (Appendix C.8 regression-gate at commit `55fa969` 유지)
- [x] `cargo fmt --all -- --check` clean
- [x] trait doc 에 fail-safe semantic + "소비자는 의미 기반 명령, driver 가 power-wiring 담당" 명시 — [port.rs](../../../ports/probe-device/src/brake/port.rs) module-level doc + `BrakePort` trait doc + [types.rs](../../../ports/probe-device/src/brake/types.rs) module-level doc
- [x] Stub 2종 (StubBrake + StubBrakeNone) — StubBrakeNone 은 `supported_ids()` 빈 slice, 모든 명령 `UnknownId` reject ([stub.rs:295-358](../../../ports/probe-device/src/brake/stub.rs))

---

### 실제 산출물

#### 파일 (신규)

- `core/probe-device/src/brake/mod.rs` — re-exports + 28 test 함수 (types / stub / trait dispatch)
- `core/probe-device/src/brake/types.rs` — `BrakeId` / `BrakeState` / `RequestableBrakeState` / `BrakeMounting` / `BrakePowerLogic` / `TransitionResult` / `BrakeCapability` (5 flags) / `BrakeProtectionFlags` (6 flags, 3 groups) / `BrakeSnapshot` / `BrakeTelemetry` + validate/validate_for_capabilities + 3 plausibility 상수 (`COIL_TEMPERATURE_MIN_C=-40.0` / `COIL_TEMPERATURE_MAX_C=150.0` / `COIL_CURRENT_MAX_MA=5_000.0`)
- `core/probe-device/src/brake/port.rs` — `BrakePort` trait + `BrakeCommandError` (4 variants: UnknownId/InvalidTargetState/CapabilityMissing/PortUnavailable) + 선언형 API (`set_desired_state` / `desired_state` / `reset_bank` default impl)
- `core/probe-device/src/brake/stub.rs` — `StubBrake` (command state Mutex + `&mut self` telemetry injection) + `StubBrakeNone` (empty `supported_ids`) + `StubInjectionError` + `force_state` / `inject_fault` / `idle_frame` factory

#### 파일 (수정)

- `core/probe-device/src/lib.rs` — `pub mod brake;` 추가
- `core/probe-device/src/error.rs` — `ValidationError` 에 brake variants 4개 추가: `BrakeValueOutOfRange` / `BrakeDuplicateId` / `BrakeSnapshotMissingId` / `BrakeCapabilityFieldMissing`

#### 테스트 결과

- probe-device 이전 ~220 → **254 passed** (brake 섹션 +34)
- workspace 이전 **1213 → 1247** (+34, 0 failed, 2 ignored 유지)

#### 핵심 설계 결정 (확정)

- **소비자는 `desired=Engaged/Released` 의미 기반만** — `BrakePort::set_desired_state` 는 power-wiring 을 노출하지 않음. driver 가 off-브레이크(전원 차단 시 engage) / on-브레이크(전원 인가 시 engage) 매핑을 내부에서 처리. `BrakeCapability::POWER_LOGIC_REPORTING` + `BrakePowerLogic` enum 은 reporting-only.
- **state-based command + idempotent + 주기적 re-assert** — Contactor (TASK-102) 선례 답습. edge-triggered 금지.
- **Bank 추상화** — 하나의 `BrakePort` 가 `BrakeId::{DriveAxleFront, DriveAxleRear, Parking, MotorIntegrated(u8), Custom(u8)}` 복수를 `supported_ids()` 로 노출. 4륜 각자 / 단일 parking / 모터축 내장 모두 수용.
- **`BrakeMounting::None` 표현 = `StubBrakeNone`** (empty `supported_ids`) — 별도 enum variant 아닌 별도 stub 타입. 설정 파일 파싱 시점에 선택.
- **안전 semantic: `BrakeState::Fault.is_holding() == true`** — unknown state 는 safe-default 로 "holding" 해석. `is_free()` 는 `Released` 만.
- **`BrakeId::Custom(u8)`** — TASK-089.md 초기 초안의 `Custom(String)` 에서 **Contactor 선례 일관성 위해 `Custom(u8)` 로 수정**. 8-bit 벤더 namespace 충분.

#### 후속 TASK 트리거 (2026-04-24 #050 각인 완료)

세 후속 트리거는 **TASK-089 §B 범위 밖** 이지만 후속 세션에서 잊히지 않도록 정식 위치에 각인 완료. 현 TASK 문서는 back-link 만 유지.

1. **Safety runtime brake 통합** → [task_registry TASK-103 §S](../task_registry.md) **신규 등록 (Planned)**
   - 범위: E-Stop → `BrakeState::Engaged`, `AlarmGrade::Critical/Emergency` → parking latch, `BrakeProtectionFlags::{RELEASE_TIMEOUT, ENGAGE_TIMEOUT}` → driver health degrade + AlarmGrade 승격
   - ADR-005 Amendment 수반 가능 (safety decel + brake engage 이중 레이어)
   - 범위 확정은 TASK-089 §B 의 Essence 사이클 (Q1~Q7) 재사용
2. **DeviceInfo 공통 trait 흡수** → [task_registry TASK-081](../task_registry.md) **비고 보강**
   - "기존 Port 3종 (`BmsPort` / `ContactorPort` / `BrakePort`) 을 `DeviceInfo` supertrait 로 승격" 범위 명시
   - ADR-013 Amendment 2026-04-18 의 "슬롯 일괄 해체" 실행 지점
   - 호출처 (safety_thread, probe-runtime) 시그니처 소폭 조정 필요
3. **회생 제동 CCL 통합** → [task_registry TASK-104](../task_registry.md) **비고 보강** + [risk_register RSK-012](../../02_project_definition/risk_register.md) **신규 등록 (Medium)**
   - 현 `MotionEnvelope` 단일 `max_accel` 필드 구조적 한계 — discharging(traction) vs regen(braking into pack) 구분 불가
   - BMS CCL (`charge_current_limit_a`) 은 TASK-101 Amendment 로 이미 확보됨, 남은 작업은 motion 계층 연결
   - 해소 옵션: (a) `MotionEnvelope::max_regen_accel` 분리 필드 or (b) `PowerEnvelope` 에 regen 전용 DerateTable
   - **ADR-005 후속 Amendment 수반** (safety decel path 에서 regen-bound 별도 고려)

---

### 리스크

| ID | 내용 | 대응 |
|----|------|------|
| R1 | MS-010 TASK-081 (`DeviceInfo` 공통 trait) 미선행 → 추후 supertrait 흡수 리팩터 | BMS / Contactor 동일 상황. MS-010 일괄 해체 시 묶음 처리. ADR-013 Amendment 2026-04-18 의 단계적 전환 패턴 유지 |
| R2 | Safety runtime 통합 후속 → "설계만 하고 안 쓰임" 상태 | 선례와 동일한 인프라 축적 패턴. 후속 TASK 트리거 문서화 |
| R3 | `desired=Released` 의 hardware 해석 모호성 (off-브레이크 = power ON, on-브레이크 = power OFF) | module / trait doc 에 명시 — "의미 기반 API, hardware 매핑은 driver 책임". 용어 정리표 포함 |
| R4 | `BrakeMounting::None` 로봇 표현 | `StubBrakeNone` (empty `supported_ids()`) 또는 Port 인스턴스 미생성. 설정 파일 파싱 시점 선택 |
| R5 | On-브레이크에서 "전원 인가했으나 실제 engage 안 됨" / 전원 유실 시 자동 release 검출 | `BrakeCapability::RELEASE_SWITCH_FEEDBACK` + `BrakeProtectionFlags::{RELEASE_TIMEOUT, ENGAGE_TIMEOUT}` 로 reporting. 소비자 safety 정책은 후속 TASK |

---

### 참조

- 선례 모듈: [core/probe-device/src/bms/](../../../ports/probe-device/src/bms/) (TASK-101) · [core/probe-device/src/contactor/](../../../ports/probe-device/src/contactor/) (TASK-102)
- ADR-013 Amendment 2026-04-18: `probe-device::{slot}` 모듈 패턴 (crate 분리는 MS-010 일괄 해체 시점)
- 발굴 세션: [session_2026-04-18_007.md](../../../.cowork/members/lim8603/workspace/session_logs/session_2026-04-18_007.md) §"추가 발견 — 브레이크 전원 유형 (off/on) 미모델링"
- ISO 13849-1 (기능안전) / IEC 60204-1 (기계 전기장치) — 브레이크 fail-safe 설계 원칙 근거
