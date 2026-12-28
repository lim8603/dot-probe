# REQ-030 TASK-199 S6 — 재시작 뒤 교통 경로 재구성

| 항목 | 내용 |
| --- | --- |
| 요청자 | 주 세션 #242 (TASK-199 S6 · 감사 H15 · ADR-051 Amendment 3) |
| 범위 | `4b87960e..5b6060f0` 의 코드 커밋 하나 `5b6060f0`. `servers/fleet/src/fleet_core.rs`(`restore_routes` · `driving_task` · `plan_from` · `confirm_dispatch` 의 경로 기록 · `dispatch_allocations` 가 「경로 없음」 목록을 받음 · `RobotInput.paused` · 단위 시험 다섯) · `servers/fleet/src/task.rs`(`Task.route` · 직렬화) · `runtime.rs` · `server.rs`(보고된 `paused` 배선) · `tests/conduit_interrupts.rs`(재시작 드릴) |
| 렌즈 | **① 경로 기록**: `confirm_dispatch` 가 `routes[robot]` 를 「목표로 끝나면」 이 태스크의 것으로 본다 — 같은 로봇의 다른 경로(충전 · 주차 이동 · 이전 태스크)가 남아 있으면서 끝 노드가 우연히 같은 경우 · 포트 별칭 목표(`target` 이 노드 id 가 아님)에서 기록이 빠지는 경우 · 기록된 경로가 월드 교체 뒤에도 쓰이는 경우 **② 재구성 조건**: 「보고된 실행 태스크 ∧ 이 로봇에 결속 ∧ 목표 ∧ `Dispatched`/`InProgress` ∧ 경로 없음」을 매 틱 본다 — 재시작이 아닌 평상시에 이 조건이 서서 경로를 잘못 되세우는 길(경로를 지운 뒤 태스크가 아직 안 끝난 틱 · 보류 · 재지정 · SW 업데이트 hold) **③ 멈춤 다시 들기**: 보고된 `paused` 를 교통 멈춤으로 든다 — 남은 구역이 없으면 `released` 로 Resume 하는 갈래 · `interrupt_undelivered` 와 겹칠 때 · VDA5050 차량 버튼 멈춤(알려진 한계) 외에 사람이 멈춘 것을 관제가 풀어 버리는 다른 길 **④ 닫힌 쪽**: 경로를 못 세운 로봇을 Pause 하고 `fleet_route_unavailable` 에 합류 — dispatch 쪽 판정과 한 번에 내는 순서 · 경로가 서기 전에 태스크가 끝나면 `paused` 가 남는가 |
| 배경 | 감사 H15 · 설계 = `.cowork/04_implementation/tasks/TASK-199_S6_design.md` · ADR-051 Amendment 3 |
| 기준점 | `4b87960e` — 이 앞의 코드는 REQ-001 ~ 029 로 보냈다 |
| 알려진 한계 | 충전 · 주차 이동(`charge_assignments` · `park_moves`)의 재시작 의미는 남김 · 드릴의 최소 conduit 로봇은 움직이지 않아 「멈춘다」를 `paused` 보고로 확인했다 · 드릴은 원장(DB)을 거치지 않고 미션을 복제해 되살렸다(원장 왕복은 단위 시험 `through_the_ledger` 가 본다) |
| 재현 테스트 | 순서 · 경합이 얽힌 지적은 재현 테스트 초안을 보고서에 함께 적어 주세요(PROP-006 D5). 도우미 = `fleet_core` 시험 `restarted_while_driving` · `driving` · `sent_to` · `through_the_ledger` · 드릴 `runtime` · `attach` · `drive_until` |
