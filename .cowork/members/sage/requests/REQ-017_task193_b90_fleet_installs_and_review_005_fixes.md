# REQ-017 TASK-193 B90 관제 여럿(M1~M4) · 리뷰 005 수정 · 등록 신원 확인 검토

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #228 (리뷰 005 처리 · TASK-193 B90 M4) |
| 범위 | `5716cc17..d9231800` 의 코드 커밋 — ① B90(ADR-082) M3 `519c28f9` · `0be16b32`(관제 인계에 호스트 · 짝 id) · M1 `b1b5b268` · `1820a2b1`(`solution_fleets.rs` · `0090` · `PUT /solutions/{id}/fleet`) · M2 `c782736d`(`fleet_client.rs` 라우팅 · `fleet_handover.rs` · SW 해제 신호) · 결함 `bb46c0c3`(빈 명단 `InitFleet`) · M4 서버 `deb63db1` · `055fd7f4`(`Refused` 코드 · `fleet-console`) · `c6d99123`(관제 `/status` `active_alarms`) · M4 화면 `906d39bc`(`client/src/features/solution/{fleetChoice,FleetInstallFields,FleetCard}` · `SolutionDetailView` · `SwInstancesPanel` · `client/src/features/fleet/{FleetView,fleetSocket,fleetSlice,useLiveSolutions,liveAlarms}`) ② 리뷰 005 수정 `41033a4c`(`servers/agent/src/{dbrole,dbwatch}.rs` · `servers/fleet/src/{replication,ledger}.rs` · `bin/serve.rs` `take_lease` · `0008_db_promotions`) ③ 곁가지 `62e0592c` · `b7918210`(`EnrollRequest.agent_id`) · `fe08c5a3`(승격이 시뮬레이터를 풂). 설계 근거 = TASK-193 §21 · ADR-082(D8 포함) · ADR-081 D9 #228 개정 · 리뷰 005 처리 절 |
| 렌즈 | **다른 솔루션의 관제로 가는 길**(라우팅 · 인계 · 재동기화 · SW 해제 · 콘솔 소켓과 HTTP 가 서로 다른 관제로 갈 수 있는가 — 층 전환 중 늦은 응답 · 모듈 전역 주소) · 짝 규칙(G2 · G3 · G4)의 빈틈(동시 저장 · 복제 · 삭제 · 리스를 쥔 짝) · 거절 코드의 `field` 가 틀린 칸을 가리키는 경우 · 리뷰 005 R1 수정이 막지 못하는 되감기(승격 기록과 실제 리스 보유의 불일치 · 기록 뒤 리스 상실 · 옛 버전 원장) · 「설명 없는 승격」 기록이 정상 전환에서 거짓 알람을 내는가(12배 대기) · 등록 신원 확인의 우회(대소문자 · 빈 id) · 화면이 서버 규칙과 어긋나 막아야 할 것을 통과시키거나 통과할 것을 막는가 |
| 배경 | ① 솔루션이 관제 설치본을 고르고 이중화면 메인 · 백업 · 한 관제에 실행 중 솔루션 하나 ② 솔루션은 배경 하나 · 크로스맵 임무는 솔루션 사이(ADR-082 D8) ③ 관제 화면은 라이브마다 그 관제의 콘솔 주소로 붙고 전환 때 상태를 비운다 ④ 관제 화면 부분은 분석 에이전트가 구현했다 |
| 기준점 | `5716cc17` — 이 앞의 코드 변경은 REQ-001 ~ 016 과 리뷰 001 ~ 005 로 보냈다 |
| 알려진 한계 | 라이브 전환 때 관제가 따라가지 않는다(§22 설계 대기 · Master) · 관제 모니터 e2e 스펙은 `FLEET_GRPC_URL` 이 있으면 G2 에 걸린다(다음 세션) · 관제 화면 주석에 floor 낱말이 남음 · M5 드릴(관제 둘 · 솔루션 둘) 미실행 — `/status` 알람 수와 층 전환은 실 관제 둘로 돌려 보지 않았다 · 관제 알람은 프로세스 메모리에만 있어 올린 직후 죽으면 사라진다 |
