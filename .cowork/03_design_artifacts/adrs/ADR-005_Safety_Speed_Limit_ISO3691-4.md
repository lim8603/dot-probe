# ADR-005: ISO 3691-4 기반 안전 레벨별 속도 제한

> 아키텍처 의사결정 기록 — 왜 이 결정을 했는가를 미래의 우리에게 남기는 문서

---

## ADR ID
`ADR-005`

## 제목
안전 레벨별 속도 제한에 ISO 3691-4 이중 제한 방식(비례 감속 + 절대 상한) 채택

## 상태
`Accepted`

## 날짜
2026-04-05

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
