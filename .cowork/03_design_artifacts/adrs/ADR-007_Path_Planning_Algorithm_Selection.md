# ADR-007: 경로 계획 알고리즘 선택 — Cost-Aware A* 우선, Hybrid A* 후속

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 날짜 | 2026-04-07 |
| 관련 Intent | INT-003, INT-004 |
| 관련 Milestone | MS-004 (Phase 3, 6), MS-005 |
| 선행 ADR | ADR-006 (Robot Port Architecture) |
| 결정자 | lim8603 (Master) |

---

## 컨텍스트

TASK-030 착수 전, 글로벌 경로 계획 알고리즘을 결정해야 한다. 현재 인프라:

- **TraversalGrid** (TASK-029 Done): 가중치 비용 맵 0~254, Static/Dynamic/Inflation 3레이어
- **NavigationPort** trait (ADR-006 §1.1): 플러그인 구조, 전용 OS 스레드 50ms default (ADR-010)
- **4종 드라이브 타입**: Differential, Mecanum (홀로노믹) / SingleSteer, DoubleSteer (비홀로노믹)
- **별도 계획**: Node-Link 그래프 (TASK-033), MPPI 로컬 플래너 (TASK-032, ADR-010)

기존 PathPlanner (MS-002)는 순차 웨이포인트 추종기이며, 그리드 탐색 기반 경로 생성은 없다.

---

## 결정

### 1단계: Cost-Aware A* (TASK-030)

