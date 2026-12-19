# REQ-209 ADR-113 — 공개 전 한 판(7) 계약과 그 판에 미리 넣을 칸 셋의 설계 리뷰 (코드 전)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #580 |
| 범위 | 설계 문서만 — `.cowork/03_design_artifacts/adrs/ADR-113_One_Contract_Version_Before_Going_Public.md` · `.cowork/03_design_artifacts/design_notes/contract_v7_fields.md`. 대조할 코드 = develop 머리의 `ports/probe-fleet-interface/src/{state,types,handover}.rs` · `servers/robot/src/fleet_link.rs` · `plugins/adapters/interfaces/probe-fleet-interface-conduit/src/lib.rs` · `plugins/adapters/interfaces/probe-fleet-interface-vda5050/src/{types,mapper}.rs` · `proto/` 의 conduit. 판 접기 구현(D1 · D2)은 별도 브랜치에서 진행 중이라 범위 밖(S5 에서 함께 본다). |
| 렌즈 | ① **안전** — `Release.route_hash` 로 로봇이 엉뚱한 경로의 해제를 버리는 것이 모든 순서(해제와 디스패치 재전송의 추월 · 재접속 · 관제 재시작)에서 서는가 · 링크 중간 허가(`released_beyond_mm`)의 기준점과 늘리기만 규칙에 빈틈이 있는가 ② **무언정지** — 노드를 물었는데 오지 않는 로봇 · 해시가 계속 어긋나는 로봇 · 맵을 말하지 않는 로봇이 알람 없이 서는 갈래가 있는가 ③ **비었을 때의 해석**(D6)이 언제나 덜 들이는 쪽인가 — 특히 `released_beyond_mm` 0 과 「말하지 않음」을 가르지 않는 판단 · `held_route` 의 세 값 ④ **대역폭 · 부하** — 해시 매 프레임 + 사건 때 노드(B 안)가 300 대 · 무선에서 성립하는가 · 재시작 직후 일제히 노드를 싣는 순간 ⑤ **공개 뒤 깨질 모양** — 지금 넣지 않으면 공개 뒤 계약을 깨야 하는 칸이 더 있는가(D7 의 미션 중 배치 전환 외에) ⑥ VDA5050 대응(`distanceSinceLastNode` · `nodeStates` · `agvPosition.mapId`) — 3.0 기준으로 맞는가. |
| 배경 | TASK-262 §3A ③ · TASK-261 · MS-015 T7 · TASK-144 · ADR-051 · ADR-103 · ADR-087 Am.4. 설계 초안은 서브에이전트(Fable)가 쓰고 Forge 가 검수했다(인용 코드 위치 확인 · D7 을 ADR-087 로 확인). 이 요청은 그 검수를 전제하지 않는다. Forge 가 정한 넷(`route_hash` 필수 · 해시 16 글자 · `z` 넣음 · `stops_on_links` 넣음)도 리뷰 대상이다. 보고서는 요청 하나에 하나. |
