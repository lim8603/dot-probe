# TASK-063 — WASM 통합 (probe-world, probe-event)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#632)** — 분석 끝 · 곡선 끝의 방향을 커널에 물음 · 063-2 의 바인딩 `4ab903ed1` · 남음 = 콘솔의 사본 둘(Lux) |
| Milestone | MS-007 Solution Client |
| 담당 | Lux · 커널의 바인딩과 `gen:wasm` = Forge |
| 근거 | [ADR-112](../../03_design_artifacts/adrs/ADR-112.md) D1(같은 판정은 커널 하나) · Master 12-25 「상세 분석을 하고 닫는다」 |

## 1. 분석 결과 (#629)

| 바인딩 | 콘솔 | 처리 |
|---|---|---|
| probe-world 곡선 여덟 · `driveLimits` | 씀 | — |
| probe-world `WasmWorldModel` · `WasmWorldPack` | 안 씀. 입력이 World IR 인데 콘솔은 레이아웃만 받는다 | ADR-112 D3 대로 남긴다. 후보 = 가상 환경 화면(TASK-164) |
| probe-event 전부 | 안 씀. 관제가 펼친 꼴로 보내므로 지금 화면에는 필요 없다 | 실행 묶음 재생(062-3)과 KPI(054-1)로 옮김 |

콘솔이 커널의 판정을 베껴 둔 자리가 셋 있었다.

- `nearestNode.ts` 곡선 끝의 방향: 끝의 제어점 둘이 겹친 곡선에서 커널과 최대 180 도 달랐다 → 커널에 묻게 고침. 사람이 로봇을 손으로 맞출 때 보이는 「돌릴 각도」가 틀렸던 것이고, 관제는 자기 커널로 판정하므로 로봇이 잘못 출발하는 결함은 아니다.
- `fleetPlaces.ts` · `waitModels.ts` 의 「점이 다각형 안인가」: 식은 같다 → 063-2.

## 2. 조각

- **063-2** — Forge 의 몫은 끝(`4ab903ed1` · `polygonContains(vertices, x, y)` · `vertices` 는 `[x0, y0, x1, y1, …]` 로 편 `Float64Array` · 꼭짓점이 없으면 거짓). Lux: 콘솔의 사본 둘을 지우고 그것을 부른다. 확인 = 단위 · 지도와 편집기의 e2e. 끝나면 Done.

## 3. 확인하지 못한 것

- 끝의 제어점이 겹친 곡선이 실제 지도에 있는지.
- 원본이 커널이 아니라 관제 서버에 있는 규칙(갈 수 있는 자리 · 대기 노드의 모델 목록 · 방향 허용치)도 콘솔에 사본이 있다. 읽어 본 범위에서는 같고, 관제의 판정이 마지막이라 이번에 다루지 않는다.
