# MPPI Local Planner — Model Predictive Path Integral Control

| 항목 | 내용 |
|------|------|
| 소스 | `core/probe-robot/src/mppi.rs` (예정) |
| TASK | TASK-032 |
| ADR | ADR-010 (알고리즘 선택), ADR-009 (3-Tier Navigation) |
| 선행 | TASK-029 (TraversalGrid), TASK-025 (VelocityShaper) |

---

## 1. 개요

Tier 3 로컬 플래너로서, Tier 2(A* + Smoother)가 생성한 글로벌 경로를 추종하면서
동적 장애물을 실시간 회피하여 `VelocityCommand`를 출력한다.

### 위치 (ADR-009 3-Tier Architecture)

```
Tier 2: A* + PathSmoother
      ↓ Vec<Waypoint> (smoothed)
Tier 3: MPPI Local Planner ← TraversalGrid + PerceptionOutput
      ↓ VelocityCommand
  VelocityShaper (S-curve 가감속)
      ↓ SafetySpeedLimit (ADR-005)
      ↓ Motor
```

---

## 2. 알고리즘 선택 근거

### 2.1 후보 비교

| 기준 | DWA (1997) | DWB (Nav2) | **MPPI (2017)** | TEB |
|------|-----------|-----------|----------------|-----|
| 계획 수평선 | 1-step | 1-step | **Multi-step** | Multi-step |
| 연산 비용 | 1~5ms | 1~5ms | 10~20ms | 10~50ms |
| Differential | O | O | **O (네이티브)** | O |
| Ackermann | 설정 필요 | 설정 필요 | **O (네이티브)** | 최우수 |
| Mecanum/Omni | O | O | **O (네이티브)** | 부분적 |
| DoubleSteer | 커스텀 | 커스텀 | **커스텀 (모델 교체)** | 커스텀 |
| 동적 장애물 | 반응적 | 반응적 | **예측적** | 시간 추론 |
| 좁은 통로 | 약함 (진동) | 약함 | **양호** | 최우수 |
| 궤적 부드러움 | 보통 | 보통 | **양호** | 최우수 |
| 진동 문제 | 별도 Critic 필요 | 별도 Critic 필요 | **구조적 해소** | 없음 |
| Nav2 지원 | 레거시 | 공식 | **공식 (권장)** | 커뮤니티 |

### 2.2 채택: MPPI

| 근거 | 설명 |
|------|------|
| 다중 키네매틱스 | dynamics model만 교체하면 4종(Diff/Single/Double/Mecanum) 모두 지원 |
| Multi-step 계획 | DWA의 근본 한계(좁은 통로 진동, 로컬 미니마) 구조적 해결 |
| CPU 충분 | Nav2: i7에서 ~7ms, Jetson Orin ~17ms. Probe 50ms 사이클 내 충분 |
| Critic 확장성 | 플러그인 Cost Function 구조, DWA Critic 개념 승계 가능 |
| 모터 지연 보상 | Multi-step 롤아웃에서 자연스럽게 통합 |
| 시뮬 결정성 | seeded RNG로 재현 가능 |
| Rust 구현 적합 | 순수 수치 계산, 외부 의존 없음. rayon 병렬화로 Nav2 초과 성능 가능 |

### 2.3 탈락

| 알고리즘 | 탈락 사유 |
|---------|----------|
| **DWA/DWB** | 1-step 근시안적 계획. 진동 억제에 OscillationCritic 필요 (땜질). 1997년 알고리즘 |
| **TEB** | 비선형 최적화 (g2o) 필요. 파라미터 튜닝 복잡. Nav2 비공식. MPPI 대비 장점이 Ackermann 좁은 공간뿐 |
| **RPP** | 기하학적 추종만. 장애물 회피 불가. 로컬 플래너가 아닌 경로 추종기 |

### 2.4 후속 (필요 시)

| 기법 | 조건 |
|------|------|
| **Hybrid A* (TASK-040)** | 비홀로노믹 글로벌 계획이 Tier 2에서 필요한 경우 |
| **TEB** | 극도로 좁은 공간에서 MPPI 성능이 부족한 경우 대안 검토 |

---

## 3. MPPI 알고리즘 상세

### 3.1 수학적 기초

