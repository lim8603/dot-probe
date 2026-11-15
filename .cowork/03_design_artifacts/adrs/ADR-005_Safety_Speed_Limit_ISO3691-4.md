# ADR-005: ISO 3691-4 기반 안전 레벨별 속도 제한

> 아키텍처 의사결정 기록 — 왜 이 결정을 했는가를 미래의 우리에게 남기는 문서

> **Amendment #1 (2026-04-18)**: 본문의 원래 4단계(Emergency/Warning/Caution/Info) + Warning factor 0.3 테이블은 실제 구현과 불일치했다. 실제 코드는 5단계(Caution/Warning/Danger/Emergency/Critical)로 확장되었고 factor/cap 값도 조정되었다. 아래 **§ Amendment 2026-04-18 (#1)** 섹션에 현행 구현과 의도를 명시한다. 신규 작성자는 **Amendment 테이블을 정답**으로 본다. 본문의 원래 결정(§결정) 섹션은 역사적 기록 목적으로만 유지한다.

> **Amendment #2 (2026-04-18, post-TASK-103)**: TASK-103 완료 (세션 #036) 로 SafetySpeedLimit 과 **직교하는** 새로운 제한 축 `MotionEnvelope` 이 `VelocityShaper` 단계에 도입되었다. SafetySpeedLimit (AlarmGrade 기반 commanded-velocity clamp) 는 변경되지 않으나, 파이프라인에는 MotionEnvelope (BMS 출력 한계 기반 `max_accel` + `velocity_factor`) 이 추가로 합성된다. 아래 **§ Amendment 2026-04-18 (#2, post-TASK-103)** 섹션에 합성 순서와 분리 의도를 명시한다.

---

## ADR ID
`ADR-005`

## 제목
안전 레벨별 속도 제한에 ISO 3691-4 이중 제한 방식(비례 감속 + 절대 상한) 채택

## 상태
**다른 ADR 이 정정한 결정이 있다** — ADR-079(Emergency 래치) · ADR-099. 정정된 자리에는 그 줄에 표지가 있다 — 첫 판의 문장보다 표지를 따른다.

