# TASK-103: BMS/Contactor → Safety Degrade + Charge/Health Demand Signal

| 항목 | 내용 |
|------|------|
| Task ID | TASK-103 |
| 관련 Milestone | MS-004 (Phase 5) |
| 관련 ADR | ADR-005 (ISO 3691-4 Safety Speed), ADR-006 §1.2 (Device Port), ADR-012 (2-Layer Device), ADR-015 (Fleet Server Internal) |
| 담당 | Forge |
| 상태 | In Progress (8/10 steps) |
| 의존 | TASK-101 (BmsPort), TASK-102 (ContactorPort), TASK-027 (AlarmGrade 5단계) |
| 시작일 | 2026-04-18 |
| 세션 | #032, #033, #034, #035 |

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


**결과**: probe-robot 332 → 354 tests (+22), probe-runtime 34 → 35 tests (+1), workspace 1135 → **1158 tests (+23), 0 failed, clippy 0 errors, fmt 적용**.

### Phase H — 통합 테스트

- probe-tests 통합 시나리오:
  1. battery drain → speed+envelope 동시 축소
  2. charge 시작 → stagnation 5분 → Warning + HealthDemand::ChargerNotProgressing
  3. charge contactor 닫힘 → motion = 0
  4. ThermalRunaway 플래그 → Critical + ThermalDemand::Evacuate

### Phase I — 문서/상태 동기화

- 세션 로그, project_state, my_state 갱신
- TASK-101 amendment 표시
- 필요 시 ADR-005 amendment (interlock 추가)

---

## 산출물 (예상)

### 신규 파일

- `core/probe-robot/src/safety/mod.rs` — 기존 safety.rs 를 폴더 구조로 전환
- `core/probe-robot/src/safety/monitor.rs` — SafetyMonitor 리팩터 (기존 safety.rs 의 핵심)
- `core/probe-robot/src/safety/snapshot.rs` — BmsSnapshot + ContactorSnapshot
- `core/probe-robot/src/safety/envelope.rs` — MotionEnvelope
- `core/probe-robot/src/safety/mapping.rs` — bms/contactor flag → grade + interlock
- `core/probe-robot/src/power_envelope.rs` — PowerEnvelope + DerateTable
- `core/probe-robot/src/charge_progress.rs` — ChargeProgressMonitor
- `core/probe-robot/src/health.rs` — HealthDemand + sub-enums
- `core/probe-tests/src/safety_bms_integration.rs` — 통합 시나리오

### 수정 파일

- `core/probe-device/src/bms/types.rs` — DCL/CCL 필드 + CurrentLimitReporting capability
- `core/probe-device/src/bms/stub.rs` — 필드 반영
- `core/probe-robot/src/lib.rs` — 모듈 재구성
- `core/probe-robot/src/motion.rs` — VelocityShaper dynamic cap
- `core/probe-runtime/src/safety_thread.rs` — 3 monitor 구동 통합
- `core/probe-runtime/src/thread.rs` — SharedHealthState 추가 (SharedSafetyState 확장)
- `.cowork/04_implementation/tasks/TASK-101.md` — amendment (DCL/CCL 필드 추가, 2026-04-18 #032)
- `.cowork/06_evolution/project_state.md` + `members/lim8603/workspace/my_state.md` — 세션 결과 동기화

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
