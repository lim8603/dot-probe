# ADR-010: MPPI 로컬 플래너 알고리즘 선택 — DWA→MPPI 전환

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 날짜 | 2026-04-08 |
| 관련 Intent | INT-003, INT-004 |
| 관련 Milestone | MS-004 (Phase 3) |
| 선행 ADR | ADR-007 (글로벌 플래너 선택), ADR-009 (3-Tier Navigation) |
| 결정자 | lim8603 (Master) |
| 제안자 | Forge (AI) |

---

## 컨텍스트

ADR-009에서 3-Tier Navigation Architecture를 확정하며, Tier 3 로컬 플래너로 "DWA Motion Planner"를 예정했다 (TASK-032). 그러나 TASK-032 착수 전 NOTICE.md §6 원칙에 따라 알고리즘 리서치를 수행한 결과, DWA(1997)보다 MPPI(2017)가 Probe 프로젝트에 더 적합하다는 결론에 도달했다.

### 리서치 범위

1. DWA 원 논문 (Fox, Burgard, Thrun, 1997)
2. ROS2 Nav2 로컬 플래너 생태계 (DWB, MPPI, TEB, RPP)
3. MPPI 원 논문 (Williams, Aldrich, Theodorou, 2017)
4. Nav2 MPPI 구현 상세 (11종 Critic, 성능 벤치마크)
5. DWA 계열 구현체 실측 분석 (원문 로컬 보관)

### DWA 계열 분석 요약

분석한 DWA 구현은 Nav2 DWB 와 유사한 커스텀 구조였다:
- 가속도 3축(ax, ay, aθ) 그리드 샘플링 → 궤적 생성
- 8종 Critic (CurvatureVelocityLimit, Obstacle, Footprint, PathProgress, PathFollow, PathAlign, PathAngle, Oscillation)
- 적응적 예측 수평선 (잔여 경로 길이 기반)
- OpenCV 의존 (FootprintCritic에서 폴리곤 충돌 검사)
- OscillationCritic으로 좁은 통로 진동 문제 땜질

---

## 결정

**Tier 3 로컬 플래너를 DWA에서 MPPI로 전환한다.**

TASK-032 제목: "DWA Motion Planner + 8종 Critic" → **"MPPI Local Planner + Cost Function 시스템"**

### 채택 근거

| 기준 | DWA/DWB | **MPPI** | 판정 |
|------|---------|----------|------|
| 계획 수평선 | 1-step (근시안) | Multi-step (T=40, 2.0s) | **MPPI** |
| 좁은 통로 진동 | OscillationCritic 필요 | 구조적 해소 | **MPPI** |
| 4종 키네매틱스 | 각각 별도 튜닝 | DynamicsModel 교체만 | **MPPI** |
| DoubleSteer | 커스텀 + 6종 모드 분기 | 연속 3D 제어 공간 | **MPPI** |
| 동적 장애물 | 반응적 (현재 프레임만) | 예측적 (T 스텝 전방) | **MPPI** |
| 궤적 품질 | 정속 원호만 표현 | 시변 제어 시퀀스 | **MPPI** |
| 연산 비용 | 1~5ms | 4~16ms (rayon 4코어) | DWA 유리하나 50ms 내 충분 |
| Nav2 권장 | 레거시 | **공식 권장** | **MPPI** |
| 산업 채택 | 기존 배치 시스템 | 신규 플랫폼 표준 | **MPPI** |

### 유일한 DWA 장점: 연산 비용

DWA는 1~5ms, MPPI는 4~16ms (Rust + rayon 기준). 그러나 Probe의 NavigationPort 사이클 50ms 내에서 MPPI도 충분히 여유 있다. 연산 비용 차이가 의미 있으려면 사이클이 5ms 이하여야 하는데, 이는 Probe의 운용 시나리오(AGV/AMR)에 해당하지 않는다.

---

## NavigationPort 사이클 타임 변경

| 항목 | 이전 (ADR-006) | 변경 |
|------|---------------|------|
| NavigationPort 주기 | 100~200ms (tokio task) | **50ms default (전용 OS 스레드, 설정 가능 10~200ms)** |
| 실행 위치 | tokio task | **전용 OS 스레드** |

변경 이유:
- MPPI는 tokio의 cooperative scheduling에서 지터 보장이 어려움
- 제어 루프는 OS 스레드의 고정 주기가 적합
- 50ms는 Nav2 Jetson Orin 실측(~17ms)과 일치하는 보수적 시작점
- 프로파일링 후 하향 조정 가능 (목표: 20ms)

---

## Dynamics Model 설계

MPPI는 DynamicsModel trait을 통해 키네매틱 제약을 구조적으로 내재화한다.

| 모델 | 제어 차원 | Nav2 대응 | 비고 |
|------|----------|----------|------|
| Differential | 2 (v, ω) | DiffDrive | 표준 |
| Mecanum | 3 (vx, vy, ω) | Omni | 표준 |
| SingleSteer | 2 (v, ω) + R_min | Ackermann | 표준 |
| **DoubleSteer** | **3 (v, ω_f, ω_r)** | **없음** | **Probe 커스텀** |

