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
`Accepted` (2026-04-18 amended #1 — 5 grades, #2 — MotionEnvelope 직교 축 추가)

## 날짜
2026-04-05 (초안) · 2026-04-18 (#1 5-grade 정합) · 2026-04-18 (#2 post-TASK-103 MotionEnvelope)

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
| `Danger` | 0.2 | 0.3 | 0.2 | 준임계 — 배터리 8% 이하, 안전 스캐너 경고 필드 |
| `Emergency` | 0.0 | 0.0 | 0.0 | 즉시 정지, **복구 가능** — E-Stop, 배터리 3% 이하, 스캐너 보호 필드 침범 |
| `Critical` | 0.0 | 0.0 | 0.0 | 즉시 정지, **복구 불가 / 서비스 필요** — 엔코더 고장, 펌웨어 이상, 영구 HW 결함 |

`factor=1.0, cap=∞`는 별도 enum 변형이 아니라 `Option<AlarmGrade>::None` → `SafetySpeedLimit::NONE`으로 표현한다.

### Ordering: `Critical > Emergency`

`AlarmGrade`는 `PartialOrd`/`Ord`를 derive하며, 선언 순서대로 `Caution < Warning < Danger < Emergency < Critical`이다. 속도 제한 관점에서 Emergency와 Critical이 동일(factor=0.0)이지만, **수명 주기와 알람 집계에서는 Critical이 우선**한다.

- **Emergency**: 트리거 조건이 해소되면 자동 복구 가능한 하드 스톱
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
| CellTemp 55~60°C or -10~0°C | factor 0.2 + Warning AlarmGrade 별도 |
| CellTemp > 60°C or < -10°C | factor 0.0 + Emergency |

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
