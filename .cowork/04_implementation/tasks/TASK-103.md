# TASK-103: BMS/Contactor → Safety Degrade + Charge/Health Demand Signal

| 항목 | 내용 |
|------|------|
| Task ID | TASK-103 |
| 관련 Milestone | MS-004 (Phase 5) |
| 관련 ADR | ADR-005 (ISO 3691-4 Safety Speed), ADR-006 §1.2 (Device Port), ADR-012 (2-Layer Device), ADR-015 (Fleet Server Internal) |
| 담당 | Forge |
| 상태 | **Done (2026-04-18 #037 — Human Review 승인)** |
| 의존 | TASK-101 (BmsPort), TASK-102 (ContactorPort), TASK-027 (AlarmGrade 5단계) |
| 시작일 | 2026-04-18 |
| 완료일 | 2026-04-18 |
| 세션 | #032, #033, #034, #035, #036, #037 |

---

## 의도

MS-004 Phase 5 — BMS + Contactor 의 텔레메트리/보호 플래그를 로봇의 안전 레이어에 결선하여 **로컬 안전 degrade** (네트워크 없이도 작동) + **Fleet 가 오케스트레이션할 요청 신호** 발행.

**핵심 범위**:
1. **저배터리/저SoC/고온 → 속도 감속** (ISO 3691-4 스타일, SafetySpeedLimit)
2. **SoC/온도 기반 모터 출력(가속) derate** (PowerEnvelope 분리 축)
3. **Interlock** — charge contactor 닫힘 중 motion 금지, Contactor fault 시 Emergency 등
4. **충전 진행 감시** (ChargeProgressMonitor) — SoC stagnation + no-current-flow 검출
5. **HealthDemand 신호 발행** — fleet 가 충전/격리/점검 오케스트레이션할 수 있는 고수준 요청 구조

**범위 외** (후속 TASK):
- 실제 충전 스테이션 배정/경로/복귀 오케스트레이션 — **TASK-104 (MS-005, Fleet)**
- 격리지역 정의/dispatch — **TASK-104+ (MS-005/011)**
- Charger 측 데이터 (charger voltage mismatch 등) — TASK-104 (ChargerPort)
- Layer 2 (하드웨어 drivers) — MS-010

---

## 본질 결정 (세션 #032, Q1~Q9)

### Q1. SafetyMonitor 입력 교체 — **BmsSnapshot DTO 도입**

`check(battery: f64)` → `check(&BmsSnapshot, &ContactorSnapshot, estop)` 로 교체.

BmsSnapshot 은 BmsTelemetry 의 **safety-oriented 투영** — SoC (estimated 우선/reported fallback), pack_current_a, max_cell_temp, protection_flags, charge_state, dcl/ccl 만 포함. 15+ 필드인 BmsTelemetry 전체 대신 8~9 필드로 lean. probe-robot 가 probe-device 구조체에 직접 의존하지 않음.

### Q2. BMS ProtectionFlags → AlarmGrade 매핑

| Flag | AlarmGrade |
|------|-----------|
| `ThermalRunaway`, `InternalFault`, `ShortCircuitDischarge` | **Critical** (driver 재초기화 필요) |
| `CellOvervoltage`, `CellUndervoltage`, `CellOvertempCharge`, `CellOvertempDischarge`, `CellUndertempCharge`, `CellUndertempDischarge`, `DischargeOvercurrent` | **Emergency** |
| `CellOvervoltageWarning`, `CellUndervoltageWarning`, `ChargeOvercurrent`, `CellImbalance` | **Danger** |
| `CalibrationInvalid`, `SensorFault` | **Warning** |
| `CommunicationLost` | **Danger** (stale + 안전 기본값) |
| `ChargeFetOff`, `DischargeFetOff`, `BalancingActive`, `PreChargeActive` | **정보성** (등급 없음) |

### Q3. Contactor ProtectionFlags + Interlock

**Flag 매핑**:
- Coil 관련 fault (과열/과전류/공급전압 이상) → **Danger**
- Aux feedback mismatch → **Emergency** (릴레이 신뢰 손상)
- `Welded` (`is_conducting() && !is_controllably_closed()`) → **Critical**
- Sequence fault (precharge 실패 등) → **Emergency**

**Interlock 룰 (3종)**:
1. `charge contactor == Closed` → motion 금지 (SafetySpeedLimit factor = 0)
2. `EMERGENCY_STOP_INPUT` asserted → main contactor 개방 요청 + Emergency 알람
3. `BmsChargeState in {PreCharging, Balancing, Fault}` + `allows_motion() == false` → motion 금지

### Q4. safety_thread 와 Port 결합 — **Atomic Snapshot (arc-swap 계열)**

`SafetyInputs` 에 `AtomicArc<BmsSnapshot>` + `AtomicArc<ContactorSnapshot>` 추가. control_thread (또는 bridge) 가 매 tick 업데이트, safety_thread 가 10ms 루프에서 읽음. Lock-free.

구현: `arc-swap` crate 도입 (workspace 신규 의존) 또는 `Arc<Mutex<Option<Snapshot>>>` 대체안 — 구현 시 선택.

### Q5 + Q8. HealthDemand 일반화 구조

Charge Demand 단독 대신 **HealthDemand** 로 일반화 — thermal/service 도 동일 구조:

```rust
pub struct HealthDemand {
    pub charge: ChargeDemand,   // None / Caution / Warning / Danger
    pub thermal: ThermalDemand, // None / Monitor / Isolate / Evacuate
    pub service: ServiceDemand, // None / ProtectionTripped / CalibrationInvalid / ChargerNotProgressing
}
```

**ThermalDemand 4단계**:
- `None` — 정상 0~45°C
- `Monitor` — 45~50°C, fleet 주시
- `Isolate` — 55°C↑ or <-10°C, fleet 가 격리지역 dispatch
- `Evacuate` — ThermalRunaway flag 세트, 사람 대피 필요

**발행 채널**: telemetry (1~5Hz periodic) + event topic (경계 교차 시 즉발). 실 구현은 telemetry 우선, event 는 TASK-104 시점 추가 가능.

### Q6. Hysteresis band

SoC 밴드 진입/해제 분리 (Caution/Warning 만 — Danger/Emergency 는 즉시 fail-safe):
- Caution: 진입 ≤20%, 해제 ≥23%
- Warning: 진입 ≤15%, 해제 ≥18%
- Danger/Emergency: hysteresis 없음

SafetyMonitor 에 (최근 밴드 상태) 저장 필드 추가 — stateful.

### Q7. PowerEnvelope — 분리 축 신설

속도 캡(SafetySpeedLimit)과 별개로 **가속 캡(MotionEnvelope)** 을 BMS 의 C-rate 제약에서 도출:

```
BmsSnapshot (SoC, max_temp, DCL)
  ├── DCL 제공 시: BMS 값 우선
  └── 미제공 시: DerateTable (SoC × Temp → factor) fallback
  ↓
PowerEnvelope → MotionEnvelope { max_linear_accel, max_angular_accel, velocity_factor }
  ↓
VelocityShaper dynamic cap (기존 ramp 와 min 합성)
```

**DerateTable 기본값**:

| SoC | Cell Temp (°C) | Accel Factor |
|-----|----------------|--------------|
| ≥50% | 0 ≤ T ≤ 45 | 1.0 |
| 20~50% | 0 ≤ T ≤ 45 | 1.0 |
| 10~20% | 0 ≤ T ≤ 45 | 0.8 |
| <10% | — | 0.5 |
| — | 45~50 | 0.8 |
| — | 50~55 | 0.5 |
| — | >55 or <0 | 0.2 (+ Warning) |
| — | >60 or <-10 | 0.0 (+ Emergency) |

**BmsTelemetry amendment** (TASK-101 산출물):
- `discharge_current_limit_a: Option<f32>` + `charge_current_limit_a: Option<f32>` 필드 추가
- `BmsCapability::CurrentLimitReporting` 추가 (12개로 확장)

### Q9. ChargeProgressMonitor — 시간축 감시기

별도 stateful 모듈. `Charging` 진입 → tracking 시작, SoC 상승 시 타이머 리셋:

| Fault | 조건 | AlarmGrade | HealthDemand |
|-------|------|-----------|--------------|
| `SocStagnant` | SoC 5분간 1% 미만 상승 | Warning | `ServiceDemand::ChargerNotProgressing` |
| `NoCurrentFlow` | Charging state 인데 30초간 pack_current < 0.5A | Warning | `ServiceDemand::ChargerNotProgressing` |

**Suppression**: SoC ≥ 95% → CV trickle 구간이므로 stagnation 검사 일시중단 (false positive 방지).

---

## 구현 계획 (Phase 단위)

### Phase A — 데이터 타입 기반 (무동작 변경)

- BmsTelemetry amendment: DCL/CCL 필드 + `CurrentLimitReporting` capability + validate 갱신
- BmsSnapshot / ContactorSnapshot (probe-robot::safety::snapshot)
- HealthDemand + sub-enums (probe-robot::health)
- MotionEnvelope (probe-robot::safety::envelope)

### Phase B — 매핑/테이블 순수 함수

- `bms_protection_to_grade(flags) -> Option<AlarmGrade>`
- `contactor_protection_to_grade(flags) -> Option<AlarmGrade>`
- `InterlockRules::check(bms, contactor) -> Option<AlarmGrade>`
- `DerateTable::lookup(soc, temp) -> AccelFactor`

### Phase C — PowerEnvelope 모듈 신설

- `probe-robot::power_envelope` — DCL-first, fallback table
- 출력: MotionEnvelope

### Phase D — ChargeProgressMonitor 모듈 신설

- `probe-robot::charge_progress` — stateful, 2 검사
- 95% suppression + reset 경로

### Phase E — SafetyMonitor 리팩터 ✅ (Step 6, 세션 #033)

- `check(&BatteryStatus, &ContactorBankStatus, estop_active) -> Option<AlarmGrade>` 신규 시그니처 — 내부 `&mut self` (hysteresis 상태 변경)
- `SocBand` 내부 enum + `soc_band: SocBand` 필드로 진입/해제 경로 분리 latching
- `BAND_HYSTERESIS_DELTA = 0.03` 상수 — 기본 20↔23% / 15↔18% 를 표현하면서 custom thresholds 로 전환돼도 동일 band width 유지
- `set_battery_thresholds` 성공 시 band latch 를 `Healthy` 로 리셋 — 기존/신규 threshold 에서 계산된 band 를 뒤섞지 않음
- Worst-wins 집계 (`AlarmGrade: Ord`): `critical_fault` + contactor weld + BMS flag + Contactor flag + interlocks + E-Stop (param OR latched) + SoC band → `.max()` 로 결합
- 기존 `check(f64)` 메서드 완전 교체 (공존 없음). `runtime.rs::battery_status()` + `safety_thread::battery_status_from_scalar()` 헬퍼 도입 — Step 7 에서 실 snapshot 으로 대체 예정
- safety_thread 에서 `monitor.activate_estop/clear_estop` 미러링 경로 제거 — `SafetyInputs::is_estop_requested()` 을 `check` 파라미터로 직접 전달 (단일 소스 원칙)
- probe-robot 290 → 304 tests (+14), workspace 1082 → 1098 tests (+16), 0 failed, clippy 0 errors

### Phase F — safety_thread 통합 ✅ (Step 7, 세션 #034)

**Step 6 이월 리스크 선행 처리**:

- 🔴 **[리스크 1] Charging vs 회생 제동 충돌** — 옵션 (b) 확정: `BatteryStateBlocksMotion` 룰을 `PreCharging | Balancing | Fault` 로 축소, `ChargeState::Charging` 는 motion block 요인 아님. 전기 결합 판단은 `bank.charge_conducting()` 단일 소스. 회생 시 `pack_current<0` 로 BMS adapter 가 `Charging` 으로 오보하더라도 motion 허용. regression guard: `interlock_battery_charging_alone_does_not_block_motion` + `interlock_charging_with_contactor_closed_is_electrical_hazard`.
- 🟡 **[리스크 3] band-width validation** — `set_battery_thresholds` 에 `(caution - warning) ≥ BAND_HYSTERESIS_DELTA` + `(caution + BAND_HYSTERESIS_DELTA) ≤ 1.0` 검증 추가. 전자는 Warning exit 이 Caution entry 를 넘어가 hysteresis 모순을 방지, 후자는 Caution exit 이 `[0, 1]` SoC 범위 밖으로 나가 영구 latch 되는 케이스 방지. 테스트 2건.
- 🟡 **[리스크 5] `&mut self` 부작용 doc** — `check()` doc 에 "SoC band latch 는 매 호출 전진 (다른 signal 이 winner 라도)" 명시.

**Phase F 본 구현**:

- `SafetyInputs` 구조 교체: `AtomicU64 battery` + `AtomicBool estop` → `Mutex<BatteryStatus>` + `Mutex<ContactorBankStatus>` + `AtomicBool estop_requested`. 동기화 후보 중 `arc-swap` 크레이트 도입 vs std `Mutex` 비교 결과 Mutex 선택 — 100 Hz 읽기 × μs 수준 critical section 에서 contention 문제 없고 신규 dep 회피. `Option` 생략 — `BatteryStatus::UNKNOWN` / `ContactorBankStatus::UNKNOWN` 이 이미 permissive baseline 역할.
- API 신규: `set_battery_status` / `battery_status()` / `set_contactor_status` / `contactor_status()`. 기존 `set_battery(f64)` / `battery()` 는 내부에서 snapshot 경유로 backward compat 유지.
- `SharedHealthState` 신설 (probe-runtime/src/thread.rs): `Mutex<MotionEnvelope>` + `Mutex<HealthDemand>`. 분리 이유 — `SharedSafetyState` 는 hot path (motion gating) atomic u8 유지, health 는 cold path + payload 크기 때문.
- `HealthDemand::from_signals()` 신규 (probe-robot::health): BMS flag + SoC + thermal + progress fault → 3축 독립 분류. `SocThresholds` helper 구조체로 safety monitor threshold 와 mirror (Default 동일), fleet escalation 독립 튜닝 가능.
- safety_thread 리팩터: `SafetyThreadConfig` 에 `power_envelope` / `charge_progress` / `soc_thresholds` 추가. `safety_loop` 에서 3 monitor 구동 + worst-wins alarm (safety ⊕ progress fault) + demand 조립. panic 가드에 `FULL_STOP` envelope 추가 publish.
- `SafetyThreadHandle` 확장: `health_state: SharedHealthState` 필드 + `motion_envelope()` + `health_demand()` + `health_state()` clone accessor.
- **배터리팩 멀티팩 확장 여지**: `BatteryStatus` doc 에 "단일 팩 aggregated view, 멀티팩 / hot-swap 은 BmsPort 합성으로 기저 감춤" 의도 한 줄 추가. 실제 multi-pack 지원은 MS-009 / MS-010 에서 별도 TASK.

**결과**: probe-robot 304 → 332 tests (+28), probe-runtime 29 → 34 tests (+5), workspace 1098 → **1135 tests (+37), 0 failed, clippy 0 errors**.

### Phase G — VelocityShaper dynamic cap ✅ (Step 8, 세션 #035)

**본 구현**:

- `VelocityShaper::shape_with_envelope(target, envelope, dt)` 신규 — `shape()` 는 `shape_with_envelope(target, MotionEnvelope::UNRESTRICTED, dt)` 로 delegate. 기존 60+ 호출처 · 테스트 무중단. parity 회귀 가드 `shape_with_envelope_unrestricted_matches_shape`.
- **가속 cap**: `effective_accel = profile.accel.min(envelope.max_accel)` — linear / angular 각 축. 매 tick 진입 시 stale `accel_linear/lateral/angular` 를 `[-profile.decel, effective_accel_cap]` 범위로 clamp — jerk-limited S-curve 연속성 유지.
- **감속 cap 제외**: `profile.linear_decel / angular_decel` 그대로 유지 — 브레이크는 BMS 출력과 무관하게 항상 가능해야 안전. 회생 제동 CCL 제약은 현재 단일 accel 필드 MotionEnvelope 스키마로 표현 불가 — TASK-104 후속에서 스키마 확장 여지 (`max_regen_accel` 분리 필드 고려).
- **velocity_factor 이중 적용**: (1) `target_eff = target.scaled(factor)` 로 ramp 가 자연스러운 경로로 수렴, (2) `effective_max_* = profile.max_* × factor` 로 `clamp_speed` 천장에도 반영. MotionEnvelope::min 이 `[0,1]` 보장 + `sanitize_velocity_factor` (NaN/음수→0, >1→1) 이중 방어.
- **jerk 무관**: motor/load mechanical 특성이라 envelope 와 독립. `envelope_preserves_jerk_limit` 로 가드.
- **Dead-zone vs effective max 상호작용**: envelope 이 `max_speed` 를 `min_speed` 아래로 끌어내리는 케이스에서 `clamp_speed` 의 `debug_assert!(min <= max)` 가 트립되지 않도록 `lin_min = lin_min.min(effective_max_linear)` 패턴으로 dead-zone 을 effective 천장까지만 사용. `envelope_full_stop_with_nonzero_target_honours_dead_zone` 로 regression guard.
- **Fail-safe**: `sanitize_accel_cap` (NaN/음수→0) + `sanitize_velocity_factor` (NaN/음수→0, >1→1). `MotionEnvelope::UNRESTRICTED` 는 identity, 모든 accel 은 `+INFINITY`, factor=1.0 이라 profile 유지.
- **RobotRuntime 결선**: `RobotRuntime::tick_with_envelope(delta_ms, envelope)` 신규 — `tick(delta_ms)` 는 UNRESTRICTED delegate. Navigating 분기에서 `shaper.shape(...)` → `shaper.shape_with_envelope(...)` 로 교체. Emergency/Critical short-circuit 은 envelope 과 독립 (early-return 보존, 빠른 정지 unaffected). regression guard `envelope_does_not_delay_emergency_stop`.
- **control_thread 결선**: `control_thread::spawn` 시그니처에 `health_state: SharedHealthState` 파라미터 추가. `control_loop` 가 매 tick `health_state.envelope()` 을 `Copy` 읽기로 가져와 `runtime.tick_with_envelope(delta_ms, envelope)` 에 전달. 섹션 주석 번호 4~7 → 5~8 로 밀어 envelope 샘플 step 과 일관 유지. `RobotProcess::spawn` 이 `safety_handle.health_state.clone()` 을 `control_thread::spawn` 에 연결.
- **Integration smoke test** (`control_thread::envelope_flows_into_control_loop`): spawn 후 Initialize + StartNavigation 명령 전에 `health_state.set_envelope(MotionEnvelope::FULL_STOP)` 를 적용하고, 이후 200ms 내 `RuntimeEvent::PositionUpdated.velocity` 가 `< 1e-6` 임을 검증. `SharedHealthState::envelope()` 이 control loop 에서 매 tick 읽히는 path 를 end-to-end 로 guard.

**추가 발견 (Human 질문으로 발굴)**:

- **브레이크 전원 유형 (off/on) 미모델링**: fail-safe (spring-engaged, power-released) vs power-engaged 브레이크 power-logic 옵션이 현재 Rust 코드에 없음. 현장 관례도 설치 형태(내장 / 외장 / 없음) 구분만 있고 전원 로직 구분 없음. `DriveProfile.linear_decel` 은 감속도 값일 뿐 하드웨어 브레이크 engage/release 채널 없음. E-Stop 시에도 `VelocityCommand::ZERO` + `shaper.stop()` — software 만. Step 8 범위와 직교 — VelocityShaper 는 software velocity command 계층. **MS-010 신규 TASK `TASK-089 §B — BrakePort + power-logic 옵션` 로 분리**, TASK-103 완료 후 착수.

**결과**: probe-robot 332 → 354 tests (+22), probe-runtime 34 → 35 tests (+1), workspace 1135 → **1158 tests (+23), 0 failed, clippy 0 errors, fmt 적용**.

### Phase H — 통합 테스트 ✅ (Step 9, 세션 #036)

**본 구현**:

- `core/probe-tests/src/safety_bms_integration.rs` 신규 — 4 cross-crate 통합 시나리오. `probe-device` (BMS/Contactor enum + flags) + `probe-robot` (snapshot / health / envelope / grade) + `probe-runtime` (safety_thread spawn + `SafetyInputs` snapshot 채널) 을 end-to-end 로 결선. `probe-tests/Cargo.toml` 에 `probe-device` + `probe-runtime` 신규 의존성 추가.
- **`SafetyTestRig` 하네스**: `SafetyThreadHandle` + `ShutdownSignal` 을 묶어 `Drop` 에서 자동 shutdown + join — 테스트 panic 시에도 thread leak 없음. `inputs()` / `handle()` accessor 로 snapshot 주입과 출력 관측을 분리.
- **`wait_until(pred, msg)` 폴링**: 2ms × 100 iterations (200ms 예산) 로 safety 루프 20 주기분의 스케줄러 jitter 내성. timeout 시 어떤 수렴이 실패했는지 msg 로 surface.
- **synthetic timestamp 기반 stagnation**: `ChargeProgressMonitor::update` 가 `battery.timestamp_ms` 를 "now" 로 사용하는 점을 이용해 `(ts=0, Charging) → 30ms settlement → (ts=300_000, Charging)` 로 5분 stagnation window 를 2 tick 안에 재생. config 축소 없이 프로덕션 기본값 (300_000ms) 그대로 검증.
- **초기 envelope trap 회피**: 첫 publish 이전에는 `SharedHealthState` 가 `MotionEnvelope::UNRESTRICTED` (max_linear_accel = ∞, factor = 1.0). `velocity_factor ≈ 1.0` 만으로 wait 하면 초기 UNRESTRICTED 에 걸려서 baseline assertion 이 ∞ 값에 부딪힘 — baseline wait 조건에 `max_linear_accel - DEFAULT_MAX_LINEAR_ACCEL` 의 finite-값 pin 을 추가해 `PowerEnvelope` 이 실제 한 번 이상 돌았음을 보장.

**4 시나리오 assertion 맵**:

| # | 시나리오 | Drive | 핵심 검증 |
|---|---------|-------|----------|
| 1 | battery drain | SoC `0.50 → 0.12 → 0.05` | grade `None → Warning → Danger`, envelope factor `1.0 → 0.8 → 0.5` (accel cap 도 동시 축소), `ChargeDemand` ladder 동반, thermal/service 축 비오염 |
| 2 | charge stagnation | `(ts=0, Charging, 0.50) → (ts=300_000, Charging, 0.50)` | `ServiceDemand::ChargerNotProgressing` + grade `Warning` (worst-wins), `ChargeDemand::None` (SoC 건강) / `ThermalDemand::None` (25 °C) 유지 — routing 분리 |
| 3 | charge contactor Closed | `set_contactor_status(charge=Closed)` | grade `Emergency` (interlock), `HealthDemand::NONE` + envelope factor 1.0 — interlock 은 AlarmGrade 전용 경로임을 증명 |
| 4 | ThermalRunaway flag | `BmsProtectionFlags::THERMAL_RUNAWAY` + 25 °C | grade `Critical`, `ThermalDemand::Evacuate`, `service != ChargerNotProgressing && service != ProtectionTripped` — `ServiceDemand::from_signals` routing rule 고정 |

**추가 발견**:

- **워크스페이스 clippy drift (Rust/clippy 1.94.0 대응 필요)**: `cargo clippy --workspace --all-targets -- -D warnings` 실행 시 develop 브랜치 baseline 에 이미 **~70건의 pre-existing clippy 에러** (float_cmp on `assert_eq!(f, 0.0)`, doc_markdown `SoC`/`base_link`/`VelocityCommand` 등, too_many_lines, manual_range_contains, single_char_names). 내 신규 `safety_bms_integration.rs` 는 0 error. 이 drift 는 toolchain 업그레이드 후 후속 세션에서 일괄 cleanup TASK 로 분리 필요 (가칭 `TASK-clippy-drift-1.94`).
- 프로덕션 default `ChargeProgressConfig::stagnation_window_ms = 300_000` 을 축소 없이 시험할 수 있다는 점이 설계의 testability 입증 — `timestamp_ms` 가 호출자-주입 "now" 라는 의도된 선택이 통합 테스트에서 실증.

**결과**: workspace 1158 → **1162 tests (+4), 0 failed, fmt clean**. 신규 파일 clippy 0 error. 10× 반복 실행 플래키 0회.

### Phase I — 문서/상태 동기화 ✅ (Step 10, 세션 #037)

**본 구현**:

- `TASK-103.md` (이 문서) 상태 `In Progress (9/10)` → `Review (10/10)`. 세션 #037 추가. Phase I ✅ 기록 + 실제 산출물 섹션으로 "산출물 (예상)" 갱신.
- `TASK-101.md` 에 **Amendment 2026-04-18 (#032)** 박스 추가 — `discharge_current_limit_a` / `charge_current_limit_a` Option<f32> 필드 + `BmsCapability::CurrentLimitReporting` (12개째) + `validate_for_capabilities` 연동 + 8 신규 tests. 근거: TASK-103 PowerEnvelope 의 DCL-first 경로 구현 요구.
- `task_registry.md` TASK-103 비고 갱신 — "Step 8/10 완료" → "Step 9~10 완료 + Review 대기", 상태 `In Progress` → `Review`.
- `MS-004_Robot_Control_Enrichment.md` Phase 5 표 TASK-103 `(7/10)` → `Review (10/10)`. 누적 테스트 574 (Phase 4 시점) → **1162 (현행)** 로 Milestone 본문 주석 갱신 + MS-004 전반 진행 반영.
- `ADR-005` **Amendment 2026-04-18 (post-TASK-103)** 추가 (2차 amendment) — 파이프라인 다이어그램을 `planner → safety_limit.apply() → VelocityShaper(+MotionEnvelope) → Motor → FK → Localization` 로 갱신. MotionEnvelope 을 **직교 축** (BMS 출력 한계 기반 `max_accel` + `velocity_factor`) 으로 정의 — SafetySpeedLimit (AlarmGrade 기반, commanded velocity clamp) 과 독립 조합. 본질 결정 + 트리거 매핑 상세는 TASK-103.md (이 문서) 참조.
- `project_state.md` 활성 Task `In Progress (9/10)` → `Review (10/10, Human 리뷰 대기)`. 테스트 1162 유지 (Step 10 은 문서 전용). 다음 시작점 1순위 재정렬: TASK-103 Human 리뷰 → Done 처리 → TASK-clippy-drift-1.94 착수 → TASK-100 / TASK-014.
- `my_state.md` — #037 row 추가 + 다음 시작점 갱신.
- `session_2026-04-18_009.md` (#037) 신규 세션 로그 — Step 10 작업 항목 + 변경 파일 + Human 결정 기록.

**Step 10 범위 외 (후속)**:

- ADR-013 Amendment 2026-04-18 은 TASK-101 (#030) 에서 이미 등록 완료 — TASK-103 Step 10 범위 아님.
- ADR-016 (별도 ADR — MotionEnvelope 독립 문서화) 은 현재 필요 없음 결론. TASK-103 essence + ADR-005 Amendment 조합으로 충분. 미래에 MotionEnvelope 가 BMS 외 출처 (fleet-wide coordination, external brake 등) 에서도 주입되는 시점에 승격 검토.
- `safety/` 폴더 전환 (Phase E 예상) 은 **미이행** — 실제 구현 규모가 단일 `safety.rs` 유지로 충분했음. 산출물 섹션 갱신으로 문서 정합성 회복.

---

## 산출물 (실제 — 세션 #037 갱신)

### 신규 파일

**probe-robot (루트 모듈 6종)** — `safety/` 폴더 전환은 미이행, 전부 루트 모듈로 구현:

- `core/probe-robot/src/snapshot.rs` — `BatteryStatus` + `ContactorBankStatus` (safety-oriented lean DTO, BmsSnapshot/ContactorSnapshot 을 실명으로 리네이밍)
- `core/probe-robot/src/envelope.rs` — `MotionEnvelope` (max_linear_accel + max_angular_accel + velocity_factor, UNRESTRICTED / FULL_STOP 상수)
- `core/probe-robot/src/mapping.rs` — `bms_protection_to_grade` + `contactor_protection_to_grade` + `contactor_state_to_grade` + `check_interlocks` (3 rules) + `InterlockViolation` enum
- `core/probe-robot/src/power_envelope.rs` — `DerateTable` (SoC × Temp lookup) + `PowerEnvelope` (DCL-first / table fallback) + `PowerEnvelopeConfig`
- `core/probe-robot/src/charge_progress.rs` — `ChargeProgressMonitor` stateful + `ChargeProgressFault` (SocStagnant / NoCurrentFlow) + 95% CV suppression
- `core/probe-robot/src/health.rs` — `HealthDemand` + `ChargeDemand` / `ThermalDemand` / `ServiceDemand` (3축 × 4단계) + `SocThresholds` + `HealthDemand::from_signals`

**probe-tests**:

- `core/probe-tests/src/safety_bms_integration.rs` — 4 cross-crate 통합 시나리오 + `SafetyTestRig` + `wait_until`

### 수정 파일

- `core/probe-device/src/bms/{types,stub,mod}.rs` — DCL/CCL 필드 + `CURRENT_LIMIT_REPORTING` capability (12개째) + validate 연동 + idle_frame 기본값 (TASK-101 amendment)
- `core/probe-robot/src/safety.rs` — `SafetyMonitor::check` 시그니처 교체 (`&BatteryStatus, &ContactorBankStatus, estop_active`), `SocBand` hysteresis, worst-wins 집계, band-width validation. **단일 파일 유지** (폴더 전환 미이행)
- `core/probe-robot/src/motion.rs` — `shape_with_envelope(target, envelope, dt)` + `shape()` UNRESTRICTED delegate. 가속 cap 만 envelope 적용 (decel 유지). velocity_factor 이중 적용. jerk 무관. dead-zone vs effective max 상호작용 해소
- `core/probe-robot/src/runtime.rs` — `tick_with_envelope(delta_ms, envelope)` + `tick()` UNRESTRICTED delegate. Navigating 분기 `shape_with_envelope` 로 교체. Emergency/Critical short-circuit 은 envelope 과 독립. `battery_status()` 헬퍼
- `core/probe-robot/src/lib.rs` — 6 신규 모듈 등록 + re-export (`SocThresholds`, `BmsProtectionFlags`, `ChargeState`, `ContactorState`)
- `core/probe-runtime/src/safety_thread.rs` — `SafetyInputs` 에 `Mutex<BatteryStatus>` + `Mutex<ContactorBankStatus>` snapshot 채널. `SafetyThreadConfig` 에 `power_envelope` / `charge_progress` / `soc_thresholds` 추가. 3 monitor 구동 + worst-wins alarm + demand 조립. panic 가드 FULL_STOP envelope 추가
- `core/probe-runtime/src/thread.rs` — `SharedHealthState` 신설 (`Mutex<MotionEnvelope>` + `Mutex<HealthDemand>`, setter/getter, Clone, Default)
- `core/probe-runtime/src/control_thread.rs` — `spawn(...)` 시그니처에 `health_state: SharedHealthState` 파라미터 추가. 매 tick `health_state.envelope()` → `runtime.tick_with_envelope`
- `core/probe-runtime/src/process.rs` — `RobotProcess::spawn` 이 `safety_handle.health_state.clone()` 을 `control_thread::spawn` 에 연결
- `core/probe-tests/Cargo.toml` + `src/lib.rs` — `probe-device` + `probe-runtime` dev-dep 추가 + `safety_bms_integration` 모듈 등록

### 문서 갱신 (세션 #037)

- `.cowork/04_implementation/tasks/TASK-101.md` — Amendment 2026-04-18 (#032) 박스
- `.cowork/04_implementation/tasks/TASK-103.md` — 이 문서 (Phase I ✅ + 실제 산출물)
- `.cowork/04_implementation/task_registry.md` — TASK-103 상태 Review + 비고 갱신
- `.cowork/04_implementation/milestones/MS-004_Robot_Control_Enrichment.md` — Phase 5 TASK-103 Review, 누적 테스트 갱신
- `.cowork/03_design_artifacts/adrs/ADR-005_Safety_Speed_Limit_ISO3691-4.md` — Amendment 2026-04-18 (post-TASK-103) 2차 amendment
- `.cowork/06_evolution/project_state.md` + `members/lim8603/workspace/my_state.md` — 세션 결과 동기화
- `.cowork/members/lim8603/workspace/session_logs/session_2026-04-18_009.md` — #037 세션 로그 신규

> **Note**: 세션 #037 후반부에 추가된 변경 (risk_register.md RSK-009/010/011 승격, BmsPort / BmsTelemetry doc 의 timestamp clock source 규약, task_registry TASK-104 spec input 메모, TASK-103 §R 신규 등록) 은 아래 **§ Post-Implementation Review Findings** 섹션에서 상세 정리. 본 "문서 갱신" 리스트는 Step 10 전반부 (문서 동기화) 범위만 열거한다.

---

## 테스트 계획 (예상 70~90 건)

| 모듈 | 테스트 수 | 주 범위 |
|------|----------|--------|
| BmsTelemetry amendment | 4 | DCL/CCL validate, capability-gated |
| BmsSnapshot / ContactorSnapshot | 8 | 변환, 선호 SoC, max_cell_temp |
| HealthDemand | 6 | 변형 생성, 직렬화 가능성 |
| MotionEnvelope | 4 | no-restriction 기본, min 합성 |
| mapping (BMS/Contactor) | 12 | flag별 등급 매핑, 미설정 시 None |
| InterlockRules | 6 | 3 룰 개별 + 조합 |
| DerateTable | 10 | 모든 구간 + 경계값 |
| PowerEnvelope | 6 | DCL 우선, fallback, envelope 생성 |
| ChargeProgressMonitor | 12 | 진입/해제/stagnation/nocurrent/suppression/reset |
| SafetyMonitor (리팩터) | 10 | 기존 회귀 + snapshot 입력 + hysteresis |
| safety_thread 통합 | 4 | snapshot 업데이트 → grade/envelope/demand 반영 |
| 통합 (probe-tests) | 4 | 위 4 시나리오 |

**총 예상**: ~86 tests (988 → ~1074)

---

## 리스크 / 주의

- **회귀 리스크**: SafetyMonitor::check(f64) → check(Snapshot) 교체 시 safety_thread 입력 경로 전체 재배선. 기존 safety 관련 테스트 유지 + 회귀 커버리지 우선.
- **arc-swap 도입 여부**: workspace 의존 추가. `Arc<Mutex<Option<T>>>` 대체 가능하면 보류. Tick 10ms × 읽기만 → lock contention 미미, Mutex 로 충분할 가능성.
- **파일 재구성**: `safety.rs` (578 줄) → `safety/` 디렉토리. 기존 커밋 히스토리 파편화 주의 — rename 먼저 commit 후 내용 변경 분리 가능.
- **BmsChargeState::allows_motion() 신설 필요**: TASK-101 에서 언급됐으나 미구현 — 이 TASK 내에서 추가.

---

## Post-Implementation Review Findings (세션 #037)

> TASK-103 Review 준비 중 식별된 open items. 각 항목은 **Landing** 에 따라 (a) 이 세션 내 즉시 해결, (b) 프로젝트 level risk 로 승격 (`risk_register.md`), (c) 후속 TASK 로 이월, (d) tech debt (knowledge_base.md), (e) 후속 Task spec input 중 하나로 귀속된다. Landing 이 명시된 항목만 Review Findings 에 남기고, 애매한 항목은 등록하지 않는다.

### Findings 목록

| ID | 요약 | 심각도 | Landing | 상태 |
|----|------|-------|---------|------|
| RV-103-01 | Thermal safety grade 가 BMS flag 에 100% 의존 — 온도 연속값 기반 grade 없음 | High | **Resolved (2026-04-23 #048)** — ADR-005 Amendment #3 + TASK-125 Done. `SafetyMonitor::classify_thermal` 가 `battery.max_cell_temp_c` 연속값 직접 판정 + worst-wins 독립 bump, UI-설정 가능 임계값 (배터리 모델별 튜닝). Q6 Human 재정의 반영 — sensor fault 판정은 NaN/Inf 만, "데이터 부재" 는 driver 책임 경계 (serial 간헐 패킷 손실 흡수). 통합 회귀 `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` 10× flake-free. RSK-009 Closed | Resolved |
| RV-103-02 | 정상 충전 세션에서 charge contactor Closed → 항상 `AlarmGrade::Emergency` 표면화, 관제 UI 오탐 가능 | High | RSK-010 승격 + TASK-104 spec input | Open (Scheduled) |
| RV-103-03 | `BAND_HYSTERESIS_DELTA=0.03` 고정 — LiFePO4 / NMC 케미스트리별 튜닝 불가 | Medium | tech debt (`knowledge_base.md` §기술적 인사이트 #2) — **trigger: `TASK-089 §B` (MS-010) 또는 실 BMS driver 통합 TASK 착수 시 첫 LiFePO4 팩 통합 단계** | Deferred |
| RV-103-04 | `SharedHealthState` Mutex — control_thread RT 승격 시 priority inversion 가능 | Medium | tech debt (`knowledge_base.md` §기술적 인사이트 #3) — **trigger: `TASK-099` (AlgoThread → tokio) 착수 시** | Deferred |
| RV-103-05 | Fleet adapter consistent health snapshot 불가 — `SharedSafetyState`(grade) + `SharedHealthState`(envelope/demand) 3 API 분산 read 시 race | Medium | RSK-011 승격 + MS-005 설계 input | Open (Scheduled) |
| RV-103-06 | probe-tests 통합 시나리오 4건만 — recovery / multi-axis mix / thermal ladder 부재 | Medium | **Resolved (2026-04-23 #049)** — TASK-103 §R Done. 4 신규 시나리오 추가: S-6 (SoC recovery hysteresis upward 5-step ladder) / S-7 (Critical → Emergency → Danger → Warning ladder-down, TASK-125 continuous thermal path 유지 증명) / S-8 (axis independence — CALIBRATION_INVALID + stagnation 동시) / S-9 (BatteryStateBlocksMotion release PreCharging → Idle). `climb` closure → module-level `converge_to(rig, grade, demand_pred, note)` helper 승격 (scenario 5 cross-ref). workspace 1209 → 1213 tests. 각 신규 시나리오 10× flake-free. clippy 0 / fmt clean | **Resolved** |
| RV-103-07 | `SafetyMonitor::check(&mut self)` SoC band latch — multi-caller race 위험 (doc 경고만) | Low | **즉시 해결** — `SafetyMonitor` 에 `#[cfg(debug_assertions)] first_caller_thread_id` field + lazy capture + `debug_assert_eq` guard 추가 + `knowledge_base.md` §효과적이었던 패턴 #1 등록 | **Resolved (세션 #037)** |
| RV-103-08 | `battery.timestamp_ms` 기반 `ChargeProgressMonitor::update` now() — driver clock source 규약 doc 부재 | Low | **즉시 해결** — BmsPort + BmsTelemetry doc 보완 | **Resolved (세션 #037)** |
| RV-103-09 | HealthDemand publish rate "1~5Hz" (Q5+Q8) 은 네트워크 publishing 계층 미구현 — TASK-104 Fleet spec 에서 rate throttling 의무 명시 필요 | Low | TASK-104 spec input (task_registry 비고에 메모) | **Resolved (세션 #037)** — spec input 등록 |

### 상태 코드

- `Open (Scheduled)` — 승격/후속 TASK 지정됨, 해당 landing 에서 처리
- `Open (Backlog)` — backlog 등록, 우선순위 미정
- `Deferred` — tech debt 로 `knowledge_base.md` 에 등록, 재검토 시점 trigger 확정 시 재분류
- `Resolved` — 이 세션 내 해결 (즉시 해결 이력 참조)

### 즉시 해결 이력 (세션 #037)

- **RV-103-07 Resolved** (§5 리뷰 중 승격): `core/probe-robot/src/safety.rs` 의 `SafetyMonitor` 에 `#[cfg(debug_assertions)] first_caller_thread_id: Option<std::thread::ThreadId>` 필드 추가 + `check()` 진입 시 lazy capture / `debug_assert_eq` guard. Debug 빌드에서 두 번째 스레드의 호출 시 즉시 panic (SoC band 교란 방지), release 빌드 제로 오버헤드. 단일 thread ownership 불변식이 이제 코드로 pin 됨. 재사용 가능 패턴은 `knowledge_base.md` §효과적이었던 패턴 #1 에 등록.
- **RV-103-08 Resolved**: `core/probe-device/src/bms/types.rs` 의 `BmsTelemetry::timestamp_ms` 필드 doc 에 "driver 는 publish 시점 local monotonic clock (예: `std::time::Instant` 기반) 으로 timestamp 설정. BMS IC 자체 clock 사용 금지 — drift / power-cycle 후 jump 로 ChargeProgressMonitor 의 시간축 판정이 교란됨" 규약 추가. `BmsPort` trait doc 에도 "Timestamp clock source" 규약 언급.
- **RV-103-09 Resolved (partial)**: 이 세션은 새 문서 작성 범위가 아니므로, `task_registry.md` 의 TASK-104 row 비고에 "HealthDemand publish rate 1~5 Hz throttling 의무 — TASK-103 RV-103-09 input" 메모 추가. TASK-104 실행 문서 작성 시 이 의무를 spec 에 반영.

### 승격 상세 (risk_register.md)

| 신규 RSK ID | 원 RV ID | 제목 | 카테고리 | 등급 | 처리 일정 |
|------------|----------|------|---------|------|----------|
| RSK-009 | RV-103-01 | Thermal safety grade 의 BMS IC 품질 종속성 — 저품질 BMS 시 safety weakest link | 기술 | High | **단기 — `TASK-clippy-drift-1.94` 다음 세션** (ADR-005 Amendment #3) |
| RSK-010 | RV-103-02 | 충전 세션 중 Emergency alarm UI 오탐 — presentation 계층 contract 부재 | 기술 | Medium | TASK-104 착수 시 (MS-005) |
| RSK-011 | RV-103-05 | Fleet-facing 로봇 health snapshot consistency — multi-mutex race 가능성 | 기술 | Low | MS-005 TASK-044 설계 시 |

### 운영 규약

- 신규 findings 가 발견되면 동일 섹션에 `RV-103-NN` 번호로 append — Landing 이 정해지기 전까지는 등록하지 않음 (미정 open item 누적 방지).
- `Deferred` 상태 항목은 trigger (예: TASK-099 착수, 현장 피드백 수집) 가 발생하면 `knowledge_base.md` 본문에서 다시 끌어와 재분류.
- `Open (Scheduled)` 항목의 landing TASK / ADR 이 실제 수행되면 해당 문서에서 본 섹션을 back-link 하고 상태를 `Resolved` 로 갱신.

---

## 스텝

| 스텝 | 제목 | 상태 |
|---|---|---|
| §R | Safety Integration Test Scenarios 확장 | Done (#049) |
| §S | Safety Integration: Brake Binding | Done (#065) |

---

## §R — Safety Integration Test Scenarios 확장 (옛 번호 `TASK-103R`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-103 §R |
| 관련 Milestone | MS-004 (Phase 5 시스템 인프라 보강) |
| 관련 ADR | ADR-005 본문 · ADR-005 Amendment #2 · ADR-005 Amendment #3 (TASK-125 수반) |
| 관련 Risk | TASK-103 RV-103-06 Landing |
| 관련 Intent | INT-003 |
| 담당 | Sage (통합 테스트) |
| 상태 | **Done (2026-04-23 #049)** |
| 시작일 | 2026-04-23 (#049) |
| 완료일 | 2026-04-23 (#049) |
| 의존 | TASK-103 (Done) · TASK-125 (Done — thermal ladder 선점) |
| 후속 의존자 | MS-005 통합 E2E 테스트 (Fleet 경계 포함) 는 별도 TASK, 본 TASK 는 Safety 단독 integration 커버리지만 담당 |

---

### 의도

TASK-103 Review (세션 #037) 에서 식별된 **RV-103-06** — 당시 probe-tests 통합 시나리오 4건만 존재, 얕은 커버리지 — 을 해소한다. `core/probe-tests/src/safety_bms_integration.rs` 에 다음 4개 시나리오를 추가하여 recovery / Critical→Emergency / axis 독립 / state release 경로를 증명한다.

**본 TASK 는 Safety 단독 integration 커버리지**. Fleet 배정/통신 경로와의 통합 E2E 는 MS-005 의 TASK-051 (Fleet Server E2E) 영역이며 본 TASK 범위 밖이다.

---

### 본질 결정 (Human 승인, 2026-04-23 #049)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** Scope | **S-6/S-7/S-8/S-9 4건**. 원 TASK-103 §R scope (a~e) 중 (c) "thermal 연속 ladder" 는 TASK-125 Phase D 의 `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` 로 선점 완료 — 본 TASK 에서는 추가 ladder 안 만듦, cross-reference 만 유지 | TASK-125 Phase D 가 flag 미발동 thermal ladder (25→47→52→57→62°C) 로 RSK-009 회귀를 이미 커버. 동일 주제 중복 회피 |
| **Q2** Critical→Emergency 이행 semantic | **ladder-down 자동 복구** (현 pure mapping, latch 아님). `THERMAL_RUNAWAY` flag clear 시 Critical 해제 → 여전히 `max_cell_temp=65°C` 면 TASK-125 독립 경로가 Emergency 유지 → 냉각에 따라 Danger → Warning → None ladder-down | `AlarmGrade` enum doc ([types.rs:227-232](../../../core/probe-robot/src/types.rs#L227-L232)) — Emergency 는 "recoverable once triggering condition clears", Critical 은 "NOT automatically recoverable, higher priority than Emergency so `highest_grade()` does not let Emergency clear mask Critical". `check()` 매 tick pure mapping 이라 flag clear 즉시 반영 |
| **Q3** S-8 multi-axis mix semantic | **현 `ServiceDemand` 우선순위 유지 — `ChargerNotProgressing > CalibrationInvalid` ([health.rs:373-375](../../../core/probe-robot/src/health.rs#L373-L375))**. code 수정 **없음**. S-8 assertion 은 **axis 독립성 검증** 으로 재정의: `CALIBRATION_INVALID` flag + 5분 stagnation 동시 → `AlarmGrade=Warning` (calibration 경로) + `ServiceDemand=ChargerNotProgressing` (stagnation 경로) 동시 surface, 두 축 독립 | `CalibrationInvalid` 는 이미 AlarmGrade=Warning 으로 별도 surface 됨. ServiceDemand 에서도 우선순위를 얻으면 중복. 충전 경로 막힘은 unrecoverable resource exhaustion 이므로 fleet dispatch 우선순위가 더 명확. TASK-125 Phase D 의 axis 독립성 검증 패턴 재사용 |
| **Q4** S-9 tick latency 검증 정밀도 | **기존 `wait_until` polling 재사용**. "결국 풀린다" (deadlock 아님) 만 증명. tick-accurate latency 측정은 본 TASK 범위 밖 | S-9 본질은 `BatteryStateBlocksMotion` rule 의 release gating 증명, 아니라 tick 타이밍 회귀. tick latency 는 MS-005 통합 성능 테스트 영역 |
| **Q5** 파일 배치 | **기존 `safety_bms_integration.rs` 에 append**. 현 5 scenarios + 4 신규 = 9 scenarios, ~700 LOC | 전 시나리오가 `SafetyTestRig` + `wait_until` + `discharging_at_soc` / `charging_at` fixture 공유. 분리 시 helper 중복 또는 별도 mod 분리 필요 — 이득 < 비용 |
| **Q6** `climb` helper rename | **`climb` → `converge_to(rig, grade, demand, max_ticks)`** (방향 중립 naming). S-6 (SoC 상승 → grade 하강) 에도 재사용 가능 | TASK-125 Phase D 의 `climb` 은 상승 수렴 뉘앙스라 S-6 ladder-down 에 부적합. 수렴 대기가 본질. rename 범위 = scenario 5 (1 호출지) + S-6/7 신규 |
| **Q7** 검증 기준 | +4 통합 시나리오 → workspace 1209 → **1213 tests**. 10× flake-free. clippy 0 warnings 유지 (Appendix C.8 regression-gate). fmt clean. 코드 변경 없으므로 단위 테스트 증가 없음 | TASK-125 Phase D 선례. integration 시나리오 당 10× repeat (`cargo test <name> -- --test-threads=1` × 10) flake-free |

---

### 시나리오 상세

#### S-6 — `scenario_soc_recovery_hysteresis_upward`
- **원 scope**: (a) SoC recovery hysteresis upward transition
- **흐름**: `SoC` 0.05 (Danger) → 0.18 → 0.22 → 0.30 (None) ladder-up
- **검증**: 3pp hysteresis (Caution 20↔23%, Warning 15↔18%) 로 Danger → Warning → Caution → None 로 단계적 하강. **낙관적 early-release 방지** — 임계 바로 위에서 상승 중단 시 이전 등급 유지
- **helper**: `converge_to` 재사용

#### S-7 — `scenario_critical_releases_to_emergency_on_flag_clear`
- **원 scope**: (b) Critical→Emergency 이행 (THERMAL_RUNAWAY 해제)
- **흐름 (4-step ladder-down)**:
  | 시점 | `max_cell_temp` | `THERMAL_RUNAWAY` flag | 기대 grade |
  |------|-----------------|----------------------|----------|
  | t0 | 65°C | assert | Critical (worst-wins — Emergency mask 못 함) |
  | t1 | 65°C | clear | **Emergency** (TASK-125 독립 경로 60°C 초과) |
  | t2 | 55°C | — | Danger |
  | t3 | 48°C | — | Warning (2°C hysteresis 유지, 50°C - 2 = 48°C) |
- **검증**: Critical 해제 후 thermal 독립 경로 ladder-down 이 정상 작동 (TASK-125 효과 증명). flag-only 의존이던 과거 회귀 방지

#### S-8 — `scenario_multi_axis_mix_calibration_and_charger_not_progressing`
- **원 scope**: (d) multi-axis mix
- **흐름**: `BmsProtectionFlags::CALIBRATION_INVALID` 상태로 5분 charge stagnation (timestamp_ms += 300_000)
- **검증 (axis 독립)**:
  - `AlarmGrade = Warning` (CALIBRATION_INVALID 가 BMS flag → Warning 경로)
  - `ServiceDemand = ChargerNotProgressing` (stagnation 경로, 현 우선순위 > CalibrationInvalid)
  - ThermalDemand = None, ChargeDemand = None (오염 금지)
  - 두 축이 **동시 surface** 되는지가 핵심 — 한 축이 다른 축을 mask 하지 않음

#### S-9 — `scenario_battery_state_blocks_motion_release_timing`
- **원 scope**: (e) `BatteryStateBlocksMotion` 해제 타이밍
- **흐름**: `ChargeState::PreCharging` → motion factor 0 검증 → `ChargeState::Idle` 전환 → factor 복원 검증
- **검증**: `BatteryStateBlocksMotion` rule (`PreCharging|Balancing|Fault` 시 motion 금지) 이 **state 전환 후 release 됨** (`wait_until` deadlock 아님 증명). factor 복원 타이밍은 tick 수 측정 아닌 convergence 만

---

### Phase 구성

| Phase | 내용 | 예상 산출물 | 상태 |
|-------|------|----------|------|
| **A** | Essence Q1~Q7 Human 승인 + TASK-103.md 신규 + task_registry 상태 전이 | TASK-103.md, task_registry, MS-004, project_state, my_state, session log | **Done (2026-04-23 #049)** |
| ~~B~~ | ~~(Q3 결정 → code 필요 시) ServiceDemand 우선순위 조정~~ | ~~code~~ | **N/A — Q3 (b) 현 구현 유지로 code 수정 없음** |
| **C** | S-6 / S-7 / S-8 / S-9 4 시나리오 구현 + `climb` → `converge_to` module-level helper 승격 + scenario 5 refactor | `safety_bms_integration.rs` (+module doc 9 scenarios, +converge_to helper, scenario 5 closure → `step` + 모듈 helper 호출, +4 신규 tests). clippy 3 `doc_markdown` errors 수정 (``SoC``, ``BatteryStateBlocksMotion`` backtick). workspace 1209 → **1213 tests**, 각 신규 시나리오 10× flake-free, clippy 0 / fmt clean | **Done (2026-04-23 #049)** |
| **D** | 문서 sync — TASK-103 RV-103-06 Resolved, task_registry TASK-103 §R Done, MS-004 milestone, project_state, my_state, session log | TASK-103.md RV-103-06 Resolved 박스, task_registry + MS-004 Done 전이, project_state + my_state sync, session log Step 3 추가 | **Done (2026-04-23 #049)** |

---

### 검증 기준

- ✅ `cargo test -p probe-tests` — 9 scenarios 전체 pass (54 tests in probe-tests package)
- ✅ `cargo test --workspace` — 1209 → **1213 tests** (+4)
- ✅ 각 신규 시나리오 10× repeat (bash `for` loop over `cargo test`) flake-free — 각 iteration `4 passed; 0 failed`
- ✅ `cargo clippy --workspace --all-targets -- -D warnings` — 0 warnings (Appendix C.8 regression-gate 유지)
- ✅ `cargo fmt --all -- --check` — clean

---

### 리스크 / 주의사항

1. **`converge_to` rename 이 TASK-125 scenario 5 호출지 회귀 유발 가능성** — rename 범위 = scenario 5 `climb` 호출 1곳 + S-6/7 신규. Phase C 커밋 시 scenario 5 회귀 10× 재확인
2. **S-7 의 t3 (2°C hysteresis) assertion 이 TASK-125 `set_thermal_thresholds` 기본값 50/55/60 에 의존** — SafetyMonitor 생성 후 threshold 조정 없이 default 사용. 조정 시 test hard-coded 온도 동기화 필요
3. **S-9 의 safety_thread 10ms tick + `CONVERGE_TIMEOUT=200ms` budget 충분성** — `BatteryStateBlocksMotion` 해제는 1 tick 안에 반영되는 pure function mapping. 기존 4 scenarios baseline 과 동일 budget 으로 안전
4. **Q3 (b) 결정의 ADR 등재 여부** — `ServiceDemand` 우선순위는 `health.rs` 내 `Ord` derive + 3 unit test 로 이미 확정되어 있고 본 TASK 가 이를 **변경하지 않음** — 기존 결정의 assertion 일 뿐 새 결정 아님. ADR 등재 불필요

---

## §S — Safety Integration: Brake Binding (옛 번호 `TASK-103S`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-103 §S |
| Milestone | MS-010 (Safety 통합) |
| Intent | INT-003 |
| 담당 | Forge |
| 상태 | **Done (2026-06-24 #065)** |
| 선행 | TASK-089 §B (BrakePort), TASK-107 (AlarmGrade 발행) |
| 관련 ADR | ADR-005 (MotionEnvelope/Safety), ADR-012 (2-Layer Device), ADR-006 |

### 목표

E-Stop / `AlarmGrade::Emergency·Critical` → `BrakePort::set_desired_state(Engaged)` 안전 결선.
브레이크 고장(transition timeout)을 worst-wins alarm grade 로 되먹임.

### Essence (Human 승인)

- **결선 위치 = SafetyThread 내부** (별도 consumer 대비 최저 지연, 단일 진실원). 2지선다 승인.

### 산출물

- `core/probe-runtime/src/brake_binding.rs` 신규 — `BrakeBinding`(Arc<dyn BrakePort>) + 순수 결정/에스컬레이션 헬퍼.
  - `engage_demanded(grade, estop)` = `estop || grade.is_some_and(AlarmGrade::is_full_stop)` (Emergency/Critical).
  - **one-way override**: `Engaged` 만 명령, `Released` 는 모션제어에 위임 (full-stop 중엔 모션이 영속도 게이트라 충돌 없음).
  - `fault_escalation`: `ENGAGE_TIMEOUT`(못 잡음) → **Critical**, 기타 고장/`RELEASE_TIMEOUT`/snapshot `Fault` → **Danger**. 피드포워드(고장→Critical 래치).
  - power-logic 중립(meaning-based, 드라이버 위임).
- `safety_thread.rs`: `spawn(config, shutdown, brake: Option<BrakeBinding>)` — 매 틱 `tick(combined_alarm, estop)` 호출, 에스컬레이션을 worst-wins 합성 후 발행. **panic 경로 + 정상 종료(safe rest)에서 brake engage** (panic 핸들러용 Arc 공유).
- `process.rs`: `RobotProcessConfig.brake: Option<BrakeBinding>` + `with_brake()`; spawn 시 safety thread 로 전달.

### 검증

- brake_binding 단위 13 + safety_thread 통합 2 (`brake_binding_engages_on_estop`, `brake_engage_timeout_escalates_safety_grade_to_critical`). MS-010 통합테스트(TASK-110)에서 종료 시 safe-rest engage 확인.
- probe-runtime 110 tests, clippy 0, fmt clean.

### 후속

- 실 브레이크 드라이버(`plugins/devices/brake/*`)는 MS-010 후속/실로봇 연동. 텔레메트리 refresh 는 드라이버 책임(Connectable). ADR-005 후속 Amendment(회생제동 CCL)는 RSK-012 로 분리 유지.
