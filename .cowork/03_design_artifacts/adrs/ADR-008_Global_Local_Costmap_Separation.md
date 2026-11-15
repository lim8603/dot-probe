# ADR-008: TraversalGrid Local Costmap 전환

| 항목 | 내용 |
|------|------|
| 상태 | Accepted |
| 정정됨 | ADR-010. 정정된 자리에는 그 줄에 표지가 있다 — 첫 판의 문장보다 표지를 따른다. |
| 날짜 | 2026-04-07 |
| 관련 Intent | INT-003, INT-004 |
| 관련 Milestone | MS-004 |
| 선행 ADR | ADR-007 (Path Planning Algorithm Selection) |
| 결정자 | lim8603 (Master) |

---

## 컨텍스트

TASK-030 (Cost-Aware A*) 구현 후, TraversalGrid의 확장성 문제가 확인되었다.

### 문제

개념설계 기준 최대 레이아웃: **800m × 600m**.

| 해상도 | 격자 크기 | 셀 수 | 메모리 (셀 버퍼) | A* HashMap 추정 |
|--------|----------|-------|-----------------|----------------|
| 5cm | 16,000 × 12,000 | 1.92억 | 192 MB | 수백 MB |
| 10cm | 8,000 × 6,000 | 4,800만 | 48 MB | ~100 MB |
| 20cm | 4,000 × 3,000 | 1,200만 | 12 MB | ~30 MB |

현재 TraversalGrid는 **전체 맵을 단일 그리드로 생성**하므로, 대형 레이아웃에서:

1. **메모리 과다** — 5cm 해상도로 전체 맵 = 192MB (셀 버퍼만)
2. **A* 탐색 시간 초과** — 192M 셀 탐색은 100ms 제약 내 불가
3. **DynamicObstacle 업데이트 비효율** — 로봇에서 수백 미터 떨어진 셀까지 갱신 대상

---

## 결정

### 1. 로봇: TraversalGrid를 Local Costmap으로 전환

TraversalGrid를 **로봇 중심 롤링 윈도우**로 변경한다.

| 항목 | 현재 | 변경 후 |
|------|------|---------|
| 범위 | 전체 맵 | 로봇 중심 반경 R (기본 25m → 50m × 50m) |
| 해상도 | 5cm | 5cm (유지) |
| 격자 크기 | 맵 의존 (최대 16K×12K) | **고정 1000×1000** (50m / 0.05m) |
| 메모리 | 최대 192 MB | **1 MB** (고정) |
| 갱신 | 전체 recompute | 롤링 윈도우 이동 시 가장자리만 갱신 |

**API 변경:**

```rust
pub struct TraversalConfig {
    pub resolution: f64,          // 0.05 (유지)
    pub inscribed_radius: f64,    // 0.35 (유지)
    pub inflation_radius: f64,    // 0.8 (유지)
    pub obstacle_ttl_ms: u64,     // 3000 (유지)
    pub window_radius: f64,       // 신규: 25.0m (기본)
}
```

- `from_world_model()` → 로봇 초기 위치 기준 윈도우 생성
- `recenter(robot_x, robot_y)` → 신규 메서드, 로봇 이동 시 윈도우 이동
- A*는 Local costmap 위에서만 작동 → 탐색 범위 자동 제한

### 2. 글로벌 경로: Node-Link 그래프 (기존 계획 유지)

장거리 경로는 **Node-Link 그래프 (TASK-033)**가 담당한다.

```
Fleet Server → "Node-A → Node-B → Node-C" (루트 배정)
Robot:
  1. Node-A → Node-B 세그먼트 수신
  2. A* on Local Costmap → 세그먼트 내 상세 경로
  3. MPPI → 실시간 장애물 회피
     (#350 정정 — 원문 「DWA」 · ADR-010 이 MPPI 로 바꿈)
```

Node-Link 그래프가 없는 자유 주행 모드에서도:
- A*의 `max_expansions`로 탐색 한도 설정 → 도달 불가 시 에러
- 먼 목적지는 중간 웨이포인트를 분할하여 로컬 범위 내에서 연속 계획

---

## 고려한 대안

### 대안 1: Global Costmap(저해상도) + Local Costmap(고해상도) 이중 구조

Nav2의 표준 접근. 전체 맵을 10~20cm 해상도로 커버하는 Global costmap + 로봇 주변 5cm Local costmap.

**기각 사유:**
- Probe는 이미 Node-Link 그래프가 글로벌 레벨을 담당
- Global costmap 유지 비용(12~48 MB) 대비 Node-Link 그래프가 더 효율적
- AGV 운영 환경에서 글로벌 costmap보다 노드 기반 루트가 예측 가능하고 안전

### 대안 2: 현재 구조 유지 + 해상도만 낮춤

전체 맵을 20cm 해상도로 유지 → 12M 셀, 12 MB.

**기각 사유:**
- 20cm 해상도에서는 좁은 통로(AGV 폭 + 여유 ~80cm)의 정밀 경로 계획이 어려움
- 로봇 주변의 동적 장애물 정밀도도 20cm로 저하
- 두 가지 해상도가 필요한 본질적 이유가 해소되지 않음

---

## 결과

| 항목 | 상태 |
|------|------|
| TASK-030 §A | TraversalGrid 롤링 윈도우 전환 (Local Costmap) — Done |
| TASK-033 | Node-Link 그래프 (기존 계획, 글로벌 레벨 담당 확인) |
| A* Planner | 변경 없음 (Local costmap 위에서 그대로 동작) |