Williams, Aldrich, Theodorou (2017) — 정보 이론 기반 확률적 최적 제어.

**비용 함수:**
```
J(U) = φ(x_T) + Σ_{t=0}^{T-1} l(x_t, u_t)
```

**지수 가중 업데이트:**
```
w_m = exp(-(J_m - ρ) / λ) / Σ_j exp(-(J_j - ρ) / λ)
u*_t = u_t + Σ_m (w_m × ε_m_t)

ρ = min(J_1, ..., J_K)  ← 수치 안정화
λ = 온도 파라미터        ← 낮을수록 최적 궤적에 집중
```

### 3.2 알고리즘 한 사이클

```
Input: dynamics F, costs (l, φ), 현재 상태 x₀
       이전 제어 시퀀스 U = {u₀, ..., u_{T-1}}

1. FOR m = 1 to K:                         ← K개 후보 궤적
     x₀ᵐ = x₀
     FOR t = 0 to T-1:
       εₜᵐ ~ N(0, Σ)                       ← 가우시안 노이즈
       vₜᵐ = uₜ + εₜᵐ                     ← 섭동된 제어
       xₜ₊₁ᵐ = F(xₜᵐ, vₜᵐ)               ← dynamics rollout
     Jᵐ = φ(x_Tᵐ) + Σₜ l(xₜᵐ, vₜᵐ)      ← 총 비용

2. ρ = min(J¹, ..., Jᴷ)                    ← 수치 안정화

3. FOR m = 1 to K:                         ← 정규화 가중치
     wₘ = exp(-(Jᵐ - ρ) / λ) / Σⱼ exp(-(Jʲ - ρ) / λ)

4. FOR t = 0 to T-1:                       ← 가중 평균 업데이트
     uₜ ← uₜ + Σₘ (wₘ × εₜᵐ)

5. u₀ 실행 → VelocityCommand 출력

6. U를 왼쪽으로 1 shift (warm-start)
```

### 3.3 핵심 파라미터

| 파라미터 | Probe 기본값 | Nav2 기본값 | 설명 |
|---------|------------|-----------|------|
| **K** (샘플 수) | 2000 | 1000 | 후보 궤적 개수 (rayon 병렬화 전제, Nav2 대비 2배) |
| **T** (시간 스텝) | 40 | 56 | 예측 수평선 길이 |
| **dt** (스텝 간격) | 0.05s | 0.05s | 50ms per step |
| **예측 거리** | 2.0s | 2.8s | T × dt |
| **λ** (온도) | 0.3 | 0.3 | 낮을수록 greedy |
| **γ** (smoothness) | 0.015 | 0.015 | 제어 변화량 패널티 |
| **σ_v** (속도 노이즈) | 0.2 m/s | 0.2 m/s | linear velocity 노이즈 표준편차 |
| **σ_ω** (각속도 노이즈) | 0.4 rad/s | 0.4 rad/s | angular velocity 노이즈 표준편차 |
| **iterations** | 1 | 1 | 사이클당 반복 (1 권장) |
| **사이클 주기** | **50ms (20Hz)** | ~10ms | NavigationPort 호출 주기 |

> Probe의 T=40 (2.0s)은 AGV/AMR 운용 속도(0.5~1.5 m/s)에서
> 1.0~3.0m 전방을 커버하며, Nav2 기본값(2.8s)보다 보수적이다.
> 프로파일링 후 상향 조정 가능.

---

## 4. Dynamics Model (키네매틱스 모델)

MPPI는 dynamics model을 통해 키네매틱 제약을 **구조적으로** 내재화한다.
DWA처럼 외부에서 제약을 검사하는 것이 아니라, 모든 궤적이 모델을 거쳐
생성되므로 **물리적으로 실행 가능한 궤적만** 샘플링된다.

### 4.1 Trait 설계

```rust
pub trait DynamicsModel: Send + Sync {
    /// 제어 차원 수 (Differential: 2, Mecanum: 3, DoubleSteer: 3)
    const CONTROL_DIM: usize;

    /// state: [x, y, θ], control: model-specific
    fn step(&self, state: [f32; 3], control: &[f32], dt: f32) -> [f32; 3];
}
```

### 4.2 모델별 구현

