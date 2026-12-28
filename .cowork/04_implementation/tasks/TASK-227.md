# TASK-227 — 선언된 뜻을 실행에 잇기: 구역 · 링크 속도 · 노드 제약

| 항목 | 값 |
|---|---|
| 상태 | **Done (#319)** — S1 `fed9565e` · S2 Pulse `cf4e4eea`(계약은 꾸러미에 있었다) · S3 `4057341e`(교통 대기 자리 → B15) · S4 `1e3cad0c`(`rules_ref` → TASK-228) · S5 #319 |
| 담당 | Forge + Sage · S2 로봇 쪽 = Pulse |
| Milestone | MS-005 |
| Intent | INT-004 |
| 유래 | #317 사전조사 확인 — 계약 · 편집기에 칸이 있고 문서 · 주석이 뜻을 약속하는데 관제 · 로봇이 실행 때 읽지 않는 칸, 그리고 겹친 구역 결함 → 계획 「모두 제안대로」 |
| 관련 | ADR-094 D5(진입 링크 속도 = `speed_limit`) · ADR-072 · ADR-075 · `core/probe-world/src/types.rs`(`ZoneTaxonomy` 주석) · [TASK-220_gaps.md](../../03_design_artifacts/design_notes/TASK-220_gaps.md) P2 · P3 · P4 · 문서 불일치 |

## 1. 목표

이미 정한 뜻을 실제로 동작하게 한다. 새 정책은 만들지 않는다 — 정책이 걸린 구역 속성 · 포트 점유는 TASK-228.

## 2. 조각

| # | 내용 | 몫 | 확인 |
|---|---|---|---|
| S1 | **겹친 구역 점유 결함** — 로봇이 선 자리가 구역 둘에 들면 첫 구역만 점유한다(`fleet_core.rs` `zone_of` = 첫 일치) → 든 구역 모두 | 메인 | ✅ #317 `fed9565e` — 더 깊은 얼굴도 함께: 두 구역에 선 로봇이 이미 든 구역을 「다음 구역」으로 매 틱 요청(`entry_along` 이 안쪽 출발점에 0) → 안에 선 채 멈추거나 앞 구역을 요청 없이 들어감. 고침 = `zones_of`(점유 · 화면 상태) · `next_hop_zones`(지금 든 구역 모두 뺌 · 한 점에서 동시에 드는 구역 모두) · 모두 허가될 때만 진행 · `last_grant` = 목록. 시험 둘 · 변이 셋 잡힘 · 관제 스위트 890 초록 |
| S2 | **링크 `speed_limit` 을 로봇까지** — 로봇 추종기가 링크 상한을 지킨다(ADR-094 D5 진입 링크 감속 · 호 속도). **#319 확인: 계약 · 관제 몫은 이미 있다** — 꾸러미 `LayoutLink.speed_limit`(ADR-087 · `probe.layout.v2`)이 링크마다 싣고, 0 이하는 승격 검사 `link_speed_positive` 가 막고, 로봇은 경로를 링크마다 꾸러미에서 읽는다(`servers/robot/src/layout_store.rs` `leg_of` · TASK-221). 빈 곳 = `leg_of` 가 상한을 버린다 · `Leg`(`core/probe-robot/src/types.rs`)에 칸 없음 · 추종기가 지키지 않음. 디스패치 경로점에 따로 싣지 않는다(출처 둘 · ADR-094 D5 「출처 하나」). VDA5050 edge `maxSpeed` 는 → **TASK-142**(지금 매퍼는 경로를 싣지 않는 `ORIGIN` → 목적지 두 노드 주문이고 서버 소비자가 없다 · 실어댑터가 경로 링크를 매핑할 때 함께) | **Pulse**(`leg_of` → `Leg` → 추종기 · 메인 몫 없음) | ✅ #319 Pulse `cf4e4eea` · merge `63b6db6f` — `Leg.speed_limit`(양수 · 유한만 · 도크 진입 · 진출 구간 포함) · 추종기 최고 속도 = min(최대, 이 구간 상한, 다음 구간 상한까지 미리 감속 √(v²+2·a·d) · d = 구간이 바뀌는 지점까지 · a = 성형기 감속) · 메카넘 횡 보정도 상한 안 · 변이 6 잡힘 · RT PC 1,821 |
| S3 | **노드 `charging-only` · `no-stop`** — 경로가 충전 전용 노드를 지나가지 않고 · 정지 금지 노드에 서지 않는다(목적지 · 대기 · 교통 대기 자리) | 메인 | ✅ #319 — `RouteGraph::shortest_path` = 충전 전용 노드는 출발 · 목적지만(판정 · 비용 · 계획기 · 콘솔 미리보기가 한 함수) · `RouteNode::ends_moves` 가 아닌 노드 = 주문 목적지 거절(`place_node` → `DestinationUnavailable`) · 대기 노드 · 대피 노드 · SW 업데이트 정비 지점 · 운영자 「다른 곳으로」에서 뺌 · 일반 충전기 설 자리는 정지 금지 노드를 건넘 · 승격 검사 `wait_nodes_enough` 가 관제와 같은 기준(도크 · 정지 금지 · 충전 전용 뺌). **곁가지 실결함 고침**: 관제 계획기가 꺼진 노드 · 링크를 몰랐다(설계 그래프로 만들어 운영 오버라이드 · 설계 꺼짐을 안 봄 → 접수 판정은 켜진 그래프 · 디스패치는 꺼진 통로로) → `PlanRequest.closed_nodes` · `closed_links`(`WorldContext` 가 매 요청에 실음). **남음**: 교통 대기 자리 — 관제는 서는 자리를 고르지 않는다(거부를 받은 틱의 자리에서 바로 `Pause`) · 정지 금지 노드에 서지 않게 하려면 멈출 자리를 고르는 설계가 필요 = 고급 교통(B15) 몫으로 넘김 |
| S4 | **`restricted` · `safety` 구역** — 경로 계획이 통과하지 않는다(`types.rs` 주석 「traversal keep-out」) · `rules_ref` 를 World IR 로. **#319 Master 결정: `restricted` = 허가된 일만** — 그 안이 목적지인 이동만 들어가고 다른 경로는 지나가지 않는다(충전 전용 노드의 구역판) · `safety` = 목적지로도 들어가지 않는 통과 금지 | 메인 | ✅ #319 — `WorldContext` 가 켜진 두 구역의 노드(안) · 링크(`entry_along` = 들어감)를 세어 두고 `closed_for(출발, 목적지)` 로 닫는다: `safety` = 출발점이 안이 아니면 닫음 · `restricted` = 출발 · 목적지가 안이 아니면 닫음 · 계획 요청 · 접수 판정 · 대기 · 대피 비용이 한 함수(`WorldContext::route`) · `place_node` = `safety` 안 거절 · 대기 · 대피 노드 = 두 구역 안 뺌 · 승격 검사 `wait_nodes_enough` 같은 기준 · 꺼진 구역 = 규칙 없음 · `types.rs` 주석을 실제 거동으로. 시험 넷 · 변이 셋 잡힘. **`rules_ref` → TASK-228**(overlay · 편집기에 칸이 없고 읽는 곳도 없다 — 구역 속성의 모양을 정할 때 함께) | 경로 계획 시험 |
| S5 | **문서 불일치** — `domain_model.md` 링크 칸 · ADR-020 방향 서술(포인터) · 용어집 정비 지점 · `interface_contract.md` `maxSpeed` → 3.0 `maximumSpeed` · ADR-064 레이어 의미 「5종」 → 3종 · 편집기가 옛 배치 포트의 `contact_offset` 을 지우는데 `dock_shape` 는 요구하는 어긋남 | 메인 | ✅ #319 — `domain_model.md` 노드 · 링크 칸(방향 칸 걷음 · drive · enabled · 제약의 뜻) · 구역 뜻(restricted · safety) · ADR-020 137 행에 ADR-072 포인터 · 용어집 정비 지점(노드에만 · 고르지 않는 자리) · `interface_contract.md` + **코드** VDA5050 edge `max_speed` → `maximum_speed`(직렬화 `maximumSpeed` · 3.0 원문 대조 · 단언 시험) · ADR-064 「5종」 → 3종(`Structure` · `Drawing` · `Excluded`) · 편집기: 설비가 붙은 물리 포트는 자기 `contact_offset` 을 저장하고 포트 카드에서 편집(바닥 자리는 지움 · 서버 계약 「물리 포트는 자기 값」과 승격 `dock_shape` 에 맞춤 · vitest 하나) · `types.rs` 구역 주석 = S4 |
