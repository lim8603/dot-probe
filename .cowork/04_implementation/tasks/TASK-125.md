# TASK-125: Thermal Safety Grade 독립 경로 (RSK-009)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-125 |
| 관련 Milestone | MS-004 (Phase 5 시스템 인프라 보강) |
| 관련 ADR | **ADR-005 Amendment #3** (본 TASK 수반) · ADR-005 본문 (SafetySpeedLimit) · ADR-005 Amendment #2 (MotionEnvelope 직교 축) |
| 관련 Risk | **RSK-009** (mitigation 완료 대상) · TASK-103 RV-103-01 Landing |
| 관련 Intent | INT-003 |
| 담당 | Forge (코드) + Sage (통합 테스트) |
| 상태 | **Done (2026-04-23 #048)** |
| 시작일 | 2026-04-23 (#048) |
| 완료일 | 2026-04-23 (#048) |
| 의존 | TASK-103 (Done) — SafetyMonitor / SafetyInputs / SharedHealthState 기반 확장 |
| 후속 의존자 | TASK-103 §R (thermal ladder 통합 케이스는 본 TASK 에서 흡수, 잔여는 TASK-103 §R 에서 커버) |

---

## 의도

현재 `SafetyMonitor::check` 는 thermal 관련 AlarmGrade 를 **BMS `protection_flags`** (`CellOvertempCharge/Discharge`, `ThermalRunaway` 등) 에만 의존해서 판정한다. 저품질 BMS IC 가 flag 를 올리지 않으면 cell/pack 온도가 55°C 를 넘어가도 Emergency 가 발동하지 않는다. 즉 safety weakest link 가 BMS 벤더 품질에 종속되어 있다 (RSK-009).

본 TASK 는 `BatteryStatus.cell_temperatures_c: Vec<f32>` + `pack_temperature_c: Option<f32>` 연속값을 SafetyMonitor 가 **직접** 읽어 BMS flag 와 **독립된** AlarmGrade bump 경로를 추가한다. 두 축은 `bump(&mut highest, ...)` worst-wins 로 합쳐진다.

---

## 본질 결정 (Human 승인, 2026-04-23 #048)

| Q | 결정 | 근거 |
|---|------|------|
| **Q1** 온도 소스 | `battery.max_cell_temp_c: f32` (스칼라) 를 그대로 읽음 | `BatteryStatus` 의 `From<&BmsTelemetry>` 변환이 이미 `max(cell_temperatures_c.max(), pack_temperature_c).unwrap_or(25.0)` 을 upstream 에서 수행. 상한 집계는 완료된 사전 값이므로 SafetyMonitor 는 `max_cell_temp_c` 하나만 읽으면 Q1 의 "cell max + pack 상한" 의도 충족. **snapshot.rs 스키마 무변경** |
| **Q2** 임계 단계 수 | **3단계** (Warning / Danger / Emergency) | Caution 은 이미 `MotionEnvelope::DerateTable` 의 factor 0.8 역할과 중복 — AlarmGrade 축은 safety rating 이지 throughput 조절이 아님 |
| **Q3** 임계값 (°C) **기본값** | High: Warning 50 / Danger 55 / Emergency 60. Low: Emergency -10 | 일반 Li-ion / NMC 기준. **배터리 모델에 따라 가변 — 사용자 UI 에서 조정 가능해야 함** → `SafetyMonitor::set_thermal_thresholds()` API + 향후 probe-admin UI 노출. `ThermalDemand` (TASK-103 Q5, fleet routing 축) 의 Monitor 45 / Isolate 55 / Evacuate ThermalRunaway 와는 별도 축 (ThermalGrade = speed throttle, ThermalDemand = fleet routing) |
| **Q4** DerateTable (ADR-005 Amendment #2) 와 직교 | **유지 — 서로 다른 축**: DerateTable → MotionEnvelope (accel cap), ThermalGrade → SafetySpeedLimit (velocity cap). 동일 온도를 읽어도 작용 대상 다름 | ADR-005 Amendment #3 본문에 매트릭스로 명시 |
| **Q5** BMS flag 와의 상호작용 | **worst-wins 독립 bump**. 기존 `bms_protection_to_grade(...)` 유지 + 신규 `classify_thermal(...)` 을 별도 source 로 `bump(&mut highest, ...)` | 두 축 중 하나만 발화해도 grade 상승. flag 발화가 빠르지만 저품질 BMS 에서는 연속값 경로가 safety net |
| **Q6** Hysteresis + sensor fault | **Hysteresis**: Danger → Warning 하강 시 2°C (SoC band 선례). Emergency / Warning 진입은 즉시. **Sensor fault**: `max_cell_temp_c.is_nan() \|\| !max_cell_temp_c.is_finite()` → Emergency. **"empty cell + None pack" 은 SafetyMonitor 책임 밖** — serial BMS 의 간헐 패킷 손실은 driver 가 last-known-good 으로 흡수하고, 회복 불가 staleness 는 `CommunicationLost` flag (→ Danger, 기존 경로) 로 surface 함. snapshot.rs 의 25.0 fallback 유지 | SoC band 선례 + TASK-103 Q2 flag 매핑 활용. "단발 serial 패킷 drop" 에 false-positive 를 내지 않기 위해 driver 책임 경계를 명확히 유지 (Human 지적 2026-04-23 #048) |
| **Q7** 테스트 범위 | SafetyMonitor 단위 8~10건 + probe-tests 통합 1건 (**저품질 BMS 시나리오** — flag 미발동 + temperature 만 상승 → Emergency 도달) | RSK-009 회귀 증명. 기존 `bms_thermal_runaway_elevates_to_critical` 회귀 유지 |

---

## 구현 설계

### 파일 변경 예상

```
core/probe-robot/src/
├── safety.rs                      (+ classify_thermal / ThermalBand / set_thermal_thresholds)
│                                   + 단위 테스트 8~10
├── types.rs                       (변경 없음 — AlarmGrade 재사용)
├── snapshot.rs                    (변경 없음 — Q6 재정의에 따라 unwrap_or(25.0) 유지, driver 책임 경계)
core/probe-tests/src/
└── safety_bms_integration.rs     (+ "저품질 BMS thermal ladder" 시나리오 1)
.cowork/03_design_artifacts/adrs/
└── ADR-005_Safety_Speed_Limit_ISO3691-4.md   (+ Amendment #3 섹션 + Driver contract 서브섹션)
```

### `SafetyMonitor` API 확장

```rust
pub struct SafetyMonitor {
    // ... 기존 필드 ...

    // 신규 (Q3)
    thermal_warning_c: f64,       // 기본 50.0
    thermal_danger_c: f64,        // 기본 55.0
    thermal_emergency_c: f64,     // 기본 60.0
    thermal_low_emergency_c: f64, // 기본 -10.0
    thermal_band: ThermalBand,    // Q6 hysteresis latch
}

/// Thermal band tracked for hysteresis latching (Q6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThermalBand { Healthy, Warning, Danger, Emergency }

impl SafetyMonitor {
    /// Set thermal thresholds. Intended to be surfaced via UI
    /// (probe-admin) so that battery-model-specific values can be
    /// configured per deployment (Q3).
    ///
    /// # Errors
    /// Returns [`SafetyConfigError::InvalidThermalThresholds`] when
    /// ordering `low_emergency < warning < danger < emergency` is
    /// violated or any value is non-finite.
    pub fn set_thermal_thresholds(
        &mut self,
        warning_c: f64,
        danger_c: f64,
        emergency_c: f64,
        low_emergency_c: f64,
    ) -> Result<(), SafetyConfigError>;

    /// Classify max-observed temperature into a band with
    /// Danger→Warning hysteresis, update the latched band, and return
    /// the grade bump (Q4, Q5, Q6). Separate source from
    /// `bms_protection_to_grade` — worst-wins combines them.
    fn classify_thermal(&mut self, battery: &BatteryStatus) -> Option<AlarmGrade>;
}
```

### `check()` 내부 확장

기존 `bump` 호출 목록에 1개 추가:

```rust
bump(&mut highest, self.classify_thermal(battery));
```

→ `bms_protection_to_grade` 와 직교, worst-wins 로 자연 합성.

### Hysteresis 상수 (Q6)

```rust
const THERMAL_HYSTERESIS_DELTA_C: f64 = 2.0;
```

Danger→Warning 하강 시 `temp_c > warning_c + DELTA` 여야 해제. Emergency 는 즉시 해제.

### 센서 fault 처리 (Q6 — 재정의 2026-04-23 #048)

- `battery.max_cell_temp_c.is_nan() || !battery.max_cell_temp_c.is_finite()` → **Emergency**. 값 자체가 물리적으로 불가능 (HW 레벨 고장).
- 그 외 "데이터 부재" 상황은 **SafetyMonitor 책임 밖**:
  - 단발/간헐 serial 패킷 손실 (1~2 cycles) → driver 가 last-known-good 유지. `BatteryStatus` 는 flap 하지 않음.
  - 회복 불가 staleness → driver 가 `BmsProtectionFlags::CommunicationLost` 발행 → `bms_protection_to_grade` 에서 **Danger** (TASK-103 Q2 기존 매핑).
  - 센서 HW 장애 → driver 가 `BmsProtectionFlags::SensorFault` 발행 → **Warning** (TASK-103 Q2 기존 매핑), 또는 `max_cell_temp_c = NaN` 으로 위의 Emergency 경로.
- snapshot.rs 의 `unwrap_or(25.0)` fallback 은 **유지** — BMS 가 전혀 연결되지 않은 초기 부트 / unit-test fixture 의 permissive default 역할. driver-connected 상태에서는 위 3경로로 표면화되어야 함 (driver contract, ADR-005 Amendment #3 참조).

### UI 통합 경로 (Q3 Human 수정)

현 시점에는 `set_thermal_thresholds()` API 만 노출. 향후 probe-admin UI 에서 배터리 프로파일별로 호출하도록 연결. 본 TASK 범위 밖 (TASK-104 / Fleet-side orchestration 또는 별도 admin TASK 에서 처리 가능).

---

## Phase 구성

### Phase A — Essence + ADR ✅ (2026-04-23 #048, commit `545e9f7` + `bbc4ce5`)
- Q1~Q7 Human 확정 (Q3 UI 설정 가능 + Q6 재정의 — serial 간헐 loss 는 driver 책임)
- ADR-005 Amendment #3 섹션 추가 + Driver contract 서브섹션
- TASK-125 등록 + 본 문서 생성
- registry / milestone / risk_register / adr_registry / project_state / my_state / session log 동기화

**완료 기준 충족**: ADR Amendment 문서화 + registry/state 문서 동기화 완료.

### Phase B — 코드 반영 ✅ (2026-04-23 #048, commit `a7c0ea7`)
- `safety.rs`:
  - `ThermalBand` enum (Healthy / Warning / Danger / Emergency — Caution 제외)
  - `thermal_warning_c` / `thermal_danger_c` / `thermal_emergency_c` / `thermal_low_emergency_c` / `thermal_band` field
  - `thermal_thresholds()` getter + `set_thermal_thresholds(warning, danger, emergency, low_emergency)` — `Result<(), &'static str>` (finite + ordering + hysteresis gap validation, 기존 `set_battery_thresholds` 패턴 재사용, 신규 error enum 미도입)
  - `classify_thermal(max_cell_temp_c: f32)` (SoC `classify_soc` 패턴 재사용 — NaN/Inf Emergency 가드, 고온 ladder + 저온 sentinel, Danger→Warning hysteresis 2°C)
  - `check()` 내부 `bump(&mut highest, thermal_grade)` 추가 (BMS flag 경로와 독립, worst-wins). check() rustdoc 신호 순서 8개로 확장.
- `snapshot.rs` 변경 없음 (Q6 재정의 반영).
- `coding_convention.md` 변경 없음.
- 산출: `core/probe-robot/src/safety.rs` +232/-7.

**완료 기준 충족**: `cargo build --workspace` clean + `cargo clippy --workspace --all-targets -- -D warnings` 0 warnings + `cargo fmt --all --check` clean + `cargo test --workspace` baseline 1192 유지.

### Phase C — 단위 테스트 (probe-robot) ✅ (2026-04-23 #048, commit `054d586`)

**16 신규 테스트 전부 pass** (probe-robot lib 354 → **370**):

Threshold ladder (5):
- `thermal_healthy_below_warning_threshold` (45°C → None)
- `thermal_warning_at_entry_threshold` (50°C → Warning)
- `thermal_danger_between_thresholds` (57°C → Danger)
- `thermal_emergency_high_at_entry_threshold` (60°C → Emergency)
- `thermal_emergency_low_at_entry_threshold` (-10°C → Emergency)

Sensor fault (2):
- `thermal_nan_produces_emergency`
- `thermal_inf_produces_emergency`

Hysteresis (3):
- `thermal_hysteresis_latches_danger_within_delta` (57 → 54 → Danger 유지)
- `thermal_hysteresis_releases_below_delta` (57 → 52 → Warning)
- `thermal_warning_entry_is_immediate_no_hysteresis` (49.9 → None, 50 → Warning)

Worst-wins (1):
- `thermal_bumps_worst_wins_with_bms_flag` (flag empty + 62°C → Emergency [**RSK-009 regression**] 와 flag=CalibrationInvalid + 25°C → Warning 양방향)

Validation (5):
- `set_thermal_thresholds_accepts_lifepo4_profile` (55/60/65/-20 재설정 + 57°C → Warning 로 동작 변경 확인)
- `set_thermal_thresholds_rejects_non_monotonic`
- `set_thermal_thresholds_rejects_narrow_hysteresis_gap`
- `set_thermal_thresholds_rejects_nan_and_inf`
- `set_thermal_thresholds_clears_latched_band`

`thermal_band()` test accessor 재도입. 기존 `bms_thermal_runaway_elevates_to_critical` 회귀 유지.

**완료 기준 충족**: probe-robot lib 370 passed + clippy 0 warnings + fmt clean.

### Phase D — probe-tests 통합 시나리오 ✅ (2026-04-23 #048, commit `d111d70`)

`safety_bms_integration.rs` scenario 5: `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag`
- `BmsProtectionFlags::empty()` 고정
- max_cell_temp_c ladder `25 → 47 → 52 → 57 → 62°C`
- 단계별 grade: `None → None → Warning → Danger → Emergency`
- **Dual-axis `climb()` helper**: `(safety_grade, health_demand.thermal)` 둘 다 예상치 수렴 시까지 polling — 연속 step 이 같은 grade 공유 시 (None/None) 조기 복귀 방지
- **축 독립성 교차 검증**: 47°C 에서 AlarmGrade=None + ThermalDemand=Monitor (서로 다른 임계값), 52°C 에서 AlarmGrade=Warning + ThermalDemand=Isolate 동시 확인
- **RSK-009 core assertion**: 62°C + flag empty → Emergency (pre-Amendment #3 에서 None 이었을 상태)
- Service axis 비오염 검증 (`ServiceDemand::ProtectionTripped` 부재)
- **10× flake-free** (convergence budget 200ms, 2ms poll interval)

**완료 기준 충족**: probe-tests 신규 1건 pass + 기존 4건 회귀 0 + 10× flake-free.

### Phase E — 문서 / 상태 동기화 ✅ (2026-04-23 #048)
- `risk_register.md` RSK-009: **Mitigating → Closed** (대응 상태 Closed, 세션/commit pin)
- `TASK-103.md` RV-103-01 Landing: **Open (Scheduled) → Resolved** + 세션/commit pin
- `project_state.md` 활성 Task / 작업 스트림 / AI 핸드오프 메모 / 다음 시작점
- `task_registry.md` TASK-125 In Progress → Done
- `MS-004_Robot_Control_Enrichment.md` TASK-125 Done 행 업데이트
- `my_state.md` #048 세션 엔트리 Phase B~E 결과 갱신
- 본 TASK-125.md Phase A~E 체크 + commit pin
- `adr_registry.md` ADR-005 amendment 박스는 Phase A 에서 이미 `#3` 추가됨
- `knowledge_base.md` 인사이트 등록 — 선택적 (향후 별도 세션 검토)

**완료 기준 충족**: 전체 docs sync commit + 세션 로그 Enrichment Check.

---

## 검증 기준 (실측 결과)

- `cargo test --workspace`: 1192 → **1209** (+17, 예상 범위 1200~1203 상회 — 단위 16 + 통합 1)
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** 유지 (Appendix C.8 regression-gate 유지)
- `cargo fmt --all -- --check`: clean
- `cargo build --workspace`: clean
- **RSK-009 회귀 재현 테스트 통과**:
  - 단위: `thermal_bumps_worst_wins_with_bms_flag` (`BmsProtectionFlags::empty()` + 62°C → Emergency)
  - 통합: `scenario_low_quality_bms_thermal_ladder_raises_grade_without_flag` (ladder step 5 — flag empty + 62°C → grade=Emergency, demand.thermal=Isolate, demand.thermal ≠ Evacuate, demand.service ≠ ProtectionTripped)
  - 10× flake-free 실행 확인

---

## 리스크

| ID | 내용 | 대응 |
|----|------|------|
| R-125-1 | `MotionEnvelope::DerateTable` 과 `SafetyMonitor::classify_thermal` 이 동일 온도를 읽어 의미가 흐려질 우려 | ADR-005 Amendment #3 매트릭스에서 축 분리 명시 (accel cap vs velocity cap), knowledge_base 에도 패턴 등록 |
| R-125-2 | 임계값 기본값이 LiFePO4 등 다른 케미스트리에 과도하게 보수적/공격적일 가능성 | `set_thermal_thresholds()` API + UI 노출 예정 (Q3 Human 수정). 실 driver 통합 TASK 착수 시 기본값 재검토 |
| R-125-3 | `classify_thermal` 의 센서 fault → Emergency 정책이 운영 중 false-positive Emergency 초래 가능 | `cell_temperatures_c.is_empty() && pack_temperature_c.is_none()` 조합만 Emergency (즉, 아예 센서 데이터가 없는 경우). 단일 센서 NaN 은 다른 소스로 fallback |
| R-125-4 | `ThermalBand` hysteresis 가 과도하면 Danger 잔존, 부족하면 Warning↔Danger 진동 | 2°C 기본값은 SoC band 0.03 ratio 선례와 유사 강도. Phase C 단위 테스트로 양 경계 검증 |

---

## 산출 예상

- `core/probe-robot/src/safety.rs` — `ThermalBand` + 4 field + 2 메서드 + bump 1줄. 약 +80~120 LOC + 테스트 +150~200 LOC
- `core/probe-tests/src/safety_bms_integration.rs` — +~80 LOC (1 시나리오)
- `.cowork/03_design_artifacts/adrs/ADR-005_Safety_Speed_Limit_ISO3691-4.md` — +~100 LOC (Amendment #3 섹션)
- 문서 sync 6~8건

---

## 세션 로그 참조

- 2026-04-23 #048 — 본 TASK 착수 (Phase A)