| 모델 | 제어 입력 | step() 수식 | Nav2 대응 |
|------|----------|------------|----------|
| **Differential** | (v, ω) | x' = x + v·cos(θ)·dt, y' = y + v·sin(θ)·dt, θ' = θ + ω·dt | DiffDrive |
| **Mecanum** | (vx, vy, ω) | x' = x + (vx·cos(θ) - vy·sin(θ))·dt, y' = y + (vx·sin(θ) + vy·cos(θ))·dt, θ' = θ + ω·dt | Omni |
| **SingleSteer** | (v, ω) + min_turning_r | ω_clamped = clamp(ω, v/R_min), Differential과 동일 | Ackermann |
| **DoubleSteer** | (v, ω_f, ω_r) | §4.3 참조 | **없음 (커스텀)** |

### 4.3 DoubleSteer Dynamics Model

DoubleSteer(4WIS — 4-Wheel Independent Steering)는 전/후축이 독립적으로
조향하는 로봇이다. Nav2에 해당 모델이 없으므로 커스텀 설계가 필요하다.

#### 기존 Probe 구현 (IK)

[motor.rs](../../core/probe-robot/src/motor.rs)의 `compute_double_steer()`에서
이미 ICC(Instantaneous Center of Curvature) 기반 역기구학을 구현했다:

```
입력: VelocityCommand (linear, lateral, angular)
처리:
  1. ICC에서의 전/후축 lateral velocity 계산
     vy_front = lateral + angular × half_wheelbase
     vy_rear  = lateral - angular × half_wheelbase
  2. 각 축의 조향각 + 구동 속도 계산
     (steering, drive) = axle_ik(vx, vy_axle)
출력: WheelVelocities::DoubleSteer { front_steering, rear_steering, front_drive, rear_drive }
```

#### MPPI용 Forward Dynamics

MPPI dynamics model은 IK의 역방향 — 제어 입력으로부터 다음 상태를 예측한다.

**제어 입력:** `(v, ω_front, ω_rear)` — 3차원
- `v`: 로봇 중심 전진 속도
- `ω_front`: 전축 angular velocity 기여분
- `ω_rear`: 후축 angular velocity 기여분

**모드별 동작:**

| 모드 | 조건 | 동작 | 특징 |
|------|------|------|------|
| **CounterSteer** | ω_f > 0, ω_r < 0 (또는 반대) | 전/후축 반대 방향 조향 | 최소 회전 반경, 제자리 회전 |
| **ParallelSteer** | ω_f ≈ ω_r, 같은 방향 | 전/후축 같은 방향 조향 | 크랩 주행 (횡이동) |
| **FrontSteer** | ω_r ≈ 0 | 전축만 조향 | Ackermann과 유사 |
| **Straight** | ω_f ≈ 0, ω_r ≈ 0 | 직진 | — |

**step() 수식:**

```
ω_total = ω_front + ω_rear
lateral = (ω_front - ω_rear) × half_wheelbase

x' = x + (v·cos(θ) - lateral·sin(θ)) · dt
y' = y + (v·sin(θ) + lateral·cos(θ)) · dt
θ' = θ + ω_total · dt
```

이 수식은 기존 `compute_double_steer()` IK의 역함수이며,
CounterSteer/ParallelSteer/FrontSteer 모드를 `ω_front`와 `ω_rear`의
부호/크기 조합으로 자연스럽게 표현한다. 별도 모드 분기가 불필요하다.

**제약:**
```
|ω_front| ≤ v / R_min_front   (전축 최소 회전 반경)
|ω_rear|  ≤ v / R_min_rear    (후축 최소 회전 반경)
|steering_angle| ≤ max_steer   (조향 한계, 기본 98° = 1.71 rad)
```

**DWA 계열 대비 개선:**
- DWA 계열 구현은 ICC 기반 6종 모드를 명시적으로 분기 — 복잡하고 모드 전환 경계에서 불연속
- MPPI 모델은 연속적인 3차원 제어 공간으로 통합 — 모드 전환이 자연스러운 보간
- MPPI 샘플링이 모드 공간을 자동으로 탐색하므로 모드 선택 로직 불필요

---

## 5. Cost Function 시스템

### 5.1 설계 원칙

