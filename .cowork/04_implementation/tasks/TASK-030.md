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