~~홀로노믹 로봇(Differential, Mecanum)~~ **제자리 회전이 되는 로봇(Differential, Mecanum — 차동 구동은 옆으로 못 가는 비홀로노믹이고 2D A\* 가 통하는 까닭은 제자리 회전이다)**(#350 정정 — 분류 낱말만 고침 · 플래너 배정은 그대로)용 글로벌 플래너로 **Cost-Aware A*** 를 구현한다.

- ROS2 Nav2 SmacPlanner2D 스타일 (NavFn 스타일이 아님)
- TraversalGrid의 inflation 가중치(1~252)를 경로 비용에 완전 반영
- 8방향 탐색, 방향 전환 페널티 적용
- 후속 Hybrid A*의 **휴리스틱 함수로 재사용**

### 2단계: Hybrid A* (TASK-040 범위 수정)

비홀로노믹 로봇(SingleSteer, DoubleSteer)용 글로벌 플래너로 **Hybrid A*** 를 구현한다. **(#350 주석 — ADR-010 은 DoubleSteer 에 크랩 주행 축을 두고 비용 함수를 Mecanum 과 같은 쪽(`TwirlingCost`)으로 묶었다 · DoubleSteer 의 플래너 배정이 맞는지는 이 정정이 정하지 않는다)**

- SE2 상태 공간(x, y, theta), Dubins(전진) + Reeds-Shepp(전후진) 모션 모델
- 1단계의 2D A*를 휴리스틱으로 활용 (SMAC 접근 방식)
- 기존 TASK-040 "SMAC Lattice Planner" → **"Hybrid A* Planner"로 변경**

### 3단계: D* Lite (필요 시)

- DynamicObstacleLayer 변경 시 증분 재계획용
- **1단계 벤치마크에서 A* 전체 재계획이 100ms 초과할 경우에만 도입**
- 대부분의 창고/공장 환경에서 A* 전체 재계획이 충분히 빠름

---

## 알고리즘 비교

### 종합 비교표

| 알고리즘 | 속도 | 경로 품질 | 비홀로노믹 | 증분 재계획 | Costmap 가중치 | 구현 난이도 | 산업 채택 |
|----------|------|----------|-----------|-----------|--------------|-----------|----------|
| **A* (Cost-Aware)** | ★★★ | ★★★ | X | X | O | 쉬움 | 최다 |
| **Weighted A*** | ★★★★ | ★★☆ | X | X | O | 쉬움 | 높음 |
| **Theta*** | ★★★ | ★★★★ | X | X | 변형 필요 | 중간 | 중간 |
| **JPS** | ★★★★★ | ★★★ | X | X | X (uniform만) | 중상 | AMR 부적합 |
| **D* Lite** | ★★★ (재계획 ★★★★★) | ★★★ | X | O | O | 중상 | 높음 |
| **Hybrid A*** | ★★★ | ★★★★★ | O | X | O | 높음 | 최다 (AGV) |
| **State Lattice** | ★★★ | ★★★★★ | O | X | O | 높음 | 높음 |
| **Field D*** | ★★★ | ★★★★ | X | O | O | 매우 높음 | 낮음 |

### 성능 참고 (ROS2 Nav2 2024 벤치마크, 33,600m² 창고)

| 플래너 | 75m 경로 평균 시간 | 비고 |
|--------|-------------------|------|
| SMAC 2D A* | 243ms | Cost-aware, 가장 짧은 경로 |
| SMAC Hybrid A* | 144ms | Dubins/RS 모델, 비홀로노믹 |
| SMAC Lattice | 113ms | 모션 프리미티브 사전 계산 |
| NavFn | 393ms | 레거시, SMAC 대비 38% 느림 |

---

## 고려한 대안 및 탈락 사유

### JPS (Jump Point Search)

**탈락.** TraversalGrid가 non-uniform cost (inflation decay 1~252)인데, JPS는 **uniform-cost 그리드 전용**이다. Inflation 가중치를 무시하므로 장애물 근처 경로를 피할 수 없다. AMR costmap에 구조적으로 부적합.

### State Lattice

**보류.** Hybrid A* 대비 성능 차이 5% 미만(Nav2 벤치마크)이면서, Probe의 4종 드라이브 타입별 모션 프리미티브를 사전 생성해야 하는 작업량이 크다. Hybrid A* 구현 후 필요성 재평가.

### Field D*

**탈락.** 셀 경계 보간 로직의 구현 복잡도가 높고, 에지 케이스 처리가 어렵다. Theta* + 후처리 스무딩으로 유사한 경로 품질을 달성 가능. 실내 AMR에서 산업 채택도 낮음.

### Theta* (Any-angle)

**독립 구현 보류.** Any-angle 경로 품질은 우수하나, 현재 아키텍처에서 경로 스무딩(TASK-031)이 별도로 계획되어 있어 A* + 스무딩 조합이 더 실용적. Costmap 가중치 활용에도 변형이 필요.

### DRL 기반 (Deep Reinforcement Learning)

**탈락.** 프로덕션 안전 보장 미검증, sim-to-real 전이 문제, 해석 가능성 부족. 연구 단계.

---

## 구현 아키텍처

```
NavigationPort (trait, ADR-006 §1.1)
  ├── GridAStarPlanner        ← TASK-030 (Cost-Aware 2D A*)
  ├── HybridAStarPlanner      ← TASK-040 (Hybrid A* + Dubins/RS)
  └── NodeLinkPlanner          ← TASK-033 (레이아웃 기반)
```

| Phase | TASK | 알고리즘 | 대상 로봇 | 비고 |
|-------|------|---------|----------|------|
| 1 (즉시) | TASK-030 | Cost-Aware A* | Diff, Mecanum | baseline, Hybrid A* 휴리스틱 재사용 |
| 2 (후속) | TASK-040 | Hybrid A* | SingleSteer, DoubleSteer | SMAC Lattice에서 변경 |
| 3 (조건부) | 신규 | D* Lite | 전체 | Phase 1 벤치마크 100ms 초과 시만 |

---

## TASK-040 범위 변경

- **변경 전**: SMAC Lattice Planner (State Lattice A*)
- **변경 후**: Hybrid A* Planner (Dubins/RS 모션 모델)
- **사유**: State Lattice 대비 성능 차이 미미, 모션 프리미티브 사전 생성 불필요, 산업 채택도 동등 이상

---

## 참고 자료

| 출처 | 내용 |
|------|------|
| Nav2 SMAC Planner 2024 논문 | Cost-Aware Kinematically Feasible Planning (arxiv 2401.13078) |
| Nav2 SMAC Planner 문서 | docs.nav2.org SmacPlanner 설정 가이드 |
| Path Planning for AMR 2025 서베이 | PMC 11861809 |
| Comprehensive Review 2025 | ScienceDirect S2590123025038034 |
| Improved Hybrid A* 2022 | MDPI Applied Sciences 12(12)/5999 |
| D* Lite 원논문 | Koenig & Likhachev, AAAI 2002 |
| Theta* 원논문 | Nash et al., arxiv 1401.3843 |
| pathfinding Rust 크레이트 | v4.14, A*/Dijkstra/BFS/Fringe/IDA* (참고용, 직접 구현 권장) |

---

## 결과

- TASK-030: Cost-Aware A* 구현 착수
- TASK-040: "SMAC Lattice Planner" → "Hybrid A* Planner"로 제목/범위 변경
- D* Lite: TASK-030 벤치마크 결과에 따라 별도 TASK 등록 여부 결정