1. **MPPI 네이티브 설계** — DWA Critic을 1:1 매핑하지 않음
2. **multi-step 활용** — 궤적 전체를 평가하는 running cost + terminal cost
3. **cost 스케일 정규화** — λ와의 상호작용을 고려한 크기 매칭
4. **키네매틱 제약은 모델에 내재** — ConstraintCost는 보조적 soft penalty

### 5.2 Cost Function 목록

#### 기본 활성 (8종)

| # | Cost Function | 역할 | weight | 유형 |
|---|--------------|------|--------|------|
| 1 | **ObstacleCost** | costmap 셀 비용 + 충돌 시 1e6 | 3.8 | running |
| 2 | **PathFollowCost** | 경로 진행도 유도 (전방 offset 기준) | 5.0 | running |
| 3 | **PathAlignCost** | 궤적-경로 횡방향 거리 | 10.0 | running |
| 4 | **PathAngleCost** | heading과 경로 방향 편차 | 2.2 | running |
| 5 | **GoalCost** | 목표 위치 접근 (threshold 이내) | 5.0 | terminal |
| 6 | **GoalAngleCost** | 목표 heading 정렬 (threshold 이내) | 3.0 | terminal |
| 7 | **ConstraintCost** | 키네매틱 제약 위반 soft penalty | 4.0 | running |
| 8 | **SmoothnessCost** | 제어 변화량(Δu) 패널티 | γ=0.015 | running |

#### 선택 (키네매틱 특화, 2종)

| # | Cost Function | 역할 | weight | 적용 대상 |
|---|--------------|------|--------|----------|
| 9 | **PreferForwardCost** | 후진 최소화 | 5.0 | Diff, SingleSteer |
| 10 | **TwirlingCost** | 과도 회전 억제 | 10.0 | Mecanum, DoubleSteer |

#### 후속 확장 (필요 시)

| Cost Function | 조건 |
|--------------|------|
| **VelocityDeadbandCost** | 실차 모터 데드밴드 구간이 있을 경우 |
| **ObstacleRepulsionCost** | 거리 기반 반발력 필드가 필요한 경우 |

### 5.3 DWA 8종 Critic과의 관계

| DWA Critic | MPPI 대응 | 변경 이유 |
|-------------|----------|----------|
| CurvatureVelocityLimit | **DynamicsModel에 흡수** | 모델이 곡률 제약을 내재화 |
| Obstacle | **ObstacleCost** | multi-step 궤적 전체 평가로 확장 |
| Footprint | **ObstacleCost (inflation)** | OpenCV 제거, inflation layer 활용 |
| PathProgress | **PathFollowCost** | 동일 개념, MPPI 스타일로 재설계 |
| PathFollow | **PathAlignCost** | 횡방향 편차에 집중 |
| PathAlign | **PathAlignCost (통합)** | PathFollow와 통합 |
| PathAngle | **PathAngleCost** | 동일 개념 |
| Oscillation | **SmoothnessCost (구조적 대체)** | multi-step으로 근본 해결 |

---

## 6. 안전 아키텍처 (2계층)

MPPI의 cost function은 **soft constraint**이다. 모든 샘플이 장애물과 충돌하면
"최소 비용 충돌 궤적"을 리턴한다. 따라서 별도의 hard safety 계층이 필수.

| 계층 | 역할 | 메커니즘 |
|------|------|---------|
| **Tier A: MPPI Cost** | 최적화 목표 | ObstacleCost collision_cost=1e6 |
| **Tier B: Safety Monitor** | hard override | MPPI 출력 검증 → 긴급 정지 / 속도 클램프 |

- Tier B는 기존 ADR-005 `SafetySpeedLimit`이 수행
- MPPI가 `NoValidTrajectory`를 리턴하면 → 정지 + Tier 2 재계획 요청 (ADR-009 실패 에스컬레이션)

---

## 7. Rust 구현 전략

### 7.1 크레이트 의존

| 용도 | 크레이트 | 비고 |
|------|---------|------|
| 가우시안 노이즈 | `rand` + `rand_distr` | seeded RNG, Ziggurat 알고리즘 |
| 상태/제어 벡터 | `nalgebra` (SVector) | 기존 probe-math 패턴 |
| 배치 궤적 텐서 | `ndarray` [K, T, dim] | SIMD 친화, rayon 통합, ort 텐서 호환 |
| 병렬 rollout | `rayon` | K 궤적 병렬 처리 |
| GPU compute | `wgpu` | Phase 2 GpuBackend (Vulkan/Metal/DX12) |
| NPU/GPU 추론 | `ort` (ONNX Runtime) | PerceptionPort 신경망 추론 (§10 참조) |