### DoubleSteer 커스텀 모델

Nav2에 해당 모델이 없으므로 Probe 독자 설계:

- 제어 입력: (v, ω_front, ω_rear) — 3차원 연속 공간
- ω_front + ω_rear = 총 angular velocity
- ω_front - ω_rear = lateral component (크랩 주행)
- CounterSteer/ParallelSteer/FrontSteer 모드가 ω_f, ω_r의 부호/크기 조합으로 자연 표현
- 별도 모드 분기 불필요 (ICC 기반 6종 모드 분기 대비 개선)

상세: `docs/algorithms/mppi-local-planner.md` §4.3

---

## Cost Function 시스템

DWA 계열 8종 Critic을 1:1 매핑하지 않고, MPPI 네이티브로 재설계:

### 기본 활성 (8종)

| Cost Function | 역할 | DWA Critic 대응 |
|--------------|------|-----------|
| ObstacleCost | costmap 비용 + 충돌 1e6 | Obstacle + Footprint (통합) |
| PathFollowCost | 경로 진행도 | PathProgress |
| PathAlignCost | 횡방향 경로 이탈 | PathFollow + PathAlign (통합) |
| PathAngleCost | heading-경로 편차 | PathAngle |
| GoalCost | 목표 접근 (terminal) | 해당 없음 (신규) |
| GoalAngleCost | 목표 heading (terminal) | 해당 없음 (신규) |
| ConstraintCost | 키네매틱 위반 soft | CurvatureVelocityLimit (모델에 흡수 + 보조) |
| SmoothnessCost | Δu 패널티 | Oscillation (구조적 대체) |

### 키네매틱 특화 (2종)

| Cost Function | 적용 대상 |
|--------------|----------|
| PreferForwardCost | Differential, SingleSteer |
| TwirlingCost | Mecanum, DoubleSteer |

---

## 안전 아키텍처

| 계층 | 역할 | 메커니즘 |
|------|------|---------|
| Tier A: MPPI Cost | soft constraint | ObstacleCost collision_cost=1e6 |
| Tier B: SafetySpeedLimit | hard override | ADR-005, MPPI 출력 검증 |

MPPI는 soft constraint만 제공하므로 기존 SafetySpeedLimit (ADR-005)이 hard safety 역할을 수행.

---

## 고려한 대안

### 대안 1: DWA/DWB 유지

DWA 계열과 동일한 접근. 구현 난이도 낮음.

**기각 사유:**
- 1-step 근시안적 계획의 근본 한계 (진동, 로컬 미니마)
- OscillationCritic 같은 땜질이 필요
- 4종 키네매틱스 각각 별도 튜닝
- Nav2에서도 레거시로 분류, 권장하지 않음

### 대안 2: TEB (Timed Elastic Band)

비선형 최적화 기반. 좁은 공간에서 최우수.

**기각 사유:**
- g2o 수준 비선형 솔버 필요 (Rust 생태계 미비)
- 파라미터 튜닝 복잡도 높음
- Nav2 비공식 (커뮤니티 포트)
- MPPI 대비 장점이 극도로 좁은 공간 시나리오에 한정

### 대안 3: Regulated Pure Pursuit

기하학적 경로 추종. 연산 최경량.

**기각 사유:**
- 장애물 회피 불가 (로컬 플래너가 아닌 경로 추종기)
- Tier 3의 핵심 역할(동적 회피)을 수행할 수 없음

---

## Rust 구현 전략

| 항목 | 선택 |
|------|------|
| 가우시안 노이즈 | `rand` + `rand_distr` (seeded RNG) |
| 상태/제어 벡터 | `nalgebra` SVector |
| 배치 궤적 텐서 | `ndarray` [K, T, dim] |
| 병렬 rollout | `rayon` (K 궤적 병렬) |
| 스레딩 | 전용 OS 스레드 (tokio 아님) |
| 시뮬 결정성 | StdRng::seed_from_u64 |

기존 Rust MPPI 구현은 없음 — Probe가 최초의 Rust MPPI 구현체.

---

## TASK 영향

| 문서 | 변경 내용 |
|------|----------|
| task_registry.md | TASK-032 제목 변경 |
| MS-004 | TASK-032 제목 변경 |
| ADR-006 | NavigationPort 주기 50ms, 전용 OS 스레드 |
| ADR-007 | DWA → MPPI 참조 변경 |
| ADR-009 | Tier 3 DWA → MPPI 전체 참조 변경 |
| project_state.md | 활성 Task, 한 줄 상태, 핸드오프 메모 |
| docs/algorithms/ | mppi-local-planner.md 신규 |

---

## 결과

- TASK-032는 MPPI 기반 Tier 3 로컬 플래너로서 구현
- 4종 키네매틱스 모두 DynamicsModel trait 교체로 지원
- DoubleSteer는 Probe 커스텀 3D 연속 제어 모델 (Nav2에 없음)
- 사이클 50ms default, 외부 설정으로 10~200ms 조절 가능
- 리서치 결과: `docs/algorithms/mppi-local-planner.md`
