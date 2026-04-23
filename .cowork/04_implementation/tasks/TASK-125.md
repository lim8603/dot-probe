# TASK-125: Thermal Safety Grade 독립 경로 (RSK-009)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-125 |
| 관련 Milestone | MS-004 (Phase 5 시스템 인프라 보강) |
| 관련 ADR | **ADR-005 Amendment #3** (본 TASK 수반) · ADR-005 본문 (SafetySpeedLimit) · ADR-005 Amendment #2 (MotionEnvelope 직교 축) |
| 관련 Risk | **RSK-009** (mitigation 완료 대상) · TASK-103 RV-103-01 Landing |
| 관련 Intent | INT-003 |
| 담당 | Forge (코드) + Sage (통합 테스트) |
| 상태 | **In Progress** (Phase A, 2026-04-23 #048) |
| 시작일 | 2026-04-23 (#048) |
| 의존 | TASK-103 (Done) — SafetyMonitor / SafetyInputs / SharedHealthState 기반 확장 |
| 후속 의존자 | TASK-103R (thermal ladder 통합 케이스는 본 TASK 에서 흡수, 잔여는 TASK-103R 에서 커버) |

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

### Phase A — Essence + ADR (본 세션)
- Q1~Q7 Human 확정 ✅
- ADR-005 Amendment #3 섹션 추가
- TASK-125 등록 + 본 문서 생성
- risk_register / milestone / project_state / my_state / session log 동기화

**완료 기준**: ADR Amendment 문서화 완료 + registry/state 문서 동기화 완료.

### Phase B — 코드 반영
- `safety.rs`:
  - `ThermalBand` enum
  - `thermal_warning_c` / `thermal_danger_c` / `thermal_emergency_c` / `thermal_low_emergency_c` / `thermal_band` field
  - `SafetyConfigError::InvalidThermalThresholds` variant
  - `set_thermal_thresholds()`
  - `classify_thermal()` (SoC `classify_soc` 패턴 재사용)
  - `check()` 내부 bump 추가
- `coding_convention.md` 변경 없음 (config error enum 확장만).

**완료 기준**: `cargo build --workspace --release` clean + `cargo fmt --all` + `cargo clippy --workspace --all-targets -- -D warnings` 0 warnings.

### Phase C — 단위 테스트 (probe-robot)
- `thermal_healthy_below_warning` (45°C)
- `thermal_warning_at_threshold` (50°C)
- `thermal_danger_between` (57°C)
- `thermal_emergency_high` (62°C)
- `thermal_emergency_low` (-12°C)
- `thermal_hysteresis_danger_to_warning` (55 → 52 → Danger 유지 / 55 → 47 → Warning)
- `thermal_hysteresis_not_applied_on_entry` (49 → 50 → Warning 즉시)
- `thermal_sensor_fault_nan_collapses_to_emergency` (NaN/Inf 만 — "empty vec + None pack" 은 Q6 재정의로 SafetyMonitor 범위 밖)
- `thermal_worst_wins_with_bms_flag` (flag=CellOvertempDischarge + temp=45 → Emergency from flag, flag=NONE + temp=62 → Emergency from classify_thermal)
- `set_thermal_thresholds_rejects_non_monotonic`

기존 `bms_thermal_runaway_elevates_to_critical` 회귀 유지 확인.

**완료 기준**: `cargo test -p probe-robot` baseline + 8~10 신규 pass.

### Phase D — probe-tests 통합 시나리오
- `safety_bms_integration.rs` 에 1건 추가:
  - **"저품질 BMS — flag 미발동 thermal ladder"**:
    - BMS `protection_flags = NONE` 고정
    - cell_temperatures_c: `[25] → [47] → [52] → [57] → [62]`
    - 단계별 grade: `None → None → Warning → Danger → Emergency`
    - envelope factor 는 영향 없음 (MotionEnvelope 축 직교) — DerateTable 가 별도 반응하지만 본 시나리오는 AlarmGrade 축만 검증
- 10× flake-free 실행

**완료 기준**: `cargo test -p probe-tests` 신규 1건 pass + 기존 4건 회귀 0.

### Phase E — 문서 / 상태 동기화
- `risk_register.md` RSK-009: `Mitigating → Resolved` (본 TASK 완료 기준)
- `TASK-103.md` RV-103-01 Landing: `Open (Scheduled) → Resolved` + 세션/commit pin
- `project_state.md` 활성 Task / 작업 스트림 / AI 핸드오프 메모
- `milestone_registry.md` + MS-004 문서 (Phase 5 보강)
- `my_state.md`
- `adr_registry.md` ADR-005 amendment 박스 `#3` 추가
- `knowledge_base.md` 에 "thermal grade 독립 경로 — BMS 품질 디커플링" 패턴 등록 검토

**완료 기준**: 6~8 docs sync commit + 세션 로그 Enrichment Check.

---

## 검증 기준

- `cargo test --workspace`: 1192 → **1200~1203** (8~10 단위 + 1 통합, 경계 ±1)
- `cargo clippy --workspace --all-targets -- -D warnings`: **0 warnings** 유지 (Appendix C.8 regression-gate)
- `cargo fmt --all -- --check`: clean
- `cargo build --workspace --release`: clean
- **RSK-009 회귀 재현 테스트**: BMS `protection_flags = NONE` + `max_cell_temp_c = 62.0` → `check()` 결과 `Some(AlarmGrade::Emergency)`. SafetyMonitor 단위 + probe-tests 통합 양쪽에서 확인. (Q6 재정의 반영 — Driver-level telemetry 구성은 `From<&BmsTelemetry>` 가 `max_cell_temp_c = 62.0` 으로 환산. 소비자 테스트는 BatteryStatus 만 직접 조작.)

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
