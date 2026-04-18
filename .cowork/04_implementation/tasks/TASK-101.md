# TASK-101: BmsPort trait — SoC/SoH/전압/전류/셀 온도/보호 플래그

| 항목 | 내용 |
|------|------|
| Task ID | TASK-101 |
| 관련 Milestone | MS-004 (Phase 5) |
| 관련 ADR | ADR-006 §1.2 (Device Port), ADR-012 (2-Layer Device), ADR-013 (Slot Layout) + Amendment 2026-04-18 |
| 담당 | Forge |
| 상태 | In Progress |
| 시작일 | 2026-04-18 |
| 세션 | #030 |

---

## 의도

MS-004 Phase 5 — BMS(Battery Management System) Port 정의. 후속 TASK-102 (Contactor)·TASK-103 (BMS → SafetySpeedLimit 연동)의 토대.

**범위 (Layer 1만)**:
- BMS 텔레메트리 데이터 형태 정의 (SoC/SoH/전압/전류/셀 온도/보호 플래그)
- Read-only Port trait 정의 (`BmsPort`)
- Stub 구현 (테스트/시뮬용)

**범위 외**:
- 실제 BMS IC 드라이버 (BQ7693x, ISL94202 등) — MS-010 시점 `plugins/devices/bms/probe-bms-{vendor}/` 로
- ContactorPort (FET 차단 제어) — TASK-102
- SafetyLimit 연동 (저배터리 감속) — TASK-103
- SoC 추정 알고리즘 (쿨롱카운팅/OCV/Kalman) — 별도 크레이트 또는 estimator 모듈

---

## 본질 결정 (세션 #030)

### Q1. 위치 — `core/probe-device/src/bms/` 모듈

`core/probe-device/src/bms/` 폴더 모듈 형태로 구현. **신규 크레이트 신설 X**.

근거:
- TASK-034 sensor 모듈 precedent — `core/probe-device/src/sensor.rs` 가 5종 스캐너 + IMU 카테고리를 한 크레이트에 모음. BMS도 같은 패턴.
- `SensorHealth`, `ValidationError` 등 공통 타입 즉시 재사용
- "BMS 한 개 위해 신규 크레이트는 과잉" (YAGNI)
- ADR-013 §10 "MS-010 시점 일괄 해체" 계획은 그대로 — 그 시점에 다른 device 카테고리들과 함께 분리

→ ADR-013 Amendment 2026-04-18 추가로 명문화.

### Q2. Layer 분리 — Layer 1 (행동 계약) 만 이번 TASK

ADR-012 2-Layer 모델에서 Layer 1(`BmsPort` trait + 데이터 타입 + Stub) 만 포함. Layer 2(하드웨어 supertrait, Connectable 라이프사이클)는 MS-010.

### Q3. 동기/비동기 — 동기 trait

`probe-device` 의 다른 Port (`ScannerPort`, `ImuPort`) 와 동일하게 동기. 필요 시 호출부에서 tokio bridge.

### Q4. SoC 추정 — `soc_reported` + `soc_estimated: Option<f32>` 분리

- `soc_reported`: BMS IC 가 직접 보고한 값 (출처 명확)
- `soc_estimated`: 외부 추정기가 보정한 값 (없으면 `None`)

근거: BMS IC 추정 품질 천차만별. Probe 측 추정기 (향후 별도) 가 보정값 주입 가능 구조.

---

## 도메인 분석

### BMS 보호 플래그 카테고리 (23종)


1. **셀 전압** — `CellOvervoltage`, `CellUndervoltage`, `CellOvervoltageWarning`, `CellUndervoltageWarning`
2. **팩 전압** — `PackOvervoltage`, `PackUndervoltage`
3. **전류** — `ChargeOvercurrent`, `DischargeOvercurrent`, `ShortCircuitDischarge`
4. **온도** — `CellOvertempCharge`, `CellOvertempDischarge`, `CellUndertempCharge`, `CellUndertempDischarge`
5. **상태 (FET/Balance)** — `ChargeFetOff`, `DischargeFetOff`, `BalancingActive`, `PreChargeActive`
6. **진단** — `CellImbalance`, `ThermalRunaway`, `InternalFault`, `CommunicationLost`, `CalibrationInvalid`, `SensorFault`

