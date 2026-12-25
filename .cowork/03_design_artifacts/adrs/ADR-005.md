# ADR-005: ISO 3691-4 기반 안전 레벨별 속도 제한

## ADR ID
`ADR-005`

## 제목
안전 등급별 속도 제한에 ISO 3691-4 이중 제한 방식(비례 감속 + 절대 상한)을 채택한다. 등급은 다섯(Caution · Warning · Danger · Emergency · Critical)이고,
배터리가 정하는 가속 · 회생 감속 한계(`MotionEnvelope`)는 이 속도 제한과 따로 계산해 차례로 합성한다. 온도 등급은 BMS 플래그와 독립으로 연속값에서 직접 판정한다.

## 상태
**Accepted — 통합본 (#438)**. 원안(#014)과 개정 넷(#1 #029 · #2 #036 · #3 #048 · #4 2026-06-30)과 #350 정정을 ADR-066 의 선례대로 **현재 결정 하나로 다시 썼다**
(TASK-245 · Master #438 「진행」). 원안에는 결정 번호가 없었으므로 이 판이 D1 – D10 을 새로 붙였다. 옛 절과 개정은 맨 아래 §개정 이력에 한 줄씩 남는다 —
다른 문서의 옛 인용(「Amendment #N」 · 「Am.N」 · 「본문」)은 그 표로 이 판의 자리를 찾는다. 원문 전체는 git 이력에 있다
(`git show cdc5d5d2:.cowork/03_design_artifacts/adrs/ADR-005_Safety_Speed_Limit_ISO3691-4.md`).

다른 ADR 이 정본인 자리가 둘 있다. 등급별 **운전과 해제**(Danger = 일시정지 · Emergency = 래치 · 사람이 해제)는
[ADR-079](ADR-079_Robot_State_Is_State_Control_Plus_Alarm_Control.md) D4 · D18 이 정본이고, **짐 · 총중량이 정상 감속과 진행 저크를 좁히는 일**과
감속에 맞춘 최고 속도는 [ADR-099](ADR-099_A_Robot_Drives_As_Its_Load_Needs.md) D1 · D7 · D8 이 정본이다 — 이 문서는 속도 제한 표와 배터리 쪽 한계의 몫만 적는다.

## 날짜
2026-04-05(원안) · 2026-04-18(개정 #1 · #2) · 2026-04-23(개정 #3) · 2026-06-30(개정 #4) · 2026-11-15(통합)

## 맥락

- AGV/AMR 의 안전 속도 제한은 로봇 운영에서 가장 중요한 안전 기능이고, 모든 안전 관련 속도 제어 로직이 이 모델에 의존한다(안전 스캐너 존 · 로컬 플래너 ·
  관제의 속도 조율이 이 구조 위에 선다).
- 현장에서 흔한 방식은 등급별 **비례 감속만** 거는 것이다(정지 / `max_speed × 0.3` / `max_speed × 0.6`). 비례 감속만으로는 **설정 오류를 막지 못한다** —
  `max_speed = 40 m/s` 로 잘못 설정되면 `× 0.3 = 12 m/s` 가 나온다.
- ISO 3691-4:2020(무인 산업용 트럭 안전 요구사항) §5.3.4 는 안전 등급 속도 감시에서 **절대 속도 상한**을 요구한다 — 안전 영역마다 최대 허용 속도를 정하고
  넘으면 즉시 감속하거나 정지한다.
- 온도 등급을 BMS `protection_flags` 에만 기대면 안전의 가장 약한 고리가 BMS 벤더의 품질이 된다 — 저품질 BMS IC 가 플래그를 올리지 않으면 셀이 60 °C 를
  넘어도 Emergency 가 서지 않는다(RSK-009 · High). `BatteryStatus` 는 이미 온도 연속값을 들고 있었다.
- 회생 제동은 모터를 발전기로 써서 운동에너지를 **팩의 충전 전류**로 되돌린다. 수명이 줄었거나 · 가득 찼거나 · 차가운 팩에서 BMS 가 강제하는
  CCL(충전 전류 한계 · `charge_current_limit_a`)보다 빠르게 회생 감속하면 BMS 보호 차단(충전 과전류)이나 버스 과전압 위험이 있다(RSK-012).

## 결정

### 속도 제한 (등급 → 속도)

**D1. 이중 제한.** `effective_speed = min(commanded × factor, absolute_cap)` — 정상 때는 비례 감속이, 설정이 틀렸을 때는 절대 상한이 막는다.
- `SafetySpeedLimit` 이 factor 와 절대 상한(선속도 · 각속도)을 함께 들고 `apply()` 로 `VelocityCommand` 에 건다.
- `SafetyMonitor::speed_limit()` 이 지금 등급의 `SafetySpeedLimit` 을 낸다(`SafetySpeedLimit::for_grade`).
- `VelocityCommand::scaled()` / `clamped()` 가 비례 감속과 절대 제한을 거는 헬퍼다.

**D2. 등급은 다섯이고, 표는 아래와 같다.**

| 등급 | Factor | 선속도 상한 (m/s) | 각속도 상한 (rad/s) | 뜻 · 운전과 해제 | 트리거 예시 |
|---|---|---|---|---|---|
| `Caution` | 0.8 | 1.2 | 0.8 | 경미한 이상 · 감속 | 배터리 20 % 이하 · 미세한 위치 추정 열화 |
| `Warning` | 0.5 | 0.7 | 0.4 | 뚜렷한 저하 · 감속 | 배터리 15 % 이하 · 센서 값이 낡음 · 안전 스캐너 경고 필드 침범(감속하며 계속 간다) |
| `Danger` | 0.2 | 0.3 | 0.2 | 준임계 · **운전 = 일시정지**(작업 유지 · 조건이 풀리면 이어서) | 배터리 8 % 이하 · 안전 스캐너 SW 프로텍션 필드 침범 |
| `Emergency` | 0.0 | 0.0 | 0.0 | 즉시 정지 · **래치 — 조건이 풀린 뒤 사람이 해제** | E-Stop · 배터리 3 % 이하 · 안전 스캐너 HW 프로텍션 필드 침범 |
| `Critical` | 0.0 | 0.0 | 0.0 | 즉시 정지 · **복구 불가 — 서비스 필요** | 엔코더 고장 · 펌웨어 이상 · 영구 하드웨어 결함 |

- 등급별 운전과 해제의 정본 = ADR-079 D4. 안전 스캐너의 필드 층(경고 · SW 프로텍션 · HW 프로텍션)은 ADR-079 D18 이 정한다. Danger 의 운전은 일시정지이고, 표의 Danger 속도 상한(0.2 · 0.3 · 0.2)은 `SafetySpeedLimit` 의 값으로 남는다.
- 어느 알람 코드가 어느 등급인지는 이 표가 아니라 ADR-079 의 알람 표(D2 — 카탈로그 기본값 + 모델 설정 덮어쓰기)가 정한다. 위 트리거는 예시다.
- 「제한 없음」(`factor = 1.0` · 상한 ∞)은 등급의 한 값이 아니다 — `Option<AlarmGrade>::None` → `SafetySpeedLimit::NONE` 으로 나타낸다.

**D3. 순서는 `Caution < Warning < Danger < Emergency < Critical` 이다.** `AlarmGrade` 는 `PartialOrd` / `Ord` 를 선언 순서대로 파생한다.
- Emergency 와 Critical 은 속도 제한이 **정확히 같다**(`SafetySpeedLimit::for_grade(Some(Emergency)) == for_grade(Some(Critical))`). 차이는 속도가 아니라 수명
  주기와 알람 집계에서 난다 — Emergency 는 래치된 하드 스톱(사람이 해제), Critical 은 서비스 · 수리 전까지 동작 금지다.
- 둘이 동시에 서면 `AlarmManager::highest_grade()` 가 Critical 을 낸다 — Emergency 가 Critical 을 가리지 않도록 Critical 을 더 높게 둔다.
- 운영 코드는 `grade >= AlarmGrade::Emergency` 같은 순서 비교 대신 `grade.is_full_stop()` / `grade.is_operational()` 헬퍼를 먼저 쓴다(등급을 다시 늘어놓을 때
  회귀를 막는다).

### 파이프라인 위치

**D4. 속도 제한은 `VelocityShaper` 의 상류다.**

```
planner (+ 도착 감속)
  ↓
safety_limit.apply(&cmd)               ← 등급 기반 (D1 – D3) · factor × 상한으로 명령 속도를 자른다
  │                                       등급 판정의 입력 셋 · 가장 나쁜 것이 이긴다:
  │                                         (a) bms_protection_to_grade  (BMS 플래그)
  │                                         (b) contactor_* / interlock
  │                                         (c) classify_thermal          (온도 연속값 · D7)
  ↓
VelocityShaper::shape_with_envelope()  ← MotionEnvelope 기반 (D5 · D10)
  │                                       ├── max_linear_accel / max_angular_accel (가속 한계)
  │                                       ├── max_regen_accel (정상 회생 감속 한계)
  │                                       └── velocity_factor (목표 속도 비율 + 실효 최대 속도)
  ↓
SteeringServo (+ 케이블 보호)
  ↓
Motor → FK → Localization
```

### 배터리가 정하는 한계 (`MotionEnvelope`)

**D5. `MotionEnvelope` 은 속도 제한과 직교하는 축이고, 둘은 차례로 합성한다.** `SafetySpeedLimit` 은 등급으로 명령 속도를 자르고, `MotionEnvelope` 은
`VelocityShaper` 안에서 가속 한계와 속도 비율을 좁힌다. 배터리 쪽 원천은 `PowerEnvelope` 이 `BatteryStatus`(SoC · 팩 전류 · 셀 온도 · DCL)에서 낸다.

| 입력 | 영향 |
|---|---|
| BMS `discharge_current_limit_a`(DCL · 방전 전류 한계) | 있으면 DCL 을 먼저 써서 `max_linear_accel` / `max_angular_accel` 을 낸다 |
| DCL 미제공 | `DerateTable`(SoC × 셀 온도 → factor)로 대신한다 |
| SoC < 10 % | factor 0.5 |
| SoC 10 – 20 % | factor 0.8 |
| 셀 온도 55 – 60 °C 또는 -10 – 0 °C | factor 0.2 |
| 셀 온도 > 60 °C 또는 < -10 °C | factor 0.0 |

- 이 표는 **알람 등급을 세우지 않는다** — 온도 알람은 D7 의 `classify_thermal` 이 세운다(`DerateTable::is_temperature_*` 는 `power_envelope.rs` 시험 밖에서 쓰지 않는다).
- 왜 한 구조체로 묶지 않았는가: 묶으면 「등급 판정이 SoC 를 읽어 등급을 정한다」 같은 결합이 생겨 등급의 순수한 안전 의미가 흐려진다.

  | 차원 | `SafetySpeedLimit` | `MotionEnvelope` |
  |---|---|---|
  | 트리거 | 알람 등급(이산 · 다섯 단계) | BMS 연속 상태(SoC · 온도의 연속 함수) |
  | 대상 | 명령 속도 | 가속 한계 · 정상 회생 감속 한계 · 속도 비율 |
  | 뜻 | 「얼마나 빨라도 되는가」(안전 등급) | 「얼마나 세게 가속 · 회생 감속해도 되는가」(전기 화학 한계) |
  | 복구 | 등급이 내려가면 원복(Emergency · Critical 의 해제는 D2) | 배터리 상태가 나아지면 연속적으로 원복 |

- **배터리 밖의 원천**(운반물 · 총중량 · 현장 튜닝)이 봉투의 축(속도 · 가속 · 정상 감속 · 회전 가속 · 횡가속 · 진행 저크)을 좁히는 일은 이 문서가 아니라
  ADR-099 D1 이 정한다(축마다 출처의 가장 낮은 값 · `MotionEnvelope::min`). 짐은 정상 감속과 진행 저크를 좁힌다(ADR-099 D7 · D8).

**D6. 멈추는 길은 봉투가 늦추지 않는다.** 봉투가 좁아져도 **멈추는 속도**가 늦어지지 않는다는 불변식이다.
- `RobotRuntime::tick_with_envelope` 의 Emergency / Critical 갈래는 봉투를 읽기 전에 돌아간다 — 빠른 정지 경로는 BMS 상태와 무관하게 보장된다. 온도가
  Emergency 에 닿아도(D7) 이 경로를 그대로 탄다.
- 비상정지 · 안전 정지는 배터리도 짐도 묶지 않는다(D10 · ADR-099 D7). 봉투가 좁히는 것은 정상 주행의 가속과 정상 감속이다.

### 온도 등급의 독립 경로

**D7. `SafetyMonitor` 가 온도 연속값에서 등급을 직접 판정한다(`classify_thermal`).** BMS 플래그 경로(`bms_protection_to_grade`)와 **별개 원천**이고, 둘은
`bump(&mut highest, …)` 로 합쳐져 가장 나쁜 쪽이 이긴다 — 둘 중 하나만 서도 등급이 오른다. 고품질 BMS 에서는 플래그가 빠르고, 저품질 BMS 에서는 연속값
경로가 안전망이다. 바뀌는 자리는 `SafetyMonitor::check` 안뿐이다(D4).

| 항목 | 값 | 근거 |
|---|---|---|
| 원천 | `battery.max_cell_temp_c: f32` 스칼라 하나. `BatteryStatus::from_frame(frame, capabilities)` 가 **셀과 팩 가운데 높은 값**으로 미리 집계한다 | `SafetyMonitor` 는 스칼라 하나만 읽으면 「셀 최댓값 + 팩 상한」 의도가 충족된다 · `BatteryStatus` 스키마는 그대로 |
| 기본 임계값 | Warning 50 °C · Danger 55 °C · Emergency 60 °C(높은 쪽) · Emergency -10 °C(낮은 쪽) | 일반 Li-ion / NMC 기준 |
| 설정 가능 | `SafetyMonitor::set_thermal_thresholds(warning, danger, emergency, low_emergency)` 로 런타임에 바꾼다. 뒤에 관리 화면에서 배터리 프로파일별로 낸다 | 배터리 모델(LiFePO4 · NMC · LTO)마다 안전 임계값이 다르다 — 하드코딩은 가장 약한 고리를 프로젝트 자신으로 옮긴다 |
| 단계 수 | 셋(Warning · Danger · Emergency). Caution 은 없다 | Caution 은 `DerateTable` factor 0.8 과 뜻이 겹친다 · 등급 축은 안전 등급 축으로 둔다 |
| 히스테리시스 | Danger → Warning 으로 내려올 때 2 °C. Emergency · Warning 진입은 즉시 | SoC 밴드(`BAND_HYSTERESIS_DELTA = 0.03`)의 선례 · 정상 복귀 때 떨림을 막는다 |
| 센서 고장 | 값이 NaN 이거나 유한하지 않으면 **Emergency**(`BATTERY_TEMP_INVALID`). 「데이터 없음」은 `SafetyMonitor` 가 아니라 드라이버의 몫이다(D9) | SoC `classify_soc` 의 NaN / Inf → Emergency 선례 · 한 번의 패킷 손실에 Emergency 오탐을 내지 않는다 |

- **값이 없음을 정상 25 °C 로 바꾸지 않는다.** BMS 가 온도를 재겠다고 선언해 놓고 그 출처를 비우거나 어느 값이든 NaN 이면 `max_cell_temp_c` 는 NaN 이 되고
  `BATTERY_TEMP_INVALID` 가 선다. 온도를 선언하지 않은 BMS 만 25 °C 로 읽는다(지켜볼 온도가 없다).
- `DerateTable`(D5)은 그대로 둔다. 같은 온도에 두 경로가 함께 반응하는 것은 의도한 설계다(안전 = 속도 상한 · 봉투 = 가속 한계).

**D8. 온도 · 배터리를 읽는 축은 따로 계산하고 각자 다른 곳으로 간다.**

| 축 | 정의 위치 | 원천 | 작용 대상 | 성격 |
|---|---|---|---|---|
| `SafetySpeedLimit` (D1 – D3 · D7) | 등급 → `SafetySpeedLimit::for_grade` | (a) BMS 플래그 · (b) 컨택터 / 인터록 · (c) 온도 연속값 — 가장 나쁜 것 | 명령 속도(factor × 상한) | **안전 등급** — 「얼마나 빨라도 되는가」 · Emergency = factor 0(정지) |
| `MotionEnvelope.max_linear_accel` (D5) | `PowerEnvelope` → `MotionEnvelope` | DCL | 구동 가속 한계 | **전기 화학 한계** — 가속만 묶는다 |
| `MotionEnvelope.max_regen_accel` (D10) | `PowerEnvelope` → `MotionEnvelope` | CCL | 정상 회생 감속 한계 | 정상 제동만 · 비상정지 = 기계식 브레이크(회생과 무관) |
| `MotionEnvelope.velocity_factor` (D5) | `PowerEnvelope` / `DerateTable` | SoC · 셀 온도 | 속도 비율 | 전기 화학 한계 |
| `ThermalDemand` (TASK-103 Q5) | `HealthDemand::from_signals` | BMS ThermalRunaway 플래그 + 셀 온도 구간 | 관제 라우팅(Monitor · Isolate · Evacuate) | **관제 라우팅** — 「어디로 보내야 하는가」 |

- `ThermalDemand` 의 임계값(Monitor 45 · Isolate 55 · Evacuate = ThermalRunaway 플래그)과 D7 의 임계값은 **일부러 다를 수 있다** — 화면에 설정으로 낼 때 두
  축을 독립 파라미터로 다룬다.

### Driver contract

**D9. `classify_thermal` 은 BMS 드라이버가 순간 손실을 흡수한다는 전제에 선다.** `SafetyMonitor` 는 매 주기 「센서 데이터가 유효한가」를 다시 판정하지 않고
드라이버가 드러낸 상태를 믿는다. 직렬 통신(RS-232 / 485 / CAN) BMS 는 한두 주기의 단발 패킷 손실이 흔하고, 그때마다 Emergency 를 올리면 안전이 오탐으로
무력해진다.

| 상황 | 드라이버의 책임 | `SafetyMonitor` 가 보는 것 | 등급 |
|---|---|---|---|
| 단발 · 간헐 패킷 손실(N 주기 미만) | 마지막 유효 값을 유지하고 `BatteryStatus` 를 흔들지 않는다 | `max_cell_temp_c` = 직전 유효 값 | 직전 등급 유지 |
| 회복되지 않는 끊김(초 단위 이상) | `BmsProtectionFlags::CommunicationLost` 를 올린다 | 마지막 유효 값 + `CommunicationLost` | `bms_protection_to_grade` → **Danger**(D7 경로와 독립 · 가장 나쁜 것) |
| 센서 하드웨어 고장(단선 · 교정 오류) | `BmsProtectionFlags::SensorFault` 를 올리거나 `max_cell_temp_c = NaN` 으로 드러낸다 | 플래그 또는 NaN | 어느 쪽이든 **Emergency**(`BMS_SENSOR_FAULT` · `BATTERY_TEMP_INVALID`) |
| BMS 미접속(초기 부트 · 시뮬) | `BatteryStatus` 를 발행하지 않거나 `BatteryStatus::UNKNOWN` 을 기준값으로 낸다 | `max_cell_temp_c = 25.0` | 영향 없음(시뮬 · 시험의 기준값 보존) |

드라이버 구현 지침(BMS 포트 계약의 확장 — `BmsPort` / `BmsTelemetry` 문서 주석에 반영한다):
1. 단발 손실은 드라이버 안의 재시도 + 마지막 유효 값 버퍼로 조용히 흡수한다. `SafetyMonitor` 가 알 필요가 없다.
2. 드라이버가 스스로 끊김 창(예: 1 – 3 초)을 판단해 회복 불가로 보면 `CommunicationLost` 를 올린다. 이 플래그가 `bms_protection_to_grade` 로 Danger 가 된다.
3. `max_cell_temp_c` 를 NaN 으로 드러내는 것은 **「방금 잰 값이 물리적으로 무효」**라는 뜻이지 「데이터 없음」이 아니다. 「데이터 없음」은 1 · 2 로 처리한다.
4. BMS 가 온도 보고를 선언했으면 드라이버는 `cell_temperatures_c` 나 `pack_temperature_c` 가운데 하나는 채워 발행한다. 둘 다 비운 발행은 계약 위반이고
   **센서 고장(`BATTERY_TEMP_INVALID`)으로 올린다.** 같은 고장의 플래그 표면 `BMS_SENSOR_FAULT` 도 Emergency 로 맞춘다 — 원인 하나에 등급 하나다(Master #350
   「권고대로」: 배터리 열 상태를 모르는 채 달리지 않는다 · 그 로봇만 서고 사람이 해제한다).

### 회생 감속 한계

**D10. 회생 감속 한계 `max_regen_accel` 은 정상 모터 제동만 묶고, 비상정지는 기계식 브레이크다.**
- `MotionEnvelope` 에 `max_regen_accel`(회생 감속 한계 · m/s²) 필드를 따로 둔다. `PowerEnvelope` 하나가 DCL → `max_linear_accel`, **CCL → `max_regen_accel`**
  을 대칭으로 낸다(`CCL ÷ amperes_per_mps2` · 정격 상한). CCL 을 보고하지 않으면 `max_regen_accel = INFINITY` 다(근거 없이 감속을 제한하지 않는다).
- `shape_with_envelope` 의 선속도 · 횡방향 감속은 `min(profile.linear_decel, max_regen_accel)` 로 제한된다. 회전 감속은 회생 한계로 묶지 않는다(회전 회생은
  2 차이고 CCL → 가속도 변환은 병진 기준이다).
- **비상정지 · `FULL_STOP` 은 회생에 묶이지 않는다.** 멈추는 힘은 기계식 브레이크(`brake_binding`)가 내고, 운동에너지를 **열로** 내보내므로 팩의 충전 수용량과
  무관하다. 그래서 `MotionEnvelope::FULL_STOP.max_regen_accel = INFINITY` 다(0 이면 감속을 못 해 멈추지 못한다). 인자 셋의 `MotionEnvelope::new()` 기본값도
  `INFINITY` 다.
- `is_full_stop` 판정은 가속 둘과 속도 비율, 세 필드만 본다 — 회생 한계는 제동 쪽 한계라 움직임을 허락하는 값이 아니다.
- Emergency 등급 → factor 0 + `brake_binding` 체결 경로는 회생 한계를 지나지 않는다.
- 회생 한계 때문에 정상 감속이 낮아졌을 때 **최고 속도를 낮추는 규칙**과, 회생 없이도 감속하는 모델(`brakes_without_regen`)에서 이 한계가 정상 감속을 묶지
  않는 것은 ADR-099 D7 이 정본이다(출처를 가리지 않는다 — 운반물 · 총중량 · 배터리 모두 같은 규칙).

## 대안

| 대안 | 장점 | 단점 | 판정 |
|---|---|---|---|
| 비례 감속만 | 단순 | 설정 오류 때 안전을 보장하지 못한다 | 기각 — ISO 3691-4 미준수 |
| 절대 상한만 | 설정 오류 방어 | 정상 프로파일에서 지나치게 묶일 수 있다 | 기각 — 유연성 부족 |
| **이중 제한** | 정상 때 비례 · 이상 때 상한 방어 | 파라미터가 두 배 | **채택** |

## 결과

- **속도 제한**: `SafetySpeedLimit`(factor + 절대 상한) · `SafetyMonitor::speed_limit()` · `VelocityCommand::scaled()` / `clamped()` · 런타임 틱의
  `safety_limit.apply()` · `AlarmGrade` 다섯 등급과 `is_full_stop` / `is_operational`(`core/probe-robot/src/types.rs`).
- **봉투**: `core/probe-robot/src/envelope.rs`(`MotionEnvelope` · `UNRESTRICTED` / `FULL_STOP` · `max_regen_accel` · `new_with_regen`) ·
  `core/probe-robot/src/power_envelope.rs`(`PowerEnvelope` + `DerateTable` · DCL / CCL 결선) · `core/probe-robot/src/motion.rs`(`VelocityShaper::shape_with_envelope`) ·
  `core/probe-robot/src/runtime.rs`(`RobotRuntime::tick_with_envelope`) · `core/probe-runtime/src/thread.rs`(`SharedHealthState`) ·
  `core/probe-runtime/src/control_thread.rs`(매 틱 `health_state.envelope()` → `tick_with_envelope`).
- **온도**: `core/probe-robot/src/safety.rs`(`ThermalBand` · `classify_thermal` · `set_thermal_thresholds` · `check()` 의 bump) ·
  `core/probe-robot/src/snapshot.rs`(`BatteryStatus::from_frame`) · `core/probe-tests/src/safety_bms_integration.rs`(「저품질 BMS 온도 사다리」 통합 시나리오).
- **위험 등록부**: RSK-009(온도 등급이 BMS 플래그에만 의존)와 RSK-012(회생 제동 CCL)의 완화가 D7 · D10 이다([risk_register.md](../../02_project_definition/risk_register.md)).
- **별도 ADR 로 올리는 기준(후속 후보)**
  - 봉투: ① BMS 밖의 출처가 봉투를 넣기 시작할 때 — **운반물 · 총중량으로 실현됐고 ADR-099 가 그 ADR 이다** ② 봉투 스키마가 구조적으로 넓어질 때(예시였던
    `max_regen_accel` 은 D10 으로 이 문서 안에 들어왔다 · 축별 factor) ③ 다른 서브시스템(호스트 연동 · OTA 정책)이 봉투를 명시적으로 참조 · 조작할 때.
  - 온도: ① 온도 원천이 BMS 밖의 센서(차체 주변 · 모터 권선 · 무선 충전 결합부)로 넓어져 여러 입력의 판정이 필요할 때 ② 임계값 비교가 아니라 시간
    미분(dT/dt → 열 폭주 조기 탐지)이나 융합 규칙(BMS 플래그 + 셀 온도 + 셀 전압 강하)이 들어올 때 ③ 배터리 모델별 프로파일을 빌드 시점 설정으로 넓힐 때
    (지금은 런타임 `set_thermal_thresholds` 뿐).
  - 회생: ① 회생으로 되찾은 에너지를 충전 스케줄링 · SoC 회복과 이어 관제 에너지 정책에 되먹일 때(지금은 안전 한계만) ② 기계식 브레이크의 마모 · 페이드
    모델을 넣어 「비상정지도 무제한이 아니다」로 정밀하게 할 때(지금은 기계식 = 무제한 가정).

## 개정 이력 — 한 줄 요약 (옛 인용 → 이 판의 자리)

원안과 개정에는 결정 번호가 없었다. 「옛 자리」 칸은 원문의 절 이름이다.

| 개정 | 옛 자리 | 요지 | 이 판 |
| --- | --- | --- | --- |
| 원안 #014 | §결정 머리 | 이중 제한 `min(commanded × factor, absolute_cap)` | D1 |
| 원안 #014 | §결정 「4 단계 AlarmGrade」 표 | Emergency 0.0 · Warning 0.3 / 0.5 / 0.3 · Caution 0.6 / 1.0 / 0.6 · Info 1.0 / ∞ | **정정(개정 #1)** → D2(다섯 등급 · 값 조정 · Info 는 등급이 아니라 `None`) |
| 원안 #014 | §결정 「구현 구조」 | `SafetySpeedLimit` · `speed_limit()` · `scaled()` / `clamped()` | D1 |
| 원안 #014 | §결정 「파이프라인 위치」 | `planner → safety_limit.apply() → VelocityShaper → …` | D4 |
| 원안 #014 | §고려한 대안 | 비례만 · 상한만 · 이중 제한 | §대안 |
| 원안 #014 | §결과 | 「Critical → Emergency 리네이밍 · Caution 추가(4 단계)」 | **정정(개정 #1)** → D2 · D3(Critical 은 Emergency 위의 별도 등급) |
| 원안 #014 | §결과 · §참조 | 구조체 · 헬퍼 · 틱 교체 · ISO 3691-4 §5.3.4 · TASK-027 | §결과 · §맥락 · §관련 |
| 원안 #014 | §ADR 필요성 판단 | 모든 안전 속도 로직이 이 모델에 의존 · 뒤의 확장이 이 구조 위에 선다 | §맥락 |
| #1 #029 | 「현행 AlarmGrade (5 단계)」 표 | 다섯 등급의 factor · 상한 · `None` → `NONE` | D2 |
| #1 #029 | 같은 표 · 「Ordering」 | Emergency = 「복구 가능 · 조건이 풀리면 자동 복구」 | **정정(#350 · ADR-079 D4)** → D2 · D3(래치 · 사람이 해제) |
| #1 #029 | 「Ordering: Critical > Emergency」 | 순서 · `highest_grade()` · `is_full_stop` / `is_operational` | D3 |
| #1 #029 | 「비교: Emergency vs Critical 속도 출력」 | 두 등급의 `SafetySpeedLimit` 은 같다 | D3 |
| #1 #029 | 「변경 기록」 | 개정 날짜 목록 | 이 표 · §날짜 |
| #2 #036 | 「배경」 · 「왜 분리했는가」 | `MotionEnvelope` = 직교 축 · 차례로 합성 · 분리 이유 표 | D5 |
| #2 #036 | 「현행 파이프라인」 | `shape_with_envelope` 의 자리 | D4 |
| #2 #036 | 「트리거 원천」 표 | DCL 우선 · `DerateTable` · SoC · 온도 factor | D5 |
| #2 #036 | 같은 표의 온도 칸 | 「+ Warning AlarmGrade 별도」 · 「+ Emergency」 | **정정(#350)** → D5 · D7(이 표는 등급을 세우지 않는다 · 55 °C = Danger) |
| #2 #036 | 분리 표 「감속 = 영향 없음」 · 「jerk 무관」 · 「decel cap = profile 유지」 · 「jerk limit 은 envelope 와 독립」 | 봉투는 감속과 저크를 건드리지 않는다 | **갈음(개정 #4 · ADR-099 #334)** → D5 · D6 · D10(회생 한계와 짐이 정상 감속을, 짐이 진행 저크를 좁힌다 · 비상정지는 그대로 무구속) |
| #2 #036 | 「영향 주지 않는 것」 Emergency / Critical short-circuit | 정지 갈래는 봉투를 읽기 전에 돌아간다 | D6 |
| #2 #036 | 「관련 산출물」 · 「승격 기준」 | 파일 목록 · 별도 ADR 기준 셋 | §결과(기준 ① = ADR-099 로 실현) |
| #3 #048 | 「배경」 | BMS 플래그에만 의존 · RSK-009 | §맥락 · D7 |
| #3 #048 | 「현행 파이프라인에서의 위치」 | 등급 판정 입력이 둘 → 셋 | D4 |
| #3 #048 | 「`classify_thermal` 규약」 표 | 임계값 · 설정 가능 · 단계 셋 · 히스테리시스 · NaN → Emergency · 독립 bump | D7 |
| #3 #048 | 같은 표 「소스」 칸 · 「영향 주지 않는 것」 BatteryStatus 줄 | `From<&BmsTelemetry>` · `unwrap_or(25.0)` 을 너그러운 기본값으로 유지 | **기각(#350)** → D7(`from_frame` · 값 없음 = NaN → `BATTERY_TEMP_INVALID` · 선언 없는 BMS 만 25 °C) |
| #3 #048 | 「축 정리」 표 · 「영향 주지 않는 것」 | 세 축은 독립 · `DerateTable` 유지 · `ThermalDemand` 임계값은 다를 수 있다 | D8 · D7 · D6 |
| #3 #048 | 「Driver contract」 표 · 지침 1 – 3 | 순간 손실은 드라이버가 흡수 · `CommunicationLost` → Danger · NaN 의 뜻 | D9 |
| #3 #048 | 「Driver contract」 센서 고장 줄 | 플래그 → Warning · NaN → Emergency | **정정(#350)** → D9(둘 다 Emergency) |
| #3 #048 | 「Driver contract」 지침 4 | 둘 다 비운 발행 = 디버그 로그로 경고 | **정정(#350)** → D9(센서 고장으로 올린다) |
| #3 #048 | 「관련 산출물」 · 「승격 기준」 | 파일 목록 · 별도 ADR 기준 셋 | §결과 |
| #4 2026-06-30 | 「결정」 | `max_regen_accel` · CCL 대칭 유도 · 미보고 = `INFINITY` · 정상 제동만 · 비상정지 = 기계식 브레이크 · 불변식 | D10 · D6 |
| #4 2026-06-30 | 「4 축 정리」 표 | 축 넷의 입력 · 방향 · 안전 경계 | D8 |
| #4 2026-06-30 | 회전 감속 줄 · 「영향 주지 않는 것」 | 회전 감속은 묶지 않는다 · 비상정지 경로 · `is_full_stop` · 기존 동작 보존 | D10 |
| #4 2026-06-30 | 「관련 산출물」 · 「승격 기준」 | 파일 목록 · 별도 ADR 기준 둘 | §결과 |
| #350 | 개정 #1 표 · 「Ordering」의 주석과 정정 | Danger 의 운전 = 일시정지 · Emergency = 래치(ADR-079 D4 · Amendment 2) | D2 · D3 |
| #350 | 개정 #2 표 · 개정 #3 의 정정 넷 | 온도 등급은 `classify_thermal` · `from_frame` · 빈 온도 = 센서 고장 · `BMS_SENSOR_FAULT` = Emergency | D5 · D7 · D9 |
| ADR-099 #334 | 개정 #2 「영향 주지 않는 것」 끝 줄 | 짐 · 총중량이 정상 감속 · 진행 저크를 좁힌다 · 감속이 낮으면 최고 속도를 낮춘다 | D5 · D6 · D10(정본 = ADR-099) |
| 머리 표지 | 문서 머리의 Amendment #1 · #2 안내 두 줄 · 상태 절의 개정 색인 | 「개정 표를 정답으로 본다」 | 이 판의 §상태 |

## 관련
- ISO 3691-4:2020 §5.3.4(안전 등급 속도 감시) · 6 영역 도메인 분석 §1.3(원문 로컬 보관).
- [ADR-079](ADR-079_Robot_State_Is_State_Control_Plus_Alarm_Control.md)(등급 → 행동 · 알람 표) · [ADR-099](ADR-099_A_Robot_Drives_As_Its_Load_Needs.md)(짐이
  좁히는 축 · 감속에 맞춘 최고 속도 · 저크) · [ADR-096](ADR-096_A_Link_May_Be_A_Curve.md) D8(곡선 횡가속).
- [TASK-027](../../04_implementation/tasks/TASK-027.md)(안전 등급별 속도 제한) · [TASK-103](../../04_implementation/tasks/TASK-103.md)(§Q7 `PowerEnvelope` ·
  Phase G · Q2 플래그 → 등급 · Q5 `ThermalDemand`) · [TASK-125](../../04_implementation/tasks/TASK-125.md)(온도 독립 경로) · TASK-104(회생 한계) ·
  TASK-101(`BmsTelemetry` 의 CCL) · RSK-009 · RSK-012.
- #350 정정의 근거 = [adr_sanity_2026-10-24.md](../design_notes/adr_sanity_2026-10-24.md)(001 – 033 ③ ④ · 유형 4).
