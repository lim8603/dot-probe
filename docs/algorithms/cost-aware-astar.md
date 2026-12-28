# Cost-Aware A* Path Planner

| 항목 | 내용 |
|------|------|
| 소스 | `core/probe-robot/src/astar.rs` |
| TASK | TASK-030 |
| ADR | ADR-007 (알고리즘 선택), ADR-008 (Global/Local Costmap) |
| 테스트 | 26건 |

---

## 1. 개요

TraversalGrid(2D 비용 맵) 위에서 시작점→목표점의 최적 경로를 탐색하는
**그리드 기반 글로벌 경로 계획 알고리즘**이다.

ROS2 Nav2의 SmacPlanner2D와 동일한 Cost-Aware 접근을 취하며,
NavFn(전통 A*) 대비 costmap 가중치를 완전 반영하여 장애물에서 자연스럽게
이격되는 경로를 생성한다.

### 위치

```
TraversalGrid + (start, goal)
      ↓
  AStarPlanner::plan()
      ↓
  PlannedPath { waypoints, total_cost, expansions }
      ↓
  PathPlanner::set_waypoints()  →  VelocityCommand
```

- 상위: Fleet이 목적지 지정 또는 Node-Link 그래프가 세그먼트 지정
- 하위: PathPlanner(웨이포인트 추종)가 velocity로 변환

---

## 2. 탐색 모델

### 2.1 이동 방향

**8방향** — cardinal(동서남북) + diagonal(대각 4방향).

| 유형 | 방향 | 기본 거리 |
|------|------|----------|
| Cardinal | E, W, N, S | 1.0 |
| Diagonal | NE, SE, NW, SW | √2 ≈ 1.414 |

### 2.2 비용 함수

셀 A에서 이웃 셀 B로 이동하는 비용:

```
move_cost(A → B) = base_distance
                 + cost_weight × (cell_cost_B / 252)
                 + direction_change_penalty  (방향 변경 시)
```

| 항목 | 설명 | 기본값 |
|------|------|--------|
| `base_distance` | 1.0 (cardinal) 또는 √2 (diagonal) | — |
| `cost_weight` | 셀 비용 가중치. 높을수록 장애물 회피 강도 증가 | 2.0 |
| `cell_cost_B` | TraversalGrid의 셀 비용 (0–252). Inflation 레이어가 장애물 근처에 지수 감쇠 비용을 부여 | — |
| `direction_change_penalty` | 직전 이동 방향과 다를 때 추가되는 비용. 지그재그 감소 | 0.5 |

**비용 스케일링 해석:**

- FREE (0) 셀: `move_cost = base_distance + 0` → 순수 거리 비용
- 최대 inflation (252) 셀: `move_cost = base_distance + cost_weight` → 거리의 최대 3배 (cost_weight=2.0)
- cost_weight를 0으로 설정하면 순수 최단 거리 탐색 (Dijkstra와 동일)

### 2.3 휴리스틱

**Octile Distance** — 8방향 그리드에서 admissible + consistent한 최적 휴리스틱.

```
h(n) = max(|dx|, |dy|) + (√2 - 1) × min(|dx|, |dy|)
```

- Admissible: 실제 비용을 절대 과대추정하지 않음 → 최적 경로 보장
- Consistent: 삼각 부등식 만족 → 닫힌 노드 재열지 않음 → 효율적

---

## 3. 안전 장치

### 3.1 셀 통과 기준

| 셀 비용 | 통과 | 비고 |
|---------|------|------|
| 0 (FREE) | O | 완전 안전 |
| 1–252 (Inflation) | O | 비용 증가로 자연 회피 |
| 253 (INSCRIBED) | **X** | 로봇 외접원이 장애물에 닿음 |
| 254 (LETHAL) | **X** | 확정 충돌 |
| 255 (UNKNOWN) | **X** (기본) | `allow_unknown=true`면 최대 비용으로 통과 |

### 3.2 시작점 예외

시작점은 LETHAL/INSCRIBED여도 허용한다 (로봇이 이미 그 위치에 있으므로).
UNKNOWN(맵 밖)만 거부. 이웃 셀부터 정상 통과 기준 적용 → "탈출 경로" 계획 가능.

### 3.3 대각선 코너 컷 방지

대각 이동 (cx,cy)→(cx+dx,cy+dy) 시, 인접 직교 셀 2개를 검사:

```
(cx+dx, cy) 와 (cx, cy+dy) 모두 통과 가능해야 대각 이동 허용
```

이 검사가 없으면 벽 모서리를 대각선으로 관통하는 경로가 생긴다.

---

## 4. 경로 단순화 (Collinear Reduction)

A*의 원시 출력은 셀마다 하나의 웨이포인트 → 5cm 해상도에서 10m 경로 = 200개.
이를 **직선 구간 병합**으로 줄인다:

1. 인접 셀 간 이동 방향(dx, dy)을 추적
2. 방향이 바뀌는 지점만 웨이포인트로 출력
3. 시작점 + 방향 전환점 + 목표점만 남음

예: 직선 10m 경로 → 2개 웨이포인트 (시작, 목표)

> 이 단계는 기하학적 단순화이며, 곡선 스무딩은 TASK-031의 범위.

---

## 5. 설정 (AStarConfig)

```rust
pub struct AStarConfig {
    pub cost_weight: f64,                // 기본 2.0
    pub direction_change_penalty: f64,   // 기본 0.5
    pub allow_unknown: bool,             // 기본 false
    pub max_expansions: usize,           // 기본 0 (무제한)
}
```

### 튜닝 가이드

