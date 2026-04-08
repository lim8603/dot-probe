# Path Smoothing — Circular Arc + Iterative Smoothing

| 항목 | 내용 |
|------|------|
| 소스 | `core/probe-robot/src/smoother.rs` (예정) |
| TASK | TASK-031 |
| ADR | ADR-007 (알고리즘 선택) |
| 선행 | TASK-030 (Cost-Aware A*), TASK-024 (probe-math) |

---

## 1. 개요

A* 플래너가 출력하는 웨이포인트 시퀀스는 그리드 셀 중심 기반으로,
방향 전환점에서 45/90도 급격한 꺾임이 발생한다. 이를 부드러운 경로로
변환하여 PathPlanner(웨이포인트 추종)가 정지 없이 연속 주행할 수 있게 한다.

### 위치

```
AStarPlanner::plan()
      ↓ PlannedPath { waypoints }
  PathSmoother::smooth()
      ↓ Vec<Waypoint> (smoothed)
  PathPlanner::set_waypoints()
      ↓ VelocityCommand
  VelocityShaper (S-curve 가감속)
      ↓ Motor
```

---

## 2. 알고리즘 선택 근거

### 2.1 채택

| 기법 | 역할 | 채택 이유 |
|------|------|----------|
| **Circular Arc Insertion** | 꺾임점에서 접선 원호 삽입 | G1 연속, 최소회전반경 직접 보장, 구현 극단순, CNC/AGV에서 검증 |
| **Iterative Weighted Average** | 원호 삽입 후 미세 스무딩 | Nav2 Simple Smoother와 동일, costmap 참조로 장애물 안전 보장 |

### 2.2 탈락

| 기법 | 탈락 사유 |
|------|----------|
| **Savitzky-Golay** | 신호처리 도구. 곡률 연속성/최소회전반경/장애물 안전 제어 불가. Nav2에서도 보조 용도만. 로보틱스 경로 계획 서베이에서 언급 없음 |
| **Catmull-Rom** | B-spline의 하위 호환. 곡률 제어 불가, G2 미달, 오버슈트 위험 |
| **Clothoid** | Rust 크레이트 없음, Fresnel 적분 구현 복잡도 높음. B-spline이 더 실용적 |
| **Dubins/RS** | TASK-040 (Hybrid A*) 내부 요소. 경로 스무딩이 아닌 경로 탐색 범주 |
| **TEB** | TASK-032 (MPPI 로컬 플래너) 영역. g2o 수준 최적화 필요 |
| **Constrained Smoother** | Ceres 수준 비선형 솔버 필요. Phase 1에서 과잉 |

### 2.3 후속 (Phase 2, 필요 시)

| 기법 | 조건 |
|------|------|
| **Cubic B-Spline** | G1 곡률 불연속이 VelocityShaper 성능에 영향을 줄 경우 C2 업그레이드 |

---

## 3. Circular Arc Insertion

### 3.1 원리

꺾임점(bend point) A-B-C에서, B를 중심으로 직선 AB와 BC에 접하는
원호(fillet arc)를 삽입한다.

```
Before:       After:
  A               A
  |               |
  B---C           +--arc--+---C
                  (접선점)  (접선점)
```

### 3.2 기하학

1. 꺾임 각도: `theta = angle(AB, BC)`
2. 접선 거리: `d = arc_radius / tan(theta / 2)`
3. 접선점 P1: B에서 A 방향으로 d만큼
4. 접선점 P2: B에서 C 방향으로 d만큼
5. 원호 중심: P1, P2에서 수선의 교점
6. P1 → P2를 따라 원호 보간 (angular step)

### 3.3 엣지 케이스

- `d > |AB|/2` 또는 `d > |BC|/2`: 원호 반지름 축소 (인접 세그먼트 길이의 절반으로 클램핑)
- `theta ≈ 0` (거의 직선): 원호 생략 (직선 유지)
- `theta ≈ π` (U턴): arc_radius 그대로 적용 (가장 큰 원호)

### 3.4 드라이브 타입별 arc_radius