### 7.2 스레딩 모델

```
MPPI Controller: 전용 OS 스레드 (tokio 아님)
├── 고정 주기 루프 (50ms default, 설정 가능)
├── crossbeam::channel로 sensor data 수신
├── crossbeam::channel로 VelocityCommand 송신
└── Safety Monitor: 기존 SafetySpeedLimit 적용
```

tokio를 쓰지 않는 이유: cooperative scheduling은 서브밀리초 지터를 보장할 수 없음.
제어 루프는 OS 스레드의 고정 주기 루프가 적합.

### 7.3 메모리 레이아웃

```rust
// 배치 궤적: SoA (Structure of Arrays) — SIMD 친화
noise: Array3<f32>,        // [K, T, control_dim], 연속 메모리
trajectories: Array3<f32>, // [K, T, state_dim]
costs: Array1<f32>,        // [K]

// 로봇 상태: 작은 고정 벡터
state: [f32; 3],           // [x, y, θ]
control_seq: Array2<f32>,  // [T, control_dim], 최적 제어 시퀀스
```

궤적 노이즈 배열 (2000 × 40 × 3 × 4B = 960KB) → L2 캐시 적재 가능.

### 7.4 하드웨어 가속 전략 (HAL 추상화)

MPPI 연산 백엔드를 trait으로 추상화하여 CPU/GPU를 교체 가능하게 설계한다.

```rust
pub trait MppiBackend: Send + Sync {
    fn rollout_batch(&self, state: &State, control_seq: &ControlSeq,
                     noise: &NoiseBatch, grid: &TraversalGrid) -> CostBatch;
}

struct CpuBackend;   // rayon 병렬 (기본, 항상 동작)
struct GpuBackend;   // wgpu compute shader (GPU 있을 때)
```

| Phase | 백엔드 | K | 예상 성능 | 비고 |
|-------|--------|---|----------|------|
| Phase 1 (TASK-032) | `CpuBackend` (rayon) | 2000 | 8~12ms | GPU 없이도 50ms 내 동작 |
| Phase 2 (후속 TASK) | `GpuBackend` (wgpu) | 8000+ | 1~2ms | 궤적 품질 대폭 향상 |

**GPU가 MPPI에 적합한 이유:**
- K=2000 궤적 rollout이 완전히 독립적 → GPU SIMT 구조에 최적
- MPPI 원 논문(Williams 2017)이 CUDA GPU 기반
- wgpu = Rust 네이티브, Vulkan/Metal/DX12 크로스 플랫폼 (CUDA vendor lock-in 없음)

**NPU가 MPPI에 부적합한 이유:**
- FP32 필요 (안전 관련 dynamics 연산) — NPU는 INT8/FP16 최적화
- T=40 timestep 순차 의존성 — NPU의 static graph에 맞지 않음
- Cost 평가에 조건 분기 포함 — NPU 불가

### 7.5 시뮬레이션 결정성

- `StdRng::seed_from_u64(seed)` → 동일 시드, 동일 결과
- 병렬 처리: 궤적별 서브시드 `seed ^ k` → 실행 순서 무관 결정성
- `rand_distr`의 `std_math` 비활성화 → 크로스 플랫폼 재현성 향상

---

## 8. 예상 성능

### 8.1 연산 비용 추정

| 설정 | 싱글 스레드 | rayon 4코어 | 비고 |
|------|-----------|------------|------|
| K=2000, T=40 | 24~32ms | **8~12ms** | Probe 기본 설정 (CpuBackend, rayon) |
| K=8000, T=40 | — (초과) | **1~2ms** | GpuBackend (wgpu), Phase 2 |
| K=1000, T=40 | 12~16ms | 4~6ms | 경량 환경 |
| K=500, T=40 | 6~8ms | 2~3ms | 초경량 / 임베디드 |

### 8.2 벤치마크 참고 (Nav2 MPPI)

