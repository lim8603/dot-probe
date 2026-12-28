# TASK-031: 경로 스무딩 (Circular Arc + Iterative Smoothing)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-031 |
| 관련 Milestone | MS-004 (Phase 3) |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-07 |
| 세션 | #017 |

---

## 의도

A* 출력 웨이포인트의 45/90도 급격한 꺾임을 부드러운 경로로 변환하여, PathPlanner가 정지 없이 연속 주행할 수 있게 한다.

## 구현 내용

- `PathSmoother`: 2단계 스무딩 (smoother.rs 신규)
  - Phase 1: Circular Arc Insertion — 꺾임점에 접선 원호(fillet arc) 삽입, G1 연속
  - Phase 2: Iterative Weighted Average — Nav2 Simple Smoother 방식, costmap 장애물 안전
- `SmootherConfig`: arc_radius, arc_step_distance, w_smooth, w_data, max_iterations, tolerance
- 드라이브별 arc_radius: 0.0 (Mecanum), min_turning_radius (SingleSteer/DoubleSteer)
- 엣지 케이스: 근직선 생략 (<5도), 짧은 세그먼트 반지름 클램핑, U턴 반원 처리

## 주요 결정

- SG 필터 탈락: 신호처리 도구, 곡률 연속성/최소회전반경/장애물 안전 제어 불가, Nav2에서도 보조 용도만
- 9종 알고리즘 비교 리서치 수행 (Circular Arc, SG, Bezier, Catmull-Rom, B-Spline, Clothoid, Dubins/RS, TEB, Gradient-based)
- B-Spline은 Phase 2 후보로 보류 (G1 곡률 불연속이 문제가 되면 C2 업그레이드)
- 제목 변경: "경로 보간 (직선/호) + Savitzky-Golay 스무딩" → "경로 스무딩 (Circular Arc + Iterative Smoothing)"

## 산출물

- `core/probe-robot/src/smoother.rs` (신규)
- `core/probe-robot/src/lib.rs` (수정 — 모듈 등록 + re-export)
- `docs/algorithms/path-smoothing.md` (신규 — 알고리즘 비교 + 상세 문서)

## 테스트

- 16개 (원호 삽입 7 + 반복 스무딩 4 + 통합 5)
