# REQ-247 비상정지와 사람의 개입 — 세우고, 풀고, 옮기고, 자리를 알려 준다 (TASK-268 · 269 · 271 · 142 · 251)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #666 (orca_session_id:33cfbe8d-f10b-4c2a-97e2-e9ab1b5dc26b) |
| 범위 | `git diff 3e0715556..1e1b11527` 의 제품 코드(시험 · `linked_bench` 제외) 가운데: `servers/fleet/src/{estop_latch,estop_latch/store,estop_live,session,comms_config}.rs` · `runtime/estop.rs` · `runtime.rs` 의 닿는 곳 · `serve/estop_api.rs` · `fleet_core/{estops,pose_requests,uncommanded,interrupts,charge_watch,charging}.rs` · `migrations/0024_estop_stops.sql` · 포트 `probe-fleet-interface/src/{stop,pose}.rs` · conduit 어댑터 `{release_cmd,pose_cmd,one_reply,handover}.rs` · VDA5050 어댑터 전체. 화면은 비상정지만: `git diff 3e0715556..a76cd3f0e -- client/src/features/fleet` 가운데 `estop.ts` · `EstopStatus.tsx` · `RobotPopup.tsx` 의 정지 단추 · `FleetView.tsx` 와 `fleetSlice.ts` 의 닿는 곳. |
| 배경 | 비상정지는 누가 세웠고 누가 풀었는지를 갖고, 콘솔에서 두 단계(해제 → 모두 재개)로 끝난다. 한 대만 세울 수도 있다. 사람은 수동으로 로봇을 옮기고, 콘솔에서 로봇의 자리를 알려 준다. 정본 = `TASK-268.md` · `TASK-269.md` · `TASK-271.md` · `design_notes/TASK-268_271_S0_contract.md` · `domain_principles.md`. |
| 먼저 볼 커밋 | `a74dca5c0`(비상정지) · `cb84db5e9`(믿지 않은 로봇이 말한 자리) · `2e70f195a` · `3df0d7dcb`(충전의 끝과 충전기를 놓음) · `bfb91d546` · `51ed1705b`(약한 무선 신호) · `5cd530024` · `981966e33` · `cfcfb8123` · `2aa7c1a06`(VDA5050 의 세부). |
| 렌즈 | ① 세운 로봇이 멈추지 않거나, 풀지 않은 정지가 풀리거나, 재개하지 않은 로봇이 움직이는 길 ② 해제와 재개가 새 정지 · 재시작 · 이중화 인수 · 끊긴 로봇의 재접속과 엇갈리는 순서 ③ 사람이 쥔 로봇(수동 · 옮겨진 로봇 · 자리를 잃은 로봇)에 일이나 길이 나가는 길 ④ 까닭을 말하지 않고 서거나, 풀 방법이 없는 상태 ⑤ 표준(VDA5050 3.0)의 문장과 어댑터의 차이 ⑥ 권한: 누가 세우고 누가 푸는가 ⑦ 화면이 정지의 상태를 틀리게 말하거나, 필요한 때 단추가 없는 길 ⑧ 결정 문서의 문장과 코드의 차이. |
| 이미 확인한 것 | 닿는 시험 묶음과 clippy. 이 묶음의 두 OS 전체 게이트 · e2e 전체 · 실제 스택 드릴은 아직 하지 않았다. 서브 에이전트의 교차 검토를 따로 했다. **이 요청은 그 검토를 전제하지 않는다.** |
| 산출 | 지적마다 심각도 · 위치 · 일어나는 차례(어떤 상태에서 무엇이 오면 무엇이 잘못되는가) · 언제부터. 높음과 중간만 이 묶음에서 고치고 낮음은 적어 둔다. 보고서는 요청 하나에 하나. |
| 리뷰어 | 보고서에 모델을 적는다. 이 요청을 가장 먼저 본다. |
| 검증 제약 | **정적 리뷰만** 하고 `cargo` · 서버 · 도커 · 브라우저를 띄우지 않으며 `.rs` 파일을 쓰지 않는다. `review.py sync` 는 요청을 받은 자리에서 한 번만 한다. |