| 플랫폼 | 사이클 타임 | Hz | K/T 설정 |
|--------|-----------|-----|---------|
| Intel i7-12세대 (Eigen) | ~7ms | 125+ Hz | 1000/56 |
| Intel i5-4세대 | ~20ms | 50 Hz | 1000/56 |
| Jetson Orin (ARM, CPU) | ~17ms | 55-60 Hz | 1000/56 |
| FPGA (Xilinx) | 2.3ms | 430 Hz | 1000/56 |

### 8.3 사이클 타임 설정

| 항목 | 값 | 비고 |
|------|-----|------|
| 디폴트 | **50ms (20Hz)** | AGV/AMR 표준 운용 |
| 최소 | 10ms (100Hz) | 고속 환경, 충분한 CPU |
| 최대 | 200ms (5Hz) | 저전력 임베디드 |
| 설정 방식 | 외부 설정 파일 | 런타임 변경 가능 |

---

## 9. NPU/GPU 가속 아키텍처

AGV/AMR에 탑재되는 최신 SoC(Jetson Orin, Intel 14세대+, Qualcomm RB 시리즈)의
NPU/DLA가 유휴 상태인 경우가 많다. Probe는 각 연산의 특성에 맞게 가속기를 배분한다.

### 9.1 파이프라인별 가속기 배분

```
┌─────────────────────────────────────────────────────┐
│  NPU / DLA                                          │
│  → PerceptionPort: 카메라/LiDAR 신경망 추론          │
│  → ort 크레이트 (ONNX Runtime)                       │
│  → INT8/FP16, EP 자동 fallback                      │
└──────────────────────┬──────────────────────────────┘
                       │ 장애물 감지 → TraversalGrid Dynamic Layer
┌──────────────────────▼──────────────────────────────┐
│  GPU (wgpu compute shader)                          │
│  → MPPI 궤적 rollout (GpuBackend, Phase 2)          │
│  → Costmap inflation (2D convolution)               │
│  → FP32, 크로스 플랫폼                               │
└──────────────────────┬──────────────────────────────┘
                       │ VelocityCommand
┌──────────────────────▼──────────────────────────────┐
│  CPU                                                │
│  → A* (순차적), 로컬라이제이션, 경로 스무딩           │
│  → MPPI CpuBackend (rayon, Phase 1)                 │
│  → 제어 루프, SafetySpeedLimit                       │
└─────────────────────────────────────────────────────┘
```

### 9.2 NPU → PerceptionPort (`ort` 크레이트)

PerceptionPort의 신경망 추론에 `ort` (ONNX Runtime Rust 바인딩)을 사용한다.

```rust
use ort::{session::Session, execution_providers::*};

let session = Session::builder()?
    .with_execution_providers([
        TensorRTExecutionProvider::default().build(),   // Jetson DLA/GPU
        CUDAExecutionProvider::default().build(),       // GPU fallback
        OpenVINOExecutionProvider::default().build(),    // Intel NPU
        CPUExecutionProvider::default().build(),         // 최종 fallback
    ])?
    .commit_from_file("obstacle_detector.onnx")?;
```

| 특성 | 내용 |
|------|------|
| 크레이트 | `ort` 2.x (pyke.io), MIT/Apache-2.0 |
| EP 우선순위 | 등록 순서대로, 지원 안 되면 자동 fallback |
| 지원 EP | TensorRT, CUDA, OpenVINO, DirectML, NNAPI, CoreML, CPU |
| 텐서 호환 | `ndarray` 직접 호환 (MPPI와 동일 타입) |
| 스레드 안전 | `Session: Send + Sync` |
| 동적 shape | 지원 (배치 크기 가변) |

**적용 대상:**

| 모델 | 용도 | 정밀도 | 비고 |
|------|------|--------|------|
| YOLO26 / YOLO11 | 카메라 장애물 감지 | INT8 | 실배치 사례 다수 |
| PointPillars / RangeNet | LiDAR 시맨틱 분류 | INT8/FP16 | 바닥/장애물/사람 분류 |
| 경량 U-Net | 시맨틱 세그멘테이션 | INT8 | costmap 자동 생성 |

### 9.3 GPU → MPPI (Phase 2, `wgpu`)

MPPI 원 논문이 CUDA GPU 기반이며, K 궤적 rollout이 embarrassingly parallel이므로
GPU 가속 효과가 가장 큰 파이프라인이다.

