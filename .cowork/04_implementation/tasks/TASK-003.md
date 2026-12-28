# TASK-003: probe-world (IR 4-Layer, Zone, RouteGraph)

| 항목 | 내용 |
|------|------|
| Task ID | TASK-003 |
| 관련 Milestone | MS-001 |
| 담당 | Forge |
| 상태 | Done |
| 완료일 | 2026-04-04 |
| 세션 | #009 |

---

## 의도

Probe 시스템의 공간 모델을 구현한다.
4계층 IR(Intermediate Representation)과 A* 경로 탐색으로 시뮬레이션 월드를 표현한다.

## 구현 내용

- 4-Layer IR 구조: Physical → Logical → Semantic → Simulation
- Zone, Entity 모델링
- RouteGraph + A* pathfinding (Euclidean heuristic)
- WorldPack, WorldModel 통합 인터페이스
- 에러 타입 정의

## 주요 결정

- A* with Euclidean heuristic 채택 (Human 요청)
- File I/O 지연 — WASM 호환성 확보를 위해 직접 파일 접근 배제

## 산출물

- `core/probe-world/src/` (7 모듈: entity, layer, route_graph, world_pack, world_model, error, lib)

## 테스트

- 16개 (경로 탐색, IR 레이어 변환, Zone 검증)