총 23 flag, `u32` bitmask 로 표현.

### ChargeState 머신

```text
            current_a
              ≈ 0
   ┌──────── Idle ──────────┐
   │           ▲             │
   │   neg I   │   pos I     │
   ▼           │             ▼
Charging ◀── Idle ──▶ Discharging
   │                          │
   │ top of charge            │ protection trip
   ▼                          ▼
Balancing                   Fault
   │                          │
   │ done                     │ manual reset
   ▼                          ▼
  Idle                       Idle

PreCharging → Charging | Idle | Fault   (pre-charge contactor sequence)
```

### BmsCapability (11종)

BMS IC 가 무엇을 제공/지원하는지 알고리즘이 초기화 시 1회 확인:

- `CellVoltage`, `CellTemperature`, `PackTemperature`
- `SocReporting`, `SohReporting`, `CycleCount`
- `Balancing`, `PreCharge`
- `ChargeProtection`, `DischargeProtection`
- `ContactorControl` (FET on/off 명령 가능 여부 — TASK-102 ContactorPort 와 중복 검토 필요. 일단 capability 만 두고 명령 인터페이스는 ContactorPort)

---

## 구현 내용

### 디렉토리 구조

```
core/probe-device/src/bms/
├── mod.rs        — 모듈 export, doc
├── types.rs      — BmsTelemetry, BmsProtectionFlags, BmsCapability, ChargeState
├── port.rs       — BmsPort trait
├── stub.rs       — StubBms (테스트/시뮬용)
└── tests.rs      — 단위 테스트 (별도 모듈, mod.rs 에서 #[cfg(test)] mod tests)
```

### 데이터 타입 (types.rs)

| 타입 | 설명 |
|------|------|
| `BmsTelemetry` | 전체 BMS 데이터 1프레임 (timestamp, soc, soh, voltages, currents, temps, flags, state) |
| `BmsProtectionFlags` | 23 flag bitmask (u32 backed) — `BitOr`/`BitAnd`/`Not`/`Sub` 연산자 + `contains`/`intersects`/`empty`/`all`/`bits` |
| `BmsCapability` | 11 capability bitmask (u16 backed) |
| `ChargeState` | enum (Idle/Charging/Discharging/Balancing/PreCharging/Fault) |

### Port Trait (port.rs)

| 메서드 | 설명 |
|--------|------|
| `device_id()` | 고유 디바이스 ID (예: `"bms_main"`) |
| `capabilities()` | BmsCapability flag — 알고리즘이 초기화 시 1회 확인 |
| `cell_count()` | 직렬 셀 수 (예: 12S) — telemetry 필드 길이 검증 기준 |
| `update_rate_hz()` | nominal 폴링 주파수 |
| `latest_telemetry()` | 최신 텔레메트리. driver 가 `validate()` 통과한 데이터만 publish 보장 |
| `health()` | SensorHealth (Ok/Stale/Error) |

### Stub 구현 (stub.rs)

`StubBms`:
- `new(id, cell_count, capabilities, rate_hz)` — 빈 상태로 생성
- `set_telemetry(t)` — 검증 통과 시 publish + health::ok 갱신 (debug_assert + try_set_telemetry 변형)
- `set_health(h)` — 외부에서 health override (테스트용)
- `clear()` — 데이터 클리어 (sensor 분리 시뮬)

추가 팩토리 (사용 편의):
- `idle_at(id, cell_count, voltage_per_cell, ts_ms)` — Idle 상태 텔레메트리 1프레임 생성

### 검증 (validate)