| 항목 | CpuBackend (Phase 1) | GpuBackend (Phase 2) |
|------|---------------------|---------------------|
| 크레이트 | `rayon` | `wgpu` |
| K (샘플 수) | 2000 | 8000+ |
| 예상 성능 | 8~12ms | 1~2ms |
| 플랫폼 | 모든 CPU | Vulkan/Metal/DX12 |
| CUDA 의존 | 없음 | 없음 (wgpu = 크로스 플랫폼) |

### 9.4 각 파이프라인 적합성 요약

| 파이프라인 | CPU | GPU | NPU | 결정 이유 |
|-----------|-----|-----|-----|----------|
| **Perception** | fallback | 가능 | **최적** | INT8 추론, NPU의 본업 |
| **MPPI** | Phase 1 | **Phase 2** | 불가 | FP32 + 순차 timestep + 조건 분기 |
| **Costmap inflation** | 현재 | 후속 가능 | 불가 | 2D conv, 동적 shape |
| **A* 경로 탐색** | **고정** | 불가 | 불가 | 우선순위 큐 + 분기 = 순차적 |
| **로컬라이제이션** | **고정** | 부분 가능 | 불가 | 스캔 매칭만 병렬화 가능 |
| **경로 스무딩** | **고정** | 불가 | 불가 | ~100 포인트, 오버헤드 > 이득 |

### 9.5 타겟 하드웨어

| 티어 | 플랫폼 | MPPI | Perception | 가격대 |
|------|--------|------|-----------|--------|
| 1 (목표) | Jetson Orin NX | GPU (Ampere) | DLA (NPU) | $400~600 |
| 2 (보급) | x86 + Hailo-8 M.2 | CPU (rayon) | Hailo NPU (26 TOPS) | +$100~150 |
| 3 (경량) | RK3588 등 | CPU (rayon, K↓) | 내장 NPU (6 TOPS) | $50~100 |

---

## 10. 참고 자료

### 논문

| 출처 | 내용 |
|------|------|
| Williams, Aldrich, Theodorou (2017) | MPPI 원 논문, AIAA JGCD Vol.40 No.2 |
| Fox, Burgard, Thrun (1997) | DWA 원 논문 — MPPI로 대체된 알고리즘 |
| Macenski et al. (2023) | Nav2 서베이 논문, arXiv 2307.15236 |
| Kulathunga (2025) | Resilient TEB, Wiley Journal of Field Robotics |

### Nav2 문서

| 출처 | 내용 |
|------|------|
| Nav2 MPPI Configuration | docs.nav2.org/configuration/packages/configuring-mppic.html |
| Nav2 Algorithm Selection | docs.nav2.org/setup_guides/algorithm/select_algorithm.html |
| Nav2 MPPI 45% Speedup | discourse.openrobotics.org (Eigen 전환 벤치마크) |
| ROSCon 2023 MPPI Talk | Macenski — On Use of Nav2 MPPI Controller |

### 안전 연구

| 출처 | 내용 |
|------|------|
| CSC-MPPI (2025) | Constraint-Satisfying MPPI, hard constraint 보장 |
| DualGuard-MPPI (2025) | Hamilton-Jacobi reachability 기반 안전 필터 |
| FPGA-MPPI (2025) | 에너지 효율 FPGA 구현, 2.33ms 달성 |
| Deterministic MPPI (2025) | Halton 시퀀스 기반 결정적 샘플링 |

### GPU/NPU 가속

| 출처 | 내용 |
|------|------|
| MPPI-Generic (2024) | C++/CUDA MPPI 라이브러리, K=16384 실시간 (arxiv 2409.07563) |
| wgpu | Rust 네이티브 GPU compute, Vulkan/Metal/DX12 (wgpu.rs) |
| ort (pyke.io) | ONNX Runtime Rust 바인딩, 전 EP 지원 (crates.io/crates/ort) |
| OpenVINO NPU docs | Intel NPU 제약사항 및 EP fallback 메커니즘 |
| Jetson Orin DLA | NVIDIA DLA 기술 블로그 (developer.nvidia.com) |
| Hailo-8 | 26 TOPS NPU, M.2 폼팩터 (hailo.ai) |