`Accepted` (2026-04-18 amended #1 — 5 grades, #2 — MotionEnvelope 직교 축 추가, 2026-04-23 amended #3 — Thermal Grade 독립 경로 (RSK-009))

## 날짜
2026-04-05 (초안) · 2026-04-18 (#1 5-grade 정합) · 2026-04-18 (#2 post-TASK-103 MotionEnvelope) · 2026-04-23 (#3 Thermal Grade 독립 경로, RSK-009)

---

## ADR 필요성 판단

- [x] 제약: 이 결정이 이후 선택 가능 범위를 장기적으로 좁히는가?
  — 모든 안전 관련 속도 제어 로직이 이 모델에 의존한다.
- [x] 확장성: 이후 기능 확장, 성능 확장, 구조 분리에 장기 영향을 주는가?
  — MS-005 Safety Scanner Zone, DWA, Fleet 속도 조율 등이 이 구조를 기반으로 확장된다.
- [x] 위 축 중 하나라도 장기적이고 되돌리기 어렵거나, 두 축 이상이 함께 얽혀 있어 ADR로 남길 가치가 있다.

---

## 컨텍스트

AGV/AMR의 안전 속도 제한은 로봇 운영에서 가장 중요한 안전 기능이다.

### 비례 감속 단독 접근
현장에서 흔히 쓰이는 방식은 안전 레벨별 **비례 감속만** 적용하는 것이다:
- Emergency → 즉시 정지
- Warning → max_speed × 0.3
- Caution → max_speed × 0.6

### 문제
비례 감속만으로는 **설정 오류에 대한 안전 보장이 불가능**하다.
예: max_speed = 40 m/s (설정 오류) → Warning × 0.3 = 12 m/s → AGV에서 치명적.

### 표준 참조
ISO 3691-4:2020 (Industrial trucks — Safety requirements — Driverless industrial trucks) §5.3.4는 안전 등급별 속도 모니터링(safety-rated speed monitoring)에서 **절대 속도 상한**을 요구한다. 각 안전 영역(zone)에 대해 최대 허용 속도를 정의하고, 이를 초과하면 즉시 감속 또는 정지해야 한다.

---

## 결정

**이중 제한 방식 채택**: `effective_speed = min(commanded × factor, absolute_cap)`

### 4단계 AlarmGrade

| 레벨 | Factor | Linear Cap (m/s) | Angular Cap (rad/s) | 동작 |
|------|--------|-------------------|---------------------|------|
| Emergency | 0.0 | 0.0 | 0.0 | 즉시 정지 → EmergencyStop 상태 |
| Warning | 0.3 | 0.5 | 0.3 | 심각한 감속 |
| Caution | 0.6 | 1.0 | 0.6 | 주의 감속 |
| Info | 1.0 | ∞ | ∞ | 로깅만 |

### 구현 구조
- `SafetySpeedLimit` — factor + absolute cap을 함께 보유, `apply()` 메서드로 VelocityCommand에 적용
- `SafetyMonitor::speed_limit()` — AlarmGrade에서 SafetySpeedLimit 조회
- `VelocityCommand::scaled()` / `clamped()` — 비례 감속과 절대 제한 적용 헬퍼

### 파이프라인 위치
```
planner(+arrival decel) → safety_limit.apply() → VelocityShaper → Motor → FK → Localization
```

---

## 고려한 대안

| 대안 | 장점 | 단점 | 기각 이유 |
|------|------|------|----------|
| 비례 감속만 | 단순 | 설정 오류 시 안전 미보장 | ISO 3691-4 미준수 |
| 절대 cap만 | 설정 오류 방어 | 정상 프로필에서 과도한 제한 가능 | 유연성 부족 |
| **이중 제한** (채택) | 정상 시 비례, 이상 시 cap 방어 | 파라미터 2배 | ISO 3691-4 준수, 안전 보장 |

---

## 결과

- `AlarmGrade`: Critical → Emergency 리네이밍, Caution 추가 (4단계)
- `SafetySpeedLimit`: 새 구조체, 비례 factor + 절대 cap 이중 제한
- `SafetyMonitor`: caution threshold 추가, `speed_limit()` 메서드
- `VelocityCommand`: `scaled()`, `clamped()` 헬퍼 추가
- Runtime tick: `deceleration_factor()` → `safety_limit.apply()` 교체
- 388 tests 통과 (신규 11개 safety tests)

---

## 참조

- ISO 3691-4:2020 §5.3.4 — Safety-rated speed monitoring
- 6영역 도메인 분석 §1.3 (원문 로컬 보관)
- TASK-027: 안전 레벨별 속도 제한

---

## Amendment 2026-04-18 (#1) — 5-grade 정합

### 배경

2026-04-18 code review (세션 #029) 중, ADR-005 원문의 4단계 테이블이 실제 코드(probe-robot `AlarmGrade` / `SafetySpeedLimit::for_grade`)와 불일치함이 확인되었다.

- ADR 원문: Emergency / Warning / Caution / Info (4단계), Warning factor 0.3
- 실제 코드: Caution / Warning / Danger / Emergency / Critical (5단계), Warning factor 0.5

코드가 이미 프로덕션이며 하위 플러그인(localization-reflector, perception-traversal-grid 등)이 이 5단계 모델에 의존하므로, **ADR을 코드 쪽으로 갱신**한다.

### 현행 AlarmGrade (5단계)

| Grade | Factor | Linear Cap (m/s) | Angular Cap (rad/s) | 의미 / 트리거 예시 |
|-------|--------|------------------|---------------------|-------------------|
| `Caution` | 0.8 | 1.2 | 0.8 | 경미한 이상 — 배터리 20% 이하, 미세 로컬라이제이션 열화 |
| `Warning` | 0.5 | 0.7 | 0.4 | 뚜렷한 저하 — 배터리 15% 이하, 센서 stale |
| `Danger` | 0.2 | 0.3 | 0.2 | 준임계 — 배터리 8% 이하, 안전 스캐너 경고 필드 · **운전 = 일시정지(작업 유지 · 조건이 풀리면 이어서)**(#350 주석 — ADR-079 D4 · Am.2 · 이 칸의 속도 상한은 `SafetySpeedLimit` 표 값으로 남는다) |
| `Emergency` | 0.0 | 0.0 | 0.0 | 즉시 정지, ~~**복구 가능**~~ **래치 — 사람이 해제**(#350 정정 — ADR-079 D4) — E-Stop, 배터리 3% 이하, 스캐너 보호 필드 침범 |
| `Critical` | 0.0 | 0.0 | 0.0 | 즉시 정지, **복구 불가 / 서비스 필요** — 엔코더 고장, 펌웨어 이상, 영구 HW 결함 |

`factor=1.0, cap=∞`는 별도 enum 변형이 아니라 `Option<AlarmGrade>::None` → `SafetySpeedLimit::NONE`으로 표현한다.

### Ordering: `Critical > Emergency`

`AlarmGrade`는 `PartialOrd`/`Ord`를 derive하며, 선언 순서대로 `Caution < Warning < Danger < Emergency < Critical`이다. 속도 제한 관점에서 Emergency와 Critical이 동일(factor=0.0)이지만, **수명 주기와 알람 집계에서는 Critical이 우선**한다.

- **Emergency**: ~~트리거 조건이 해소되면 자동 복구 가능한 하드 스톱~~ **하드 스톱 · 래치 — 조건이 풀린 뒤 사람이 해제한다**(#350 정정 — ADR-079 D4 · Am.2)
- **Critical**: 서비스/수리 전까지 동작 금지. `AlarmManager::highest_grade()`에서 동시 활성 시 Emergency가 Critical을 가리지 않도록 Critical이 더 높게 정렬됨

운영 코드는 `grade >= AlarmGrade::Emergency` 같은 순서 의존 비교 대신 `grade.is_full_stop()` / `grade.is_operational()` 헬퍼를 우선 사용한다 (변형 재정렬 시 회귀 방지).

### 비교: Emergency vs Critical 속도 출력

두 등급의 `SafetySpeedLimit`은 정확히 동일해야 한다:

```rust
assert_eq!(
    SafetySpeedLimit::for_grade(Some(AlarmGrade::Emergency)),
    SafetySpeedLimit::for_grade(Some(AlarmGrade::Critical)),
);
```

속도 제한이 등급별로 달라지는 것이 아니라, `highest_grade()` 반환 시 어느 등급이 이기는지로 차이가 드러난다.

### 변경 기록

- 2026-04-05: 원본 ADR (4단계)
- 2026-04-18: Amendment #1 — 실제 5단계 구현에 맞춰 테이블 갱신. Critical/Emergency 정렬 의도 명시. `is_full_stop` / `is_operational` 헬퍼 추가 (probe-robot types.rs).
- 2026-04-18: Amendment #2 (post-TASK-103) — MotionEnvelope 직교 축 추가. 아래 섹션 참조.
- 2026-04-23: Amendment #3 (RSK-009, TASK-125) — Thermal Grade 독립 경로 추가. BMS flag 에만 의존하던 thermal safety 를 `SafetyMonitor` 가 cell/pack 온도 연속값에서 직접 판정하도록 worst-wins 독립 bump 소스 신설. 아래 섹션 참조.

---

## Amendment 2026-04-18 (#2, post-TASK-103) — MotionEnvelope 직교 축

### 배경

TASK-103 (세션 #032~#037) 구현으로 **SafetySpeedLimit 과 직교하는** 새로운 제한 축이 도입되었다:

- `SafetySpeedLimit` (이 ADR 본문 + Amendment #1) — **AlarmGrade 기반**, `commanded velocity` 를 factor × cap 으로 제한.
- `MotionEnvelope` (신규) — **BMS 출력 한계 기반**, `VelocityShaper` 내부의 `max_accel` 과 추가 `velocity_factor` 를 제한.

두 축은 개념적으로 독립적이며 파이프라인에서 **순차 합성** 된다. Amendment #1 이 현행 AlarmGrade 테이블의 정답을 명시한 것처럼, Amendment #2 는 현행 파이프라인과 MotionEnvelope 의 자리를 명시한다.

### 현행 파이프라인 (TASK-103 이후)

```
planner (+ arrival decel)
  ↓
safety_limit.apply(&cmd)              ← AlarmGrade 기반 (이 ADR 본문)
  ↓                                      factor × cap, commanded velocity clamp
VelocityShaper::shape_with_envelope()  ← MotionEnvelope 기반 (TASK-103)
  │                                      ├── max_linear_accel / max_angular_accel (accel cap)
  │                                      └── velocity_factor (target scale + effective max clamp)
  ↓
SteeringServo (+ cable protect)
  ↓
Motor → FK → Localization
```

### MotionEnvelope 의 트리거 원천

`MotionEnvelope` 은 `PowerEnvelope` 이 `BatteryStatus` (SoC, pack current, cell temperature, DCL) 로부터 도출한다:

| 입력 | 영향 |
|------|------|
| BMS `discharge_current_limit_a` (DCL) | 있으면 DCL-first 로 `max_linear_accel` / `max_angular_accel` 캡 도출 |
| DCL 미제공 | `DerateTable` (SoC × CellTemp → factor) fallback |
| SoC < 10% | factor 0.5 |
| SoC 10~20% | factor 0.8 |
| CellTemp 55~60°C or -10~0°C | factor 0.2 ~~+ Warning AlarmGrade 별도~~ |
| CellTemp > 60°C or < -10°C | factor 0.0 ~~+ Emergency~~ |

**(#350 정정 — 온도 알람 등급은 이 표가 세우지 않는다: `DerateTable::is_temperature_*` 는 `power_envelope.rs` 시험 밖에서 쓰지 않고, 알람은 아래 Am.#3 `classify_thermal`(Warning 50 °C · **Danger 55 °C** · Emergency 60 °C · -10 °C)이 세운다 · 이 표의 factor 는 그대로)**

상세는 TASK-103.md Phase C (PowerEnvelope) 및 Q7 (본질 결정) 참조.

### 왜 SafetySpeedLimit 과 분리했는가

| 차원 | SafetySpeedLimit | MotionEnvelope |
|------|------------------|----------------|
| **트리거** | AlarmGrade (discrete, 5-step) | BMS 연속 상태 (SoC/Temp 연속함수) |
| **대상** | commanded velocity | accel cap + velocity factor (jerk 무관) |
| **의미** | "얼마나 빠르게 움직여도 되는가" (safety rating) | "얼마나 세게 가속/감속해도 되는가" (전기 화학 한계) |
| **복구** | AlarmGrade 해소 시 원복 | 배터리 상태 개선 시 연속적으로 원복 |
| **감속** | 영향 있음 (cap = 0 → 정지) | **영향 없음** (decel 은 profile 유지 — 브레이크 우선) |

두 축을 한 구조체로 묶었다면 "AlarmGrade 에서 SoC 를 읽어서 grade 를 정한다" 같은 결합이 발생해 AlarmGrade 의 순수 safety semantic 이 흐려진다. 분리는 이 오염을 막는다.

### MotionEnvelope 이 영향 주지 않는 것

- **Emergency/Critical short-circuit**: `RobotRuntime::tick_with_envelope` 의 Emergency/Critical 분기는 envelope 을 읽기 전에 early-return. 빠른 정지 경로는 BMS 상태와 무관히 보장.
- **jerk limit**: `VelocityShaper` 의 jerk-limited S-curve 연속성은 motor/load mechanical 특성이라 envelope 와 독립.
- **decel cap**: `profile.linear_decel` / `angular_decel` 유지 — 브레이크는 BMS 출력과 무관하게 항상 가능해야 안전. 회생 제동 CCL 제약은 현재 단일 accel 필드 스키마로 표현 불가 (TASK-104 후속에서 `max_regen_accel` 분리 필드 고려).
- **→ ADR-099(#334)가 아래 승격 기준 ①로 갈음**: 운반물 · 총중량이 envelope 의 원천이 되어 **정상 감속과 진행 저크를 짐이 좁힌다**(위 표의 「감속 영향 없음」 · 「jerk 무관」을 갈음). Emergency/Critical · 비상정지 경로가 짐 · 배터리와 무관한 것은 그대로다. 정상 감속이 경고 필드 기준보다 낮으면 최고 속도를 낮춘다(ADR-099 D7).

### 관련 산출물

- `core/probe-robot/src/envelope.rs` — `MotionEnvelope` (UNRESTRICTED / FULL_STOP 상수)
- `core/probe-robot/src/power_envelope.rs` — `PowerEnvelope` + `DerateTable`
- `core/probe-robot/src/motion.rs` — `VelocityShaper::shape_with_envelope`
- `core/probe-robot/src/runtime.rs` — `RobotRuntime::tick_with_envelope`
- `core/probe-runtime/src/thread.rs` — `SharedHealthState`
- `core/probe-runtime/src/control_thread.rs` — 매 tick `health_state.envelope()` → `tick_with_envelope`
- TASK-103.md §Q7 (PowerEnvelope 본질 결정) + Phase G (VelocityShaper dynamic cap)

### 향후 독립 ADR 승격 기준

`MotionEnvelope` 이 아래 조건 중 하나를 만족할 때 별도 ADR 로 승격 검토:

1. BMS 외 **다른 출처** (fleet-wide coordination, external brake command, attachment mass variation) 에서 envelope 이 주입되기 시작하는 경우.
2. envelope 스키마가 `max_accel` / `velocity_factor` 2-field 를 넘어 구조적으로 확장되는 경우 (예: `max_regen_accel`, per-axis factor).
3. 다른 서브시스템 (host integration, OTA policy) 이 MotionEnvelope 을 명시적으로 참조/조작하게 되는 경우.

현재 시점에서는 TASK-103 essence + 이 amendment 조합으로 충분. 별도 ADR 작성은 YAGNI.

---

## Amendment 2026-04-23 (#3, RSK-009, TASK-125) — Thermal Grade 독립 경로

### 배경

본문 + Amendment #1 의 AlarmGrade 판정에서 thermal 관련 grade 는 **BMS `protection_flags`** (`CellOvertempCharge/Discharge`, `CellUndertempCharge/Discharge`, `ThermalRunaway` 등) 에만 의존했다. `BatteryStatus` 가 이미 연속값 `cell_temperatures_c: Vec<f32>` + `pack_temperature_c: Option<f32>` 를 포함하고 있음에도 SafetyMonitor 는 이 값을 **직접 판정에 사용하지 않고** BMS IC 가 먼저 flag 를 올려 주길 의존했다.

이 설계는 BMS 벤더의 품질에 safety 의 weakest link 를 연결한다 — 저품질 BMS IC 가 flag 를 올리지 않으면 cell 이 60°C 를 넘어도 Emergency 가 발동하지 않는다. Amendment #2 의 `MotionEnvelope::DerateTable` 은 온도를 읽지만 이것은 **accel cap** 축(전기 화학 한계) 이지 safety rating 축이 아니다.

RSK-009 (High 등급) 의 근본 완화로, SafetyMonitor 가 cell/pack 온도 연속값을 **직접** 읽어 BMS flag 와 **독립된** AlarmGrade bump 소스를 갖는다. 두 축은 `bump(&mut highest, ...)` worst-wins 로 합쳐져 둘 중 하나만 발화해도 grade 가 상승한다.

### 현행 파이프라인에서의 위치

Amendment #2 의 다이어그램과 동일한 자리, **SafetyMonitor::check 내부** 에만 변화가 있다. 파이프라인 외형은 불변:

```
planner (+ arrival decel)
  ↓
safety_limit.apply(&cmd)              ← AlarmGrade (본문 + Amendment #1)
  │                                      AlarmGrade 판정의 입력 축이 2 → 3 으로 확장:
  │                                        (a) bms_protection_to_grade  (기존, BMS flag)
  │                                        (b) contactor_* / interlock   (기존)
  │                                        (c) classify_thermal          ← 신규 (Amendment #3)
  │                                      worst-wins 집계
  ↓
VelocityShaper::shape_with_envelope()  ← MotionEnvelope (Amendment #2, accel cap)
  ↓
SteeringServo → Motor → FK → Localization
```

### `classify_thermal` 규약

| 항목 | 값 | 근거 |
|------|-----|------|
| **소스** | `battery.max_cell_temp_c: f32` 스칼라. `BatteryStatus::from(&BmsTelemetry)` 가 상한 집계 (`max(cell_temperatures_c.max(), pack_temperature_c).unwrap_or(25.0)`) 를 upstream 에서 완료 **(#350 주석 — 현재 코드 `snapshot.rs` `From<&BmsTelemetry>` 는 셀 값이 있으면 셀 최댓값만 쓰고 팩 값은 셀 값이 없을 때만 쓴다 — `max(cell, pack)` 이 아니다 · 어느 쪽에 맞출지는 25.0 채움(점검 001–033 ③ ④ · Pulse 수정)과 함께 정한다)** | SafetyMonitor 는 스칼라 하나만 읽으면 Q1 의 "cell max + pack 상한" 의도 충족. BatteryStatus 스키마 변경 없음 |
| **기본 임계값** | Warning 50°C / Danger 55°C / Emergency 60°C (High) · Emergency -10°C (Low) | 일반 Li-ion / NMC 기준 |
| **사용자 설정 가능성** | `SafetyMonitor::set_thermal_thresholds(warning, danger, emergency, low_emergency)` API 로 런타임 변경 가능. 향후 probe-admin UI 에서 배터리 프로파일별 노출 | **배터리 모델에 따라 안전 임계값이 달라진다** (LiFePO4 vs NMC vs LTO) — 하드코딩은 safety weakest link 를 프로젝트 자체로 이동시키는 셈 |
| **단계 수** | 3 (Warning / Danger / Emergency). Caution 제외 | Caution 은 MotionEnvelope `DerateTable` factor 0.8 과 의미 중복. AlarmGrade 축은 safety rating 축으로 유지 |
| **Hysteresis** | Danger → Warning 하강 시 2°C 히스테리시스. Emergency / Warning 진입은 즉시 | SoC band (`BAND_HYSTERESIS_DELTA = 0.03`) 선례 재사용. 정상 복귀 시 진동 방지 |
| **센서 fault** | `max_cell_temp_c.is_nan() \|\| !max_cell_temp_c.is_finite()` → Emergency. "데이터 부재" 는 SafetyMonitor 범위 밖 — driver 책임 (아래 "Driver contract" 섹션 참조) | SoC `classify_soc` 의 NaN/Inf → Emergency 선례. **Serial 통신의 간헐 패킷 손실은 driver 가 흡수해야 하는 책임이지 SafetyMonitor 가 매 tick 판정할 영역이 아니다.** 단발 loss 에 Emergency false-positive 를 내지 않기 위해 NaN/Inf 값 자체만 fault 로 본다 |
| **BMS flag 와 결합** | **독립 bump, worst-wins**. `bms_protection_to_grade` 와 별개 소스로 `bump(&mut highest, classify_thermal(...))` | 두 축 중 하나만 발화해도 grade 상승. BMS 고품질 환경에서는 flag 가 빠르고, 저품질 환경에서는 연속값 경로가 safety net |

### SafetySpeedLimit / MotionEnvelope / ThermalDemand 축 정리

세 축이 모두 온도를 참조하므로 의미를 분리하여 명시:

| 축 | 정의 위치 | 소스 | 작용 대상 | 축 성격 |
|----|----------|------|---------|--------|
| **SafetySpeedLimit** (본문 + Amendment #1 + **Amendment #3**) | AlarmGrade → `SafetySpeedLimit::for_grade` | (a) BMS flag · (b) contactor/interlock · (c) **thermal 연속값 (Amendment #3)** worst-wins | commanded velocity clamp (factor × cap) | **safety rating** — "얼마나 빨라도 되는가" |
| **MotionEnvelope** (Amendment #2) | `PowerEnvelope` / `DerateTable` → `MotionEnvelope` | BMS DCL + SoC + CellTemp 연속값 | accel cap + velocity_factor | **전기 화학 한계** — "얼마나 세게 가속해도 되는가" |
| **ThermalDemand** (TASK-103 Q5) | `HealthDemand::from_signals` | BMS ThermalRunaway flag + cell temp band | fleet 라우팅 (Monitor / Isolate / Evacuate) | **fleet routing** — "어디로 보내야 하는가" |

세 축은 **독립 연산** 되고 각자 다른 방향으로 전달된다. Amendment #3 은 (1) 에만 영향.

### 영향 주지 않는 것

- **Emergency short-circuit 경로**: `RobotRuntime::tick_with_envelope` 의 Emergency/Critical early-return 은 불변. thermal 이 Emergency 에 도달하면 기존 경로를 그대로 타게 된다.
- **MotionEnvelope DerateTable**: Amendment #2 의 덴케이팅 테이블 (SoC × Temp → factor) 는 그대로 유지. 목적이 다른 축이므로 `classify_thermal` 신설에도 제거/변경하지 않음. 두 경로가 동일 온도에서 동시 반응하는 것은 의도된 설계 (safety = velocity cap, envelope = accel cap).
- **ThermalDemand**: fleet routing 축은 Amendment #3 의 영향 없이 `HealthDemand::from_signals` 가 계속 판정. Amendment #3 의 임계값과 ThermalDemand 의 임계값 (Monitor 45 / Isolate 55 / Evacuate ThermalRunaway flag) 은 **의도적으로 다를 수 있다** (UI 설정 노출 시 두 축을 독립 파라미터로 취급).
- **BatteryStatus 스키마**: `max_cell_temp_c: f32` 스칼라 그대로 유지. ~~`From<&BmsTelemetry>` 의 `unwrap_or(25.0)` fallback 도 유지 — 초기 부트 / unit-test fixture 의 permissive default 역할.~~ **#350 정정(ADR 상식 점검 001–033 ③ ④ · Pulse `c2e323b5`)**: 변환은 `BatteryStatus::from_frame(frame, capabilities)` — 온도 = 셀과 팩 가운데 높은 값 · BMS 가 선언한 출처가 비거나 어느 값이든 NaN 이면 NaN → `BATTERY_TEMP_INVALID`(값 없음을 정상 25 °C 로 바꾸지 않는다) · 온도를 선언하지 않은 BMS 만 25 °C(지켜볼 온도가 없다).

### Driver contract (Amendment #3 가 의존하는 경계)

Amendment #3 의 `classify_thermal` 은 **BMS driver 의 transient-loss 흡수 책임** 을 전제로 한다. 즉 SafetyMonitor 가 매 tick 마다 "센서 데이터가 유효한가" 를 재판정하지 않고, driver 가 표면화한 상태를 신뢰한다.

이 경계는 특히 **serial 통신 기반 BMS driver** 에 중요하다. RS-232/485/CAN 등 line-of-sight serial link 는 본질적으로 1~2 cycle 의 단발 패킷 손실이 일반적이며, 이를 매번 Emergency 로 올리면 safety 가 false-positive 로 무력화된다.

| 상황 | driver 책임 | SafetyMonitor 입력 상태 | 결과 grade |
|------|-----------|----------------------|----------|
| **단발/간헐 serial 패킷 손실** (< N cycles) | **last-known-good 유지**, BatteryStatus 를 flap 시키지 않음 | `max_cell_temp_c` = 직전 유효 값 | 직전 grade 유지 (Emergency false-positive 없음) |
| **회복 불가 staleness** (초 이상) | `BmsProtectionFlags::CommunicationLost` 발행 | `max_cell_temp_c` = 마지막 유효 값 + `CommunicationLost` flag set | `bms_protection_to_grade` → **Danger** (TASK-103 Q2 기존 매핑, Amendment #3 경로와 worst-wins 독립) |
| **센서 HW 장애 (단선/교정 오류)** | `BmsProtectionFlags::SensorFault` 발행 또는 `max_cell_temp_c = NaN` 으로 surface | flag 경로 or NaN 경로 | flag → **Warning** (TASK-103 Q2), NaN → **Emergency** (Amendment #3) |
| **BMS 자체 미접속** (초기 부트 / 시뮬) | 어떠한 BatteryStatus 도 publish 하지 않거나, `BatteryStatus::UNKNOWN` 을 baseline 으로 반환 | `max_cell_temp_c = 25.0` (permissive default) | grade 영향 없음 (Healthy) — 시뮬/테스트 baseline 보존 |

**Driver 구현 지침 (BmsPort doc 에 반영될 계약)**:

1. 단발 serial 손실은 driver 내부 retry + last-known-good buffer 로 조용히 흡수한다. SafetyMonitor 가 알 필요 없다.
2. Driver 가 자체적으로 staleness window (예: 1~3 초) 를 판단하여 회복 불가로 판정되면 `CommunicationLost` flag 를 set 한다. 이 flag 는 SafetyMonitor 의 `bms_protection_to_grade` 경로로 자연스럽게 Danger grade 로 연결된다.
3. Driver 가 `max_cell_temp_c` 를 NaN 으로 surface 하는 것은 **"방금 측정한 값이 물리적으로 invalid"** 의미이지 "데이터 부재" 의미가 아니다. "데이터 부재" 는 (1) + (2) 로 처리한다.
4. BMS capability 에 temperature 보고가 포함되어 있으면 driver 는 반드시 cell_temperatures_c 또는 pack_temperature_c 중 하나는 non-empty 로 publish 해야 한다. 둘 다 비운 상태의 publish 는 contract 위반이며 ~~디버그 로그로 경고한다 (향후 capability verifier TASK 에서 강제화 검토)~~ **센서 고장(`BATTERY_TEMP_INVALID`)으로 올린다(#350 · `from_frame`)**. 같은 고장의 플래그 표면 `BMS_SENSOR_FAULT` 도 **Emergency** 로 올려 등급 하나로 맞춘다(Master 「권고대로」 #350 — 배터리 열 상태를 모르는 채 달리지 않는다 · 그 로봇만 서고 사람이 해제 · Pulse ⑦).

이 driver contract 는 BMS port 계약의 확장으로 간주하며, BmsPort / BmsTelemetry 의 rustdoc 에 반영된다 (TASK-125 Phase B 에서는 safety.rs 에 한정, 문서 확장은 별도 TASK 또는 Phase E 범위).

### 관련 산출물 (구현 후 갱신)

- `core/probe-robot/src/safety.rs` — `ThermalBand` enum + 4 field + `classify_thermal` + `set_thermal_thresholds` + `check()` bump 확장
- `core/probe-tests/src/safety_bms_integration.rs` — "저품질 BMS thermal ladder" 통합 시나리오 1건
- TASK-125.md — 본 amendment 수반 TASK, Phase A~E 로그
- `risk_register.md` RSK-009 상태 `Mitigating → Resolved` (Phase E 에서)
- `TASK-103.md` RV-103-01 Landing Resolved (Phase E 에서)

### 향후 독립 ADR 승격 기준

`classify_thermal` 이 아래 조건 중 하나를 만족할 때 별도 ADR 로 승격 검토:

1. 온도 소스가 BMS 외 **다른 sensor** (차체 ambient, 모터 winding temp, wireless charger coupling temp) 로 확장되어 구조적 multi-input 판정이 필요해지는 경우.
2. 단순 임계값 비교가 아닌 **시간 미분** (dT/dt rate-of-rise → ThermalRunaway 조기 탐지) 이나 **fusion rule** (BMS flag + cell temp + 셀 전압 drop 상관) 이 도입되는 경우.
3. 배터리 모델별 profile 을 coding-time 에 나열하여 build-time config 로 확장하는 경우 (현재는 runtime set_thermal_thresholds 만).

현재 시점에서는 이 amendment + TASK-125 essence 조합으로 충분. 별도 ADR 작성은 YAGNI.

---

## Amendment 2026-06-30 (#4, RSK-012, TASK-104) — 회생 제동 CCL 경계 (`max_regen_accel`)

### 배경

본문 + Amendment #2 의 `MotionEnvelope` 는 단일 `max_linear_accel` 필드로 가속도 cap 을 표현했다. 이는 **traction (가속, 방전)** 방향만 다루고 **regen (감속, 충전)** 방향을 구분하지 못한다. `shape_with_envelope` 의 감속 경로는 `profile.linear_decel` 만 사용했고, doc 주석은 "Regenerative-braking (CCL) limits are out of scope … will be addressed by a follow-up task" 로 명시했다 — 본 amendment 가 그 follow-up 이다.

물리적 문제: 회생 제동은 모터를 발전기로 써서 운동에너지를 **팩으로 충전 전류** 로 되돌린다. 저 SoH / 고 SoC / 저온 팩에서 BMS 가 강제하는 **CCL (charge current limit, `charge_current_limit_a`)** 보다 빠른 회생 감속이 발생하면 BMS 보호 차단 (charge overcurrent) 또는 bus 과전압 위험이 있다. CCL 자체는 TASK-101 Amendment 로 `BmsTelemetry` 에 이미 확보되어 있었고, 남은 작업은 **motion 계층 연결** 이었다.

### 결정 — regen cap 은 정상 모터 제동만, 비상정지는 기계식 브레이크

`MotionEnvelope` 에 **`max_regen_accel`** (regen 감속 cap, m/s²) 분리 필드를 추가한다. 단일 `PowerEnvelope` 가 DCL → `max_linear_accel`, **CCL → `max_regen_accel`** 를 대칭으로 유도한다 (`CCL ÷ amperes_per_mps2`, nominal cap). CCL 미보고 시 `max_regen_accel = INFINITY` (감속 무게이팅 — 근거 없는 감속 제한 금지).

**핵심 안전 경계 (이 amendment 의 본질):**

- `max_regen_accel` 은 **정상 (comfort) 모터 회생 제동** 만 캡한다. `shape_with_envelope` 의 linear/lateral 감속이 `min(profile.linear_decel, max_regen_accel)` 로 제한된다.
- **비상정지·`FULL_STOP` 은 regen 에 묶이지 않는다.** 멈추는 힘은 기계식 브레이크 (`brake_binding`, TASK-103 §S) 가 제공하며, 이는 운동에너지를 **열로 소산** 하므로 팩 충전 수용량과 무관하다. 따라서:
  - `MotionEnvelope::FULL_STOP.max_regen_accel = INFINITY` (0 이 아님 — 0 이면 감속 불가로 못 멈추는 위험).
  - `MotionEnvelope::new()` (3-arg) 기본값 `max_regen_accel = INFINITY` → 기존 동작 bit-identical 보존.
- **불변식:** "tighter envelope 가 *멈추는 속도* 를 늦춰선 안 된다" (본문 Amendment #2 의 감속 불간섭 원칙). regen cap 은 정상 주행 감속만 늦추고, 안전 정지 경로 (Emergency grade → SafetySpeedLimit factor 0 + brake engage) 는 무영향.

### 4축 정리 (Amendment #2/#3 표 확장)

| 축 | 입력 | 방향 | 안전 경계 |
|----|------|------|-----------|
| `SafetySpeedLimit` | AlarmGrade | velocity clamp | Emergency=factor 0 (정지) |
| `MotionEnvelope.max_linear_accel` | DCL | traction accel cap | 가속만, 감속 무영향 |
| **`MotionEnvelope.max_regen_accel` (#4)** | **CCL** | **regen decel cap** | **정상 제동만; 비상정지=기계식 브레이크 (regen 무관)** |
| `MotionEnvelope.velocity_factor` | SoC/Temp derate | velocity scale | — |

angular 감속은 `profile.angular_decel` 유지 (회전 회생은 2차, CCL→accel 변환은 병진 기준).

### 영향 주지 않는 것

- **비상정지 경로 불변:** Emergency AlarmGrade → factor 0 + `brake_binding` engage 는 그대로. regen cap 은 이 경로를 거치지 않음.
- **`is_full_stop` 술어 불변:** traction/velocity 3필드만 검사 (regen 은 braking cap 이라 motion-enabling 아님, FULL_STOP 에서도 INFINITY).
- **기존 동작 보존:** `new()` 3-arg 호출처 전부 regen=INFINITY → `min(profile.decel, INF)=profile.decel` → 감속 bit-identical. 381 tests 회귀 0.

### 관련 산출물

- `core/probe-robot/src/envelope.rs` — `MotionEnvelope.max_regen_accel` 필드 + `new_with_regen` + UNRESTRICTED/FULL_STOP/min/doc (4 신규 테스트)
- `core/probe-robot/src/power_envelope.rs` — `compute` 에 CCL → `max_regen_accel` 결선 (2 신규 테스트)
- `core/probe-robot/src/motion.rs` — `shape_with_envelope` linear/lateral 감속에 regen cap (2 신규 테스트)
- `risk_register.md` RSK-012 `Open → Resolved`

### 향후 독립 ADR 승격 기준

1. regen 회수 에너지를 **충전 스케줄링/SoC 회복** 과 연동하여 fleet 에너지 정책에 피드백하는 경우 (현재는 안전 cap 만).
2. 기계식 브레이크 마모/페이드 모델을 도입하여 "비상정지도 무제한 아님" 으로 정밀화하는 경우 (현재는 기계식=무제한 가정).
