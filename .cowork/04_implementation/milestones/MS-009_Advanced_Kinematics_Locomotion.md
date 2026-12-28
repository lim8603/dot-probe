# MS-009: Advanced Kinematics & Locomotion

> INT-003에 정의된 전체 로봇 유형(AGV, AMR, Mobile-Manipulator, Humanoid, Quadruped)을 Probe에서 시뮬레이션 가능하게 하는 마일스톤.

---

## 개요

| 항목 | 내용 |
|------|------|
| Milestone ID | MS-009 |
| 관련 Intent | INT-003 (Robot Control & Simulation) |
| 관련 ADR | ADR-006 (Robot Port Architecture — ControlRuntime\<T\> 일반화) |
| 의존 | MS-004 (Robot Control Enrichment) |
| 상태 | Planned |
| Task 범위 | TASK-068 ~ TASK-080 |
| 3 Phase | Wheeled (FourWheelSteer/MobED) → Legged (Quadruped) → Legged (Humanoid) |

---

## Phase 1: Wheeled — FourWheelSteer / MobED (TASK-068~072)

> **이름 (#347)**: `FourWheelSteer` = 네 바퀴 독립 조향 + 독립 구동(4WIS / 4WID · 스워브 · 8 채널). 옛 이름 `QuadSteer` 는 현장 용법과 충돌해 바꿨다 — 현장에서 「Quad」는 **2D2S = DoubleSteer**(구동 둘 + 조향 둘 · Master #347)다. 기구학 이름에 「Quad」를 쓰지 않는다.

### 1.1 대상 로봇

**현대자동차 MobED (Mobile Eccentric Droid)** 및 일반 Swerve Drive 로봇.

- MobED: DnL (Drive-and-Lift) 모듈, 4륜 독립 조향/구동 + 편심축 자세 제어
- Swerve Drive: FRC 로봇, 일부 산업용 AGV의 4륜 독립 조향 방식

### 1.2 MobED 기술 분석 (세션 #014에서 조사)

#### DnL 모듈 구조 — 휠 1개에 모터 3개

| 모터 | 역할 | 제어 변수 |
|------|------|-----------|
| 구동 모터 (Drive) | 인휠 모터, 바퀴 회전 | drive_speed (m/s) |
| 조향 모터 (Steering) | 개별 휠 조향각 제어 | steer_angle (rad) |
| 리프트 모터 (Lift) | 편심축 회전 → 차체 높이/자세 | lift_angle (rad) |

#### 편심 휠 (Eccentric Wheel) 메커니즘

일반 바퀴는 휠 중심에 축을 연결하지만, MobED는 **바퀴 가장자리(편심축)**에 축을 연결한다. 편심축을 회전시키면 바퀴-차체 사이 수직 거리가 변한다.

```
일반 휠:              편심 휠 (MobED):
    ●  축(중심)           ●  편심축(가장자리)
    |                     |╲  편심 반경 r
   [O]  바퀴             [O]  바퀴

편심축 θ 회전 → 높이 변화 Δh = r × (1 - cos(θ))
```

4개 편심축을 독립 제어하면:
- **z (지상고)**: 4개 평균 높이
- **pitch (전후 기울기)**: 전후 높이 차이
- **roll (좌우 기울기)**: 좌우 높이 차이

#### 제어 알고리즘

- **Semi-holonomic Driving**: 4WIS로 거의 전방향 이동 (완전 홀로노믹은 아님)
- **QP (Quadratic Programming) 자세 제어**: 4개 lift angle 최적화 → 차체 수평 유지
- **가변 휠베이스**: 45~65cm — 고속(안정) ↔ 저속(기동) 전환

#### 스펙 요약

| 항목 | 초기 모델 (CES 2022) | 양산형 (iREX 2025) |
|------|---------------------|-------------------|
| 크기 | 670×600×330 mm | 750×1150×430~650 mm |
| 무게 | 50 kg | 78~88 kg |
| 적재 | - | 47~57 kg |
| 최고 속도 | 30 km/h | 10 km/h |
| 경사 등판 | ±10° | 10° |
| 연석 극복 | 20 cm | 200 mm |
| 휠베이스 | 45~65 cm (가변) | - |
| 배터리 | 2 kWh / 4시간 | 4시간+ |

#### 기존 타입과 비교

| 특성 | DoubleSteer (현재) | MobED (DnL) |
|------|-------------------|-------------|
| 조향 | 전축+후축 쌍 (2 angle) | 4륜 독립 (4 angle) |
| 구동 | 전축+후축 쌍 (2 speed) | 4륜 독립 (4 speed) |
| 높이/자세 | 없음 (2D) | 4개 편심축 (3D) |
| DOF | 3 (x, y, yaw) | 5 (x, y, yaw + z, pitch, roll) |
| 기구학 | 평면 (planar) | 공간 (spatial) |
| 휠당 모터 | 2 (drive + steer) | 3 (drive + steer + lift) |

### 1.3 Probe 구현 설계 방향

**2계층 분리**:

```
Layer 1 — 평면 기구학 (FourWheelSteer)
  · KinematicsModel::FourWheelSteer 추가
  · IK: (vx, vy, ω) → 4×(steer_angle, drive_speed)
  · FK: 4×(steer_angle, drive_speed) → (vx, vy, ω)
  · DoubleSteer는 FourWheelSteer의 제약 조건 특수 케이스 (front pair = same angle)

Layer 2 — 자세 제어 (PostureController, 옵션)
  · 4개 편심축 → (z, pitch, roll) 매핑
  · QP 솔버로 목표 자세 → 4개 lift_angle 최적화
  · 가변 휠베이스: 편심축 회전 → 접지점 수평 이동량 계산
  · 장애물 극복: 순차 리프트 시퀀스 (FSM)
```

**WheelVelocities 확장**:
```rust
WheelVelocities::FourWheelSteer {
    front_left_steering: f64,
    front_right_steering: f64,
    rear_left_steering: f64,
    rear_right_steering: f64,
    front_left_drive: f64,
    front_right_drive: f64,
    rear_left_drive: f64,
    rear_right_drive: f64,
}
// + 별도 PostureCommand { lift_angles: [f64; 4] }
```

**QP 솔버 후보**: nalgebra 기반 자체 구현 또는 `osqp` crate.

### 1.4 관련 기술: PnD vs DnL

현대차그룹은 두 가지 모듈형 구동 시스템을 개발:

| | PnD (Plug & Drive) | DnL (Drive & Lift) |
|--|--------------------|--------------------|
| 핵심 | 구동+조향+제동+현가(서스펜션) | 구동+조향+제동+자세제어(리프트) |
| 조향 | 360° 무제한 (완전 홀로노믹) | 4WIS 독립 (세미-홀로노믹) |
| 높이 제어 | X | O (편심축) |
| 적용 | 대형 MoT, 물류 | MobED (비정형 노면) |

PnD는 Probe의 기존 Mecanum/Swerve로 대응 가능. DnL은 MS-009 Phase 1에서 대응.

---

## Phase 2: Legged — Quadruped (TASK-073~076)

### 대상
Boston Dynamics Spot 스타일 4족 보행 로봇.

### 핵심 구성
- **12-DOF 기본**: 4다리 × 3관절 (hip abduction, hip flexion, knee flexion)
- **Gait Generator**: Walk, Trot, Gallop 등 보행 패턴 (CPG 또는 FSM 기반)
- **Foot Trajectory Planning**: 각 발끝의 스윙/스탠스 궤적
- **Balance Controller**: IMU + 역기구학 기반 자세 안정화

### Probe 구현 방향
- `KinematicsModel::Quadruped` 추가
- `LegKinematics` trait: 다리별 순기구학/역기구학
- `GaitController`: 보행 패턴 상태 머신
- `BalanceController`: 중심 투영(CoP) 기반 안정성 확보
- `WheelVelocities` 대신 `JointCommands` 구조체 필요 (관절 각도/토크)

---

## Phase 3: Legged — Humanoid (TASK-077~079)

### 대상
이족 보행 + 양팔 작업이 가능한 인간형 로봇.

### 핵심 구성
- **20+ DOF**: 양다리 (12) + 양팔 (14+) + 허리 + 목
- **Bipedal Walking**: ZMP (Zero Moment Point) 또는 Capture Point 기반
- **Manipulation**: 양팔 역기구학, 작업 공간 계산
- **Whole-Body Control**: 보행 + 작업 동시 수행 시 우선순위 제어

### Probe 구현 방향
- `KinematicsModel::Humanoid` 추가
- Phase 2의 `LegKinematics`를 이족 보행에 확장
- `ArmKinematics` trait: 양팔 역기구학
- `WholeBodyController`: 다중 태스크 우선순위 (locomotion > balance > manipulation)

---

## 참고 자료

### MobED
- [MobED 공식 (Hyundai Motor Group)](https://www.hyundaimotorgroup.com/en/story/CONT0000000000199523)
- [MobED 제품 페이지 (Hyundai Robotics)](https://robotics.hyundai.com/en/unveiled-robots/mobile/mobedNew.do)
- [양산형 MobED (iREX 2025)](https://www.hyundai.com/worldwide/en/newsroom/detail/hyundai-motor-group-unveils-production-ready-autonomous-mobility-robot-platform-%E2%80%98mobed%E2%80%99-at-irex-2025-0000001082)
- [PnD 모듈 (CES 2022)](https://www.prnewswire.com/news-releases/hyundai-motor-unveils-innovative-plug--drive-robotic-module-to-enable-unlimited-mobility-of-things-at-ces-2022-301453538.html)

### 관련 학술
- Four-Wheeled Mobile Robot With Flexible Posture Control (Lan, 2025, Journal of Field Robotics)
- ScienceON / DBpia에서 "편심 휠", "모베드" 키워드 추가 검색 권장
- 현대차 내부 기술 논문은 비공개 상태로 확인됨

### Probe 내부 참조
- 4타입 키네마틱스 도메인 분석 (원문 로컬 보관)
- `core/probe-robot/src/kinematics.rs` — 현재 FK/IK 구현 (Diff, Single, Double, Mecanum)
- `core/probe-robot/src/motor.rs` — 현재 IK + SteeringServo
- ADR-001: RobotAdapter Trait API (dispatch/interrupt)
- ADR-005: ISO 3691-4 안전 속도 제한