| 상황 | 권장 설정 |
|------|----------|
| 장애물이 많은 좁은 통로 | `cost_weight: 1.0` (너무 높으면 좁은 길 회피) |
| 넓은 창고, 장애물 희소 | `cost_weight: 3.0~5.0` (강하게 이격) |
| 직선 우선 (컨베이어 라인) | `direction_change_penalty: 1.0~2.0` |
| 최단 거리 우선 | `cost_weight: 0.0, direction_change_penalty: 0.0` |
| 미탐사 영역 통과 필요 | `allow_unknown: true` |
| 실시간 제약 (100ms) | `max_expansions: 100_000` (안전 한도) |

---

## 6. 성능 특성

### 시간 복잡도

- 최악: O(V log V) — V = 탐색 가능 셀 수
- 실무: costmap 가중치 + 방향 페널티로 탐색 공간 축소

### 공간 복잡도

- HashMap 기반: 탐색한 노드만 메모리 사용
- 노드당 ~50 bytes (g_score + parent + direction)

### 참고 성능 (Nav2 SMAC 2D 벤치마크)

| 맵 규모 | 경로 길이 | 탐색 시간 |
|---------|----------|----------|
| 33,600m² 창고 | 75m | ~243ms |
| 100×100 그리드 | 단거리 | 수 ms |
| 500×500 그리드 | 중거리 | 수십 ms |

> TASK-030 §A(Local Costmap 전환)에서 로봇 주변 50×50m (1000×1000 cells at 5cm)만
> 탐색하도록 제한하면 대부분 **10ms 이내**에 완료될 것으로 예상.

---

## 7. 데이터 흐름

```
                   ┌──────────────────────────┐
                   │  TraversalGrid (costmap)  │
                   │  cells: [u8], 0–254       │
                   └────────────┬─────────────┘
                                │ plan(grid, start, goal)
                   ┌────────────▼─────────────┐
                   │     AStarPlanner          │
                   │  8-dir search + cost      │
                   │  octile heuristic         │
                   │  collinear simplification │
                   └────────────┬─────────────┘
                                │ PlannedPath { waypoints, cost, expansions }
                   ┌────────────▼─────────────┐
                   │  PathPlanner              │
                   │  waypoint following       │
                   │  → VelocityCommand        │
                   └──────────────────────────┘
```

---

## 8. 후속 계획 (Hybrid A*)

이 A*는 **Hybrid A* (TASK-040)의 휴리스틱 함수로 재사용**된다.

Hybrid A*는 SE2 상태 공간(x, y, theta)에서 Dubins/Reeds-Shepp 모션 모델로
비홀로노믹 로봇(SingleSteer, DoubleSteer)의 실행 가능 경로를 생성한다.
2D A*의 cost-to-goal 값을 lookup table로 캐싱하여 Hybrid A*의 h(n)으로 사용하는
방식이 SMAC Planner의 표준 접근이다.

---

## 9. 테스트 커버리지 (26건)

| 카테고리 | 테스트 | 검증 내용 |
|----------|--------|----------|
| 기본 경로 | straight_line_path | 직선 경로 + collinear 단순화 |
| | diagonal_path | 대각선 직행 |
| | path_around_obstacle | 장애물 우회 |
| | same_cell_returns_single_waypoint | 시작=목표 |
| 에러 | start_out_of_bounds | 시작점 맵 밖 |
| | goal_out_of_bounds | 목표점 맵 밖 |
| | start_on_unknown_cell | 시작점 UNKNOWN |
| | goal_on_lethal_cell | 목표점 LETHAL |
| | goal_on_inscribed_cell | 목표점 INSCRIBED |
| | no_path_when_fully_blocked | 경로 없음 |
| | max_expansions_limit | 탐색 한도 초과 |
| 시작점 예외 | start_on_lethal_plans_escape | LETHAL 위 시작 허용 |
| | start_on_inscribed_plans_escape | INSCRIBED 위 시작 허용 |
| Cost 인식 | prefers_low_cost_path | 고비용 셀 우회 |
| | zero_cost_weight_ignores_inflation | cost_weight=0 직진 |
| 방향 페널티 | direction_penalty_produces_straighter_path | 페널티로 직선 선호 |
| 안전 | no_diagonal_cut_through_wall | 코너 컷 방지 |
| Unknown | unknown_cells_blocked_by_default | 기본 차단 |
| | allow_unknown_traverses_through | 설정으로 통과 |
| 단순화 | collinear_points_removed | 직선 구간 병합 |
| | bend_points_preserved | 꺾임점 보존 |
| 휴리스틱 | octile_heuristic_cardinal | 수평 거리 |
| | octile_heuristic_diagonal | 대각 거리 |
| | octile_heuristic_mixed | 혼합 거리 |
| 표시 | error_display | 에러 메시지 |
| 통합 | planned_path_feeds_into_waypoint_planner | PathPlanner 연동 |

---

## 10. 참고 자료

- ADR-007: 알고리즘 선택 결정 (A*/JPS/Theta*/D* Lite/Hybrid A* 비교)
- ADR-008: Global/Local Costmap 분리
- [Nav2 SMAC Planner 2024 논문](https://arxiv.org/html/2401.13078v1)
- [Nav2 SMAC Planner 문서](https://docs.nav2.org/configuration/packages/configuring-smac-planner.html)
- TASK-029: TraversalGrid (이 알고리즘의 입력 데이터)
- TASK-031: 경로 보간/스무딩 (이 알고리즘의 후처리)
- TASK-040: Hybrid A* (이 알고리즘을 휴리스틱으로 재사용)
