# TASK-030: Cost-Aware A* Path Planner (SmacPlanner2D 스타일)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-030 |
| 관련 Milestone | MS-004 (Phase 3) |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-07 |
| 세션 | #017 |

---

## 의도

TraversalGrid(2D 비용 맵) 위에서 시작점→목표점의 최적 경로를 탐색하는 글로벌 경로 계획 알고리즘을 구현한다. ROS2 Nav2 SmacPlanner2D 스타일의 Cost-Aware 접근.

## 구현 내용

- `AStarPlanner`: 8방향 Cost-Aware A* (astar.rs 신규)
- Octile distance 휴리스틱 (admissible + consistent)
- 비용 함수: `base_distance + cost_weight × cell_cost/252 + direction_change_penalty`
- 대각선 코너 컷 방지 (인접 직교 셀 2개 검사)
- Collinear waypoint 제거 (방향 전환점 + start + goal만 출력)
- 시작점 LETHAL/INSCRIBED 허용 (탈출 경로 계획 가능)
- `AStarConfig`: cost_weight, direction_change_penalty, allow_unknown, max_expansions

## 주요 결정

- ADR-007 작성: 8종 알고리즘 비교 → Cost-Aware A* 채택, JPS/Field D*/State Lattice/DRL 탈락
- TASK-040 범위 변경: SMAC Lattice → Hybrid A* (이 A*를 휴리스틱으로 재사용)
- NavFn 스타일이 아닌 SMAC 2D 스타일 (costmap 가중치 완전 반영)

## 산출물

- `core/probe-robot/src/astar.rs` (신규)
- `core/probe-robot/src/lib.rs` (수정 — 모듈 등록 + re-export)
- `docs/algorithms/cost-aware-astar.md` (신규 — 알고리즘 상세 문서)
- `adrs/ADR-007_Path_Planning_Algorithm_Selection.md` (신규)

## 테스트

- 26개 (기본 경로 4 + 에러 7 + 시작점 예외 2 + cost 인식 2 + 방향 페널티 1 + 안전 1 + unknown 2 + 단순화 2 + 휴리스틱 3 + 표시 1 + 통합 1)

---

## 스텝

| 스텝 | 제목 | 상태 |
|---|---|---|
| §A | TraversalGrid 롤링 윈도우 전환 (Local Costmap) | Done |

---

## §A — TraversalGrid 롤링 윈도우 전환 (Local Costmap) (옛 번호 `TASK-030A`)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-030 §A |
| 관련 Milestone | MS-004 (Phase 3) |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-07 |
| 세션 | #017 |

---

### 의도

800m×600m 최대 맵에서 5cm 해상도 = 1.92억 셀 → 메모리 192MB, A* 탐색 수 초. 전체 맵 단일 그리드는 확장성 불가. 로봇 중심 롤링 윈도우로 전환하여 고정 크기 Local Costmap을 유지한다.

### 구현 내용

- `TraversalConfig.window_radius` 추가 (기본 25.0m → 50m×50m = 1000×1000 cells = 1MB)
- `from_world_model()` → `center: (f64, f64)` 파라미터 추가
- `recenter()` 신규 — 윈도우 이동 + StaticTraversalLayer 재구축 + recompute
- `center()` 신규 — 현재 윈도우 중심 좌표 반환
- `window_radius: 0.0` → 전체 맵 모드 (하위 호환, 테스트용)
- `StaticTraversalLayer::rebuild()` 추출 — rasterize 로직을 `new()`와 공유

### 주요 결정

- ADR-008 작성: 전체 맵 단일 그리드 확장성 문제 → Local Costmap 전환
- 글로벌 경로는 Node-Link 그래프(TASK-033)가 담당 확인
- Global Costmap(저해상도) 이중 구조 기각: Node-Link가 이미 글로벌 레벨 담당

### 산출물

- `core/probe-robot/src/traversal.rs` (수정 — window_radius, recenter, center, rasterize 분리)
- `adrs/ADR-008_Global_Local_Costmap_Separation.md` (신규)

### 테스트

- 7개 (windowed_grid_has_fixed_size, windowed_grid_center, windowed_grid_sees_obstacle_within_window, windowed_grid_outside_window_is_unknown, recenter_moves_window, recenter_rebuilds_static_layer, full_map_mode_when_window_radius_zero)
