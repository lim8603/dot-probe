# TASK-232 — 배차 응답 대기가 틱과 비상정지를 붙잡지 않는다

| 항목 | 값 |
|---|---|
| 상태 | **Done (#346)** — S1 `68bd0f1b` · S2 `699fabc1`(Master 「권고대로」 · ADR-015 §11 Amendment) · S3 `8642e0ab` + 실제 스택 드릴 |
| 담당 | Forge + Sage |
| Milestone | MS-005 |
| Intent | INT-002 |
| 유래 | 리뷰 `review_2026-10-23_002.md` R1(Gemini · 서버 성능 · 주 세션 #344 확인 = 실결함) |
| 관련 | ADR-015 §1 · §11(Fast Path 비상정지) · ADR-052 §D6(conduit MQTT 어댑터) · `servers/fleet/src/runtime.rs` `tick_gated` · `send_dispatch` · `RobotActor::run` · 도메인 원칙(무언정지 금지 · 안전 경로는 다른 일 뒤에 줄 서지 않는다) |

## 1. 결함 (확인한 것)

- **틱의 직렬 대기**: `tick_gated` 가 한 틱의 배차를 로봇마다 차례로 `send_dispatch(...).await` 하고, 각각 `ack_timeout_ms`(기본 50 ms)까지 기다린다 → 응답이 느린 로봇 넷이면 5 Hz 틱(200 ms)을 다 쓴다.
- **중복 배차 적재**: 50 ms 안에 답이 없으면 과제는 미확정으로 남아 다음 틱에 다시 나간다. 그런데 액터는 첫 배차를 아직 어댑터 안에서 기다린다(conduit MQTT `DISPATCH_ACK_TIMEOUT` = 10 s) → 같은 배차가 명령 큐(32)에 틱마다 쌓인다. 늦게 온 수락은 버려진다.
- **비상정지 기아**: `RobotActor::run` 은 `select!` 하나이고 배차는 `off_worker`(`block_in_place`) 안에서 어댑터의 응답을 기다린다 → 그동안 `estop_rx` · `Command::Interrupt` · 상태 폴링이 깨어나지 못한다(최대 10 s × 쌓인 배차 수). 포트의 `dispatch` · `interrupt` 가 `&mut self` 라 액터 안에서 둘을 동시에 돌릴 수 없다.

## 2. 설계

| 조각 | 내용 | 계약 |
|---|---|---|
| **S1** 관제 안 | ① 틱은 이번 틱의 배차를 모두 보낸 뒤 응답을 **함께** 기다린다(한 마감 · `ack_timeout_ms`) ② 액터에 들어가 아직 답이 없는 과제는 다시 보내지 않는다(진행 중 표식 · 답이 오거나 액터가 실패를 알리면 풀림) ③ 마감 뒤에 온 답은 버리지 않고 코어에 넘긴다(늦은 수락 = 확정 · 늦은 거절 = 거절) | 없음 |
| **S2** 포트 | 배차를 「보내기」와 「응답 받기」로 나눈다 — `FleetInterfacePort::dispatch` 가 응답을 기다리지 않고 응답 수신 손잡이를 돌려주고, 액터는 그 손잡이를 `select!` 의 한 갈래로 기다린다. 비상정지 · 인터럽트는 배차 응답과 무관하게 바로 처리된다. 어댑터 셋(conduit gRPC · conduit MQTT · VDA5050) 모두 | **포트 계약 변경 → ADR-015 개정(Fast Path 는 배차 응답 뒤에 줄 서지 않는다) · Master 확인** |
| **S3** 시험 · 드릴 | 단위: 응답이 2 s 늦는 어댑터 다섯 → 한 틱 < 120 ms · 그 로봇에 비상정지가 100 ms 안에 닿음 · 중복 배차 0 · 늦은 수락 확정. 실제 스택: MQTT 로봇 하나의 배차 응답을 막은 채 전체 비상정지 | 없음 |

- 대안(기각 쪽): 포트를 `&self` 로 바꾸고 어댑터가 안에서 잠금 — 어댑터 셋이 모두 내부 동기화를 새로 가져야 하고, 배차가 잠금을 쥔 동안 인터럽트가 같은 잠금에 걸리면 같은 기아가 남는다.
- 순서: S1(관제 안에서 끝남 · 틱 지연 · 중복 배차를 먼저 없앤다) → S2(Master 확인 뒤) → S3.

## 3. 진행

- #344: 리뷰 확인 · 설계(이 문서).
- **#346: S1 Done `68bd0f1b`** — 틱이 이번 틱의 배차를 모두 액터에 넘긴 뒤 응답을 한 마감(`ack_timeout_ms`)으로 함께 기다린다 · 마감까지 답이 없는 과제는 `awaited`(과제별)로 틱을 넘어 기다리고 **어느 로봇에게도 다시 보내지 않는다**(늦은 수락이 한 과제에 두 로봇을 남기지 않게) · 다음 틱 머리에 늦은 답을 코어에 넘김(수락 = 확정 · 거절 = 거절 페이싱 · 그 틱에 다시 제시된 같은 과제는 보내지 않음) · 상한 `ANSWER_WAIT_LIMIT` 15 s(어댑터의 가장 긴 대기 = conduit MQTT 10 s 보다 길게 · 넘으면 경고 뒤 다시 제시 = 포트에 갇힌 액터만 닿음). 답을 기다리는 사이 주문이 취소되면 늦은 수락은 코어가 묶지 않고, 로봇이 그 과제를 보고하면 기존 「관제가 갖지 않은 과제」 알람이 사람에게 간다(무언정지 아님). 시험 = `slow_answers_cost_a_tick_one_wait`(2 s 늦는 로봇 다섯 · 틱 < 120 ms · 옛 코드 309 ms) · `a_dispatch_is_sent_once_and_its_late_acceptance_holds`(400 ms · 1.2 s 동안 배차 한 번 · 늦은 수락 확정 한 번 · 옛 코드 실패 확인). 관제 `--all-features` + DB 948 통과 · clippy. **남은 것 = 비상정지 기아**(액터가 배차 응답을 기다리는 동안 `estop_rx` 를 못 받음) = S2.
- **#346: S2 Done `699fabc1`**(Master 「권고대로」) — 포트 `send_dispatch` · `DispatchReceipt`(이미 온 답 / 답이 올 자리 + 마감 · 기본 구현 = `dispatch` 를 부른 답이라 즉시 답하는 어댑터는 그대로) · conduit MQTT · 내장 브로커 = 과제 id 별 답 자리(`DispatchAcks` · 동시에 기다리는 배차가 서로의 답을 집어 가지 않음 · 시험 `dispatches_awaited_at_once_each_take_their_own_ack`) · gRPC = RPC 를 어댑터 런타임에 띄움 · 액터 = 보낸 뒤 폴링 · 비상정지(Fast Path)를 계속 받고 답은 5 ms 간격으로 거둠 · **다른 명령은 답 뒤에서 순서를 지킴**(교통 일시정지가 자기가 멈출 배차를 앞지르지 않게 — 설계 때 짚은 순서 문제 · ADR 에 적음). 시험 `an_emergency_stop_does_not_wait_on_a_dispatch_answer`(옛 액터 = 1.94 s) · `a_dispatch_sent_ahead_is_confirmed_when_its_answer_comes`.
- **#346: S3 Done** — 단위 넷(위) · 실제 MQTT `8642e0ab`(시험 로봇 `answering_dispatches_after` · 답이 5 s 늦는 로봇에 다른 로봇의 비상정지가 곧바로 닿음 · 옛 액터로 되돌리면 10.7 s 로 실패 확인) · 실제 스택 드릴 재실행 PASS(배차가 MQTT 로 끝까지 · 59 · 64 · 69 s). 실제 스택에서 로봇의 답을 늦추는 드릴은 하지 않음 — `robot-serve` 에 그 손잡이가 없고, 바뀐 것은 관제 쪽 어댑터 · 액터뿐이라 실제 MQTT 통합 시험이 같은 경로를 덮는다. 검증 = 관제 `--all-features` + DB 950 · 포트 + conduit 116 · 로봇 서버 295 · `cargo check --workspace --all-features --all-targets` · clippy.