| 드라이브 | arc_radius | 비고 |
|---------|------------|------|
| Mecanum | 0.0 (직선 연결) | 홀로노믹, 어느 방향이든 이동 가능 |
| Differential | 매우 작음 (~0.1m) | 제자리 회전 가능, 미적 스무딩 |
| SingleSteer | 물리적 최소회전반경 | Ackermann 기하로 결정 |
| DoubleSteer | 물리적 최소회전반경 | 좌우 조향 기반 |

---

## 4. Iterative Weighted Average Smoothing

### 4.1 원리

Nav2 Simple Smoother와 동일한 접근. 경로 포인트를 반복적으로 이웃 평균
방향으로 이동시켜 부드럽게 만들되, 원래 경로에서 너무 벗어나지 않도록
데이터 유지 가중치로 제어한다.

### 4.2 업데이트 규칙

```
for each iteration:
  for each point p[i] (start/goal 제외):
    smooth_delta = (p[i-1] + p[i+1]) / 2.0 - p[i]
    candidate = p[i] + w_smooth * smooth_delta
    data_pull = original[i] - candidate
    candidate = candidate + w_data * data_pull
    if is_safe(candidate, grid):
      p[i] = candidate
```

### 4.3 파라미터

| 파라미터 | 기본값 | 역할 |
|---------|--------|------|
| `w_smooth` | 0.4 | 이웃 평균 방향 가중치. 높을수록 부드러움 |
| `w_data` | 0.5 | 원래 경로 유지 가중치. 높을수록 원래 경로에 충실 |
| `max_iterations` | 100 | 반복 횟수 상한 |
| `tolerance` | 1e-4 | 수렴 판정 (최대 이동량 < tolerance) |

### 4.4 장애물 안전

각 반복에서 후보 위치를 TraversalGrid에서 검증:
- `is_passable(candidate)` → 이동 허용
- `is_lethal(candidate)` → 이동 거부, 원래 위치 유지

이 방식으로 costmap 기반 장애물 안전이 보장된다.

---

## 5. 성능 특성

| 항목 | 예상치 |
|------|--------|
| 입력 크기 | 3~50 웨이포인트 (collinear 제거 후) |
| 원호 삽입 후 | 100~500 포인트 (원호 보간 포인트 추가) |
| 원호 삽입 시간 | < 0.1ms |
| 반복 스무딩 시간 | 100 iterations × 500 points = ~1ms |
| 전체 스무딩 시간 | **< 2ms** |

---

## 6. VelocityShaper와의 관계

스무딩은 **기하학적 경로 품질**에만 집중한다:
- 곡률 연속성 (G1)
- 최소회전반경 준수
- 장애물 안전

속도 프로파일(가감속, S-curve)은 하류의 VelocityShaper가 담당하므로
스무딩에서 속도까지 계산할 필요 없다.

---

## 7. 후속 계획 (B-Spline 업그레이드)

Phase 1 벤치마크에서 G1 곡률 불연속이 문제가 되면:
- Cubic B-spline으로 C2 (곡률 연속) 달성
- 제어점 = A* 웨이포인트, convex hull property로 안전 코리더 유지
- Rust `bspline` 크레이트 활용 가능
- 최소회전반경 제약은 후처리 곡률 검증으로 보완

---

## 8. 참고 자료

| 출처 | 내용 |
|------|------|
| Nav2 Simple Smoother | 반복 가중 평균 스무딩 (docs.nav2.org) |
| Nav2 SG Smoother | SG 필터 보조 스무서 (docs.nav2.org) — 주 스무서로 부적합 판단 근거 |
| Nav2 Constrained Smoother | Ceres 기반 비선형 최적화 (Phase 2 B-spline 대안) |
| Path Smoothing Survey (PMC6165411) | 경로 스무딩 기법 종합 서베이 (2018) |
| Path Planning Trends 2025 (PMC11861809) | B-spline > Bezier/Clothoid 평가 |
| SMAC Planner Paper (arXiv 2401.13078) | SMAC 2D 내장 스무서 참고 |
| Fast Polyline Smoothing (arXiv 2409.09816) | G1 스무딩 + 정형적 충돌 안전 보장 |