`BmsTelemetry::validate()`:
- `soc_reported`, `soh`: `[0.0, 1.0]` 범위 + finite
- `soc_estimated` (Some): `[0.0, 1.0]` 범위 + finite
- `pack_voltage_v`: finite, ≥ 0
- `pack_current_a`: finite (부호 의미 있음)
- `cell_voltages_v`: 각 finite, ≥ 0; 빈 벡터 허용 (capability 미선언 시)
- `cell_temperatures_c`: 각 finite, [-50, 100] 범위; 빈 벡터 허용
- `min/max/avg_cell_voltage_v`: finite, ≥ 0; min ≤ avg ≤ max (셀 데이터 있을 때)
- `pack_temperature_c` (Some): finite, [-50, 100]
- `cycle_count`: u32 (always valid)

`BmsTelemetry::validate_for_capabilities(caps, cell_count)`:
- `CellVoltage` 선언 → `cell_voltages_v.len() == cell_count`
- `CellTemperature` 선언 → `cell_temperatures_c.len() == cell_count`
- `PackTemperature` 선언 → `pack_temperature_c.is_some()`
- `SocReporting` 선언 → `soc_reported` 가 NaN 이 아닌 정상값

### ValidationError 확장

`probe-device::error::ValidationError` 에 BMS 변형 추가:
- `BmsValueOutOfRange { field, value, min, max }`
- `BmsCellCountMismatch { capability, expected, actual }`

---

## 산출물 (예상)

- `core/probe-device/src/bms/mod.rs` (신규)
- `core/probe-device/src/bms/types.rs` (신규)
- `core/probe-device/src/bms/port.rs` (신규)
- `core/probe-device/src/bms/stub.rs` (신규)
- `core/probe-device/src/lib.rs` (수정 — `pub mod bms;` + re-export)
- `core/probe-device/src/error.rs` (수정 — BMS variant 추가)
- `.cowork/03_design_artifacts/adrs/ADR-013_Plugin_Architecture_Directory_Layout.md` (수정 — Amendment 2026-04-18)
- `.cowork/04_implementation/milestones/MS-004_Robot_Control_Enrichment.md` (수정 — TASK-101 Done 표시)

---

## 테스트 계획 (예상 30+)

- 타입 생성/필드 접근 (BmsTelemetry, ChargeState, BmsCapability, BmsProtectionFlags)
- BmsProtectionFlags bitwise (BitOr/BitAnd/Not/Sub, contains, intersects, empty, all, bits)
- BmsCapability bitwise (동일 패턴)
- BmsTelemetry::validate (정상, NaN 거부, 범위 외 거부, 빈 벡터 허용)
- BmsTelemetry::validate_for_capabilities (cell_count mismatch, missing field)
- ChargeState 전이 룰 (helper 메서드 `can_transition_to`)
- StubBms 기본 동작 (set/get/clear/health override)
- StubBms try_set_telemetry — 검증 실패 시 거부
- BmsPort trait object safety
- ProtectionFlags 6 그룹 분류 헬퍼 (`is_voltage_fault`, `is_current_fault`, ...)

---

## 주요 결정

- **외부 `bitflags` crate 미사용** — TASK-034 ImuCapability 패턴 따라 자체 구현 (의존성 최소화)
- **Cell-level 데이터는 capability 게이트** — CellVoltage/CellTemperature 미선언 BMS는 빈 벡터 OK (저비용 BMS 지원)
- **`pack_current_a` 부호 규약**: `+` = 방전, `−` = 충전 — 자동차 업계 관습 따름
- **온도 범위 [-50, 100]°C**: validate 단계에서 plausibility 체크. 진짜 thermal_runaway 는 protection_flags 로 별도 표시
- **min/max/avg 셀 전압 derived 필드 동봉**: 안전 로직(저배터리 컷오프)이 자주 참조 — 매번 셀 배열 순회 비용 절약. driver 가 publish 시 계산 책임
