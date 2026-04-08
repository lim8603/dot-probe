# TASK-030A: TraversalGrid 롤링 윈도우 전환 (Local Costmap)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-030A |
| 관련 Milestone | MS-004 (Phase 3) |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-07 |
| 세션 | #017 |

---

## 의도

800m×600m 최대 맵에서 5cm 해상도 = 1.92억 셀 → 메모리 192MB, A* 탐색 수 초. 전체 맵 단일 그리드는 확장성 불가. 로봇 중심 롤링 윈도우로 전환하여 고정 크기 Local Costmap을 유지한다.

## 구현 내용

- `TraversalConfig.window_radius` 추가 (기본 25.0m → 50m×50m = 1000×1000 cells = 1MB)
- `from_world_model()` → `center: (f64, f64)` 파라미터 추가
- `recenter()` 신규 — 윈도우 이동 + StaticTraversalLayer 재구축 + recompute
- `center()` 신규 — 현재 윈도우 중심 좌표 반환
- `window_radius: 0.0` → 전체 맵 모드 (하위 호환, 테스트용)
- `StaticTraversalLayer::rebuild()` 추출 — rasterize 로직을 `new()`와 공유

## 주요 결정

- ADR-008 작성: 전체 맵 단일 그리드 확장성 문제 → Local Costmap 전환
- 글로벌 경로는 Node-Link 그래프(TASK-033)가 담당 확인
- Global Costmap(저해상도) 이중 구조 기각: Node-Link가 이미 글로벌 레벨 담당

## 산출물

- `core/probe-robot/src/traversal.rs` (수정 — window_radius, recenter, center, rasterize 분리)
- `adrs/ADR-008_Global_Local_Costmap_Separation.md` (신규)

## 테스트

- 7개 (windowed_grid_has_fixed_size, windowed_grid_center, windowed_grid_sees_obstacle_within_window, windowed_grid_outside_window_is_unknown, recenter_moves_window, recenter_rebuilds_static_layer, full_map_mode_when_window_radius_zero)
