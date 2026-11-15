# TASK-027: 안전 레벨별 속도 제한 (Emergency/Warning/Caution)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-027 |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #014 |

---

## 의도

ISO 3691-4 기반의 이중 제한(factor + absolute cap)을 구현하여 안전 등급별 속도 제한을 적용한다.

## 구현 내용

- `SafetySpeedLimit` 구현 — factor 제한 + absolute cap 이중 적용 (safety.rs)
- `AlarmGrade` 4단계 확장 (types.rs)
- 안전 속도 제한을 runtime 파이프라인에 교체 적용 (runtime.rs)

## 주요 결정

- 이중 제한(factor + absolute cap) 채택 — 설정 오류 방어
- ISO 3691-4 §5.3.4 준수
- ADR-005 작성

## 산출물

- `core/probe-robot/src/safety.rs` (수정)
- `core/probe-robot/src/types.rs` (수정)
- `core/probe-robot/src/runtime.rs` (수정)
- `.cowork/03_design_artifacts/adrs/ADR-005_*.md`

## 테스트

- 11개 단위 테스트

---

## 스텝

| 스텝 | 제목 | 상태 |
|---|---|---|
| §A | S-curve jerk-limited 속도 프로필 | Done |
| §B | 조향 케이블 보호 + 3단계 readiness 설정화 | Done |

---

## §A — S-curve jerk-limited 속도 프로필 (옛 번호 `TASK-027A`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-027 §A |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #014 |

---

### 의도

고속 AGV(8km/h) 환경에서 적재물 안전을 위해 가가속도(jerk) 제한이 포함된 S-curve 속도 프로필을 구현한다.

### 구현 내용

- S-curve jerk-limited 속도 프로필 구현 (motion.rs)
- `DriveProfile.linear_jerk`, `DriveProfile.angular_jerk` 필드 추가 (types.rs)

### 주요 결정

- 7구간 S-curve 프로필 채택 — 가속/정속/감속 각 구간의 jerk 연속성 보장

### 산출물

- `core/probe-robot/src/motion.rs` (수정)
- `core/probe-robot/src/types.rs` (수정)

### 테스트

- 6개 단위 테스트

---

## §B — 조향 케이블 보호 + 3단계 readiness 설정화 (옛 번호 `TASK-027B`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-027 §B |
| 관련 Milestone | MS-004 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-05 |
| 세션 | #014 |

---

### 의도

SingleSteer 조향축의 360° 회전을 방지하여 케이블 손상을 예방하고, 속도 감쇠를 3단계 readiness로 설정화한다.

### 구현 내용

- `SteeringServo` ±98° clamp 적용 (motor.rs)
- `SteeringReadiness` 3단계 정의 및 속도 감쇠 연동 (motor.rs)

### 주요 결정

- ±98° 물리 제한 — 실차 케이블 wrap 한계 기준
- 3단계 readiness(Ready/Approaching/NotReady)로 속도 감쇠 비율 설정화

### 산출물

- `core/probe-robot/src/motor.rs` (수정)

### 테스트

- 9개 단위 테스트
