# ADR-005: ISO 3691-4 기반 안전 레벨별 속도 제한

> 아키텍처 의사결정 기록 — 왜 이 결정을 했는가를 미래의 우리에게 남기는 문서

> **Amendment (2026-04-18)**: 본문의 원래 4단계(Emergency/Warning/Caution/Info) + Warning factor 0.3 테이블은 실제 구현과 불일치했다. 실제 코드는 5단계(Caution/Warning/Danger/Emergency/Critical)로 확장되었고 factor/cap 값도 조정되었다. 아래 **§ Amendment 2026-04-18** 섹션에 현행 구현과 의도를 명시한다. 신규 작성자는 **Amendment 테이블을 정답**으로 본다. 본문의 원래 결정(§결정) 섹션은 역사적 기록 목적으로만 유지한다.

---

## ADR ID
`ADR-005`

## 제목
안전 레벨별 속도 제한에 ISO 3691-4 이중 제한 방식(비례 감속 + 절대 상한) 채택

## 상태
`Accepted` (2026-04-18 amended — 5 grades)

## 날짜
2026-04-05 (초안) · 2026-04-18 (amendment)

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

## Amendment 2026-04-18 — 현행 구현 기준 (정답)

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
- 2026-04-18: Amendment — 실제 5단계 구현에 맞춰 테이블 갱신. Critical/Emergency 정렬 의도 명시. `is_full_stop` / `is_operational` 헬퍼 추가 (probe-robot types.rs).
