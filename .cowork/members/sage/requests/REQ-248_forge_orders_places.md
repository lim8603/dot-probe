# REQ-248 주문의 취소 거절 · 목적지 변경 · 자리와 길의 허가 (TASK-270 · 237 S8 · 269 S4)

| 항목 | 내용 |
| --- | --- |
| 요청자 | Forge #666 (orca_session_id:33cfbe8d-f10b-4c2a-97e2-e9ab1b5dc26b) |
| 범위 | `git diff 3e0715556..1e1b11527` 의 제품 코드(시험 · `linked_bench` 제외) 가운데: `servers/fleet/src/fleet_core/{destination,refused_cancels,withdrawals,holds,intake,priority,order_end,progress,lifecycle,dispatch,allocation,restart_state,traffic,shadow,node_holds,rejoin,stalls,parking,world}.rs` · `servers/fleet/src/{ledger,ledger_restore,persist,host_queue,order,order_manager,place_check,drive_shadow,intake_config,order_retention_config}.rs` · `runtime.rs` 의 닿는 곳 · `core/probe-world/src/interference.rs` · `servers/order-sim` · `proto/order.proto` · `servers/fleet/migrations/`. |
| 배경 | 짐을 든 로봇의 주문을 상위가 취소하면 현장 정책이나 운반물의 `on_cancel` 이 정한 대로 거절하고, 상위는 놓을 곳을 바꿔 보낼 수 있다. 다시 켜진 관제는 링크 위에 있던 로봇과 명단에서 빠진 로봇의 자리를 지킨다. 정본 = `TASK-270.md` · `design_notes/TASK-270_S0_contract.md` · `TASK-237.md` S8 · ADR-034 · 035 · 051 · 088 · 103. |
| 먼저 볼 커밋 | `50bfcf09f`(목적지 변경) · `2106ab71d`(취소의 거절과 `refuse_wait`) · `40f29428a`(운반물의 `on_cancel` · 상위 시뮬레이터) · `6ad73e58c` · `e66fb9924` · `a755f5072` · `04033680c` – `ed6a84be0`(자리와 허가) · `4daa5edb8`(재시작 뒤 망에 돌아온 로봇의 자리). |
| 렌즈 | ① **유실과 거짓**: 주문이나 짐을 잃거나, 끝나지 않은 일을 끝났다고 상위에 알리거나, 짐을 틀린 곳에 내리는 길 ② **이중 배정**: 짐이 있는 로봇의 일이 다른 로봇에 가는 길 ③ 취소 · 변경 · 보류 · 완료가 엇갈리는 순서, 그 단계마다 관제가 꺼지면 무엇이 복원되는가 ④ 비어 있지 않은 자리나 링크를 비었다고 보고 다른 로봇을 들이는 길 ⑤ 까닭 없이 서는 로봇과 끝나지 않는 주문 ⑥ 앞의 판으로 되돌릴 때의 원장 ⑦ ADR 의 문장과 코드의 차이. |
| 이미 확인한 것 | 닿는 시험 묶음과 clippy. 이 묶음의 두 OS 전체 게이트 · 정상 주행 판 · 실제 스택 드릴은 아직 하지 않았다. 서브 에이전트의 교차 검토를 따로 했다. **이 요청은 그 검토를 전제하지 않는다.** |
| 산출 | 지적마다 심각도 · 위치 · 일어나는 차례(어떤 상태에서 무엇이 오면 무엇이 잘못되는가) · 언제부터. 높음과 중간만 이 묶음에서 고치고 낮음은 적어 둔다. 보고서는 요청 하나에 하나. |
| 리뷰어 | 보고서에 모델을 적는다. REQ-247 다음에 본다. |
| 검증 제약 | **정적 리뷰만** 하고 `cargo` · 서버 · 도커 · 브라우저를 띄우지 않으며 `.rs` 파일을 쓰지 않는다. `review.py sync` 는 요청을 받은 자리에서 한 번만 한다. |
