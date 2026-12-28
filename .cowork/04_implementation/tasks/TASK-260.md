# TASK-260 — 관제 코어 규칙 한 벌로 (TASK-244 S3 조사 A 의 고침 · 동작이 바뀜)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#545)** — S1 – S7(관제 코어 규칙 한 벌 · 보류 · 부속 표 · 복원 주행 = 곧바로 일시정지 · 충전 · 리뷰 002 – 005 처리) · 끝 게이트 초록 · 남은 리뷰 005 R2 · R4 · R5 · R6 과 근본 해결(로봇이 남은 허가 노드를 보고) = **TASK-261**(Master #545) |
| Milestone | MS-005 Fleet |
| Intent | INT-004 |
| 담당 | Forge + Sage |
| 근거 | Master #543 「응 그렇게 진행해」(TASK-244 §6.7 A 를 새 Task 로 · 묶음 순서 = 안전 → 오더 기록과 보류 → 충전 알람) |
| 연결 | TASK-244 §6.7(조사 원문 · A1 – A12 · B · C · D) · ADR-088(장착 능력 신고) · 도메인 원칙(안전 · 오더 유실 금지 · 무언정지 금지) |

## 1. 왜

TASK-244 로 관제 코어를 단위 파일로 나누고 나니, 같은 규칙을 여러 벌 들고 있다가 한쪽이 이미 다르게 움직이는 자리가 보였다(§6.7 A). 고치면 동작이 바뀌므로 동작 불변인 TASK-244 범위 밖이다.

## 2. 조각 (각 조각 = 빨간 시험 → 한 규칙 한 함수로 → 나머지 호출자 · B · C · D 정리는 그 조각이 닿는 파일에서 함께)

- **S1 안전 (A1 · A6)**
  - A1 — 로봇이 보고한 `route_next` 는 그 보고가 이 경로의 태스크일 때만 믿는다. 지키는 곳 = `route_progress` · `field_ahead` · `route_now`. 안 지키는 곳 = `nodes_held_ahead`(비켜설 자리 고르기) · `hold_shadowed`(그림자 대기) · `read_the_way`(혼잡 읽기) · 같은 증상 넷째 = `node_holds`(교통 점유) 의 못 들은 로봇 길(`UnheardWay` 는 태스크를 들고 있는데 보지 않음).
  - A6 — PIO · 문 통과 판정이 부팅 신고(ADR-088)를 보지 않고 명단을 본다. `pio_missing`(배차) · 같은 증상 둘째 = `Reach::of` 의 `door_pios`(문 지나가기). 주문 접수(`admit`)는 일부러 명단을 본다 — 부팅 중 잠깐 신고가 비었다고 주문을 거절하면 오더 유실이다. 배정이 쓸 수 있는 능력으로 다시 거른다.
- **S2 안전 후속 (리뷰 2026-12-09 002 R1)** — 복원 때 원장에 경로가 없어 새로 짠 경로는 로봇이 받은 경로가 아니다: 같은 작업 ID 라도 경로 번호 · `released_until` 을 믿지 않는다 · 허가를 되살리지 않고 취소한 뒤 새 경로로 다시 보냄(계약 4 이상 로봇만 · 경로 출처 칸은 만들지 않았다 → 리뷰 003 R3 · S4). 함께 = 혼잡 읽기 「번호 없음 ↔ 다른 작업 번호」 시험 · 문 계약은 있고 장착이 없는 로봇의 문뿐인 길 시험 · `on_link_m` 주석 정정(A12).
- **S3 오더 기록과 보류** — R2(A3 · 보류 임무의 일반 취소 · 월드 교체가 보류를 고아로 만듦) → R6(A9 · 실패 원인 표 누수 · 부속 표 정리 한 길) → R8(A2 · 비배달 정산의 종결 사건) → R9(A8 · 업데이트 착수 사건).
- **S4 복원 주행 후속 (리뷰 2026-12-09 003 · REQ-178)** — 안전이라 충전보다 먼저(#545). R1 경로 없는 복원 주행이 취소를 기다리는 동안 옛 허가 구간을 지키지 않음 · R2 그 취소가 링크 위에서 나감(ADR-106 D3 = 허가 끝 노드에 세운 뒤 취소) · R3 계약 4 미만 로봇은 관제가 새로 짠 경로에 옛 `route_next` 가 대입됨(번호는 계약과 무관하게 실림 → 경로 출처를 `RouteHead` 에 남겨 「로봇이 받은 경로」일 때만 번호를 믿는다) · R4 자체 복귀 이동을 옛 작업이 살아 있는 틱에 다시 보내 `BUSY` 거절로 끝냄 · R5 신고보다 상태 프레임이 먼저 온 재접속 로봇에 명단만으로 포트 PIO 작업을 보냄 · R6 움직이는 로봇이 선 노드가 혼잡 비용에서 빠짐.
- **S5 충전** — R3(A4 · 급상승 알람 해제) · R4(A5 · 충전기 0 대 알람 · 재시도 기한과 호출 복귀) · R5(A7 · 트립 뒤 늦은 보고) · R7(새 · 오래된 SoC 기준값을 창 안 상승으로 판정).
- **S6 리뷰 004 고침 (REQ-179)** — R1 – R3 경로 없는 복원 주행 = 곧바로 일시정지 · 다시 출발할 수 있을 때 취소 · 정체 알람 `restored`(ADR-051 Am.6 개정) · R4 다시 짠 자체 이동 경로를 영속하지 않음 · R5 멈춘 다시 운반의 목적지 되돌림 · R6 보류 임무의 취소 구간도 월드 교체가 봄 · R7 신고 유예 뒤 알람 · R8 충전기 완료 전 마지막 SoC 감시.
- **S7 리뷰 005 중 S6 이 만든 결함** — R1 첫 인계가 일시정지를 덮어씀 · R3 회전 중 일시정지 · R7 상태 프레임의 충전기 완료. 남은 R2 · R4 · R5 · R6 = TASK-261.
- **뺌** — A11(결함 아님 · 리뷰 동의) · A10(조건부 · 오버라이드 계약 확인 뒤) · A12(주석만 S2).
- 판정 근거 = 리뷰 2026-12-09 002(REQ-177 · A1 – A12 모두 분리 전 `1701a44d` 부터 · 분리가 만든 결함 0).

## 3. 확인

- 조각마다 빨간 시험이 고친 뒤 초록 · 관제 스위트 · clippy 둘.
- 끝 = WSL 전체 게이트 · Windows 서버 게이트 · 틱 상한 · Sage 리뷰.

## 4. 기록

- **S1 Done (#543)** — 빨간 시험 다섯(고치기 전 다섯 모두 의도한 단언에서 실패 확인).
  - A1 = 한 규칙 `said_next_for(input, task)` · `FleetCore::said_next` (`traffic.rs`) — 쓰는 곳 = `route_progress` · `route_now`(speed_cap) · `nodes_held_ahead` · `node_holds` 못 들은 로봇 길 · `hold_shadowed` · `read_the_way`. 믿지 못할 때 = 경로 처음부터 잡음(점유 · 비켜설 자리) · 그림자 대기는 기록하지 않음 · 혼잡 읽기는 경로 전체를 셈(경로는 있는데 번호를 말하지 않는 로봇도 같음 · 전에는 세지 않았다). 시험 = `a_robot_reporting_another_task_holds_its_way_from_the_start` · `a_robot_reporting_another_task_is_bound_for_its_whole_route` · `a_shadow_wait_reads_the_next_link_only_for_the_routes_own_task`(새 `shadow/tests.rs`). 혼잡 시험 둘은 경로를 `take_route` 로 받는 모양으로 고침.
  - A6 = `pio_missing` → `usable_capabilities` · `Reach::of` 문 통과 PIO = 명단 ∧ 부팅 신고. 시험 = `a_bound_robot_that_did_not_announce_the_ports_pio_module_is_not_sent_the_pick` · 문 시험 `a_robot_passes_doors_from_the_contract_that_reads_them` 에 「명단에만 있음」 단언. 옛 동작을 전제한 문 시험 다섯(명단 PIO + 빈 신고로 문을 지남)은 PIO 를 신고하게 고침.
  - 확인 = 관제 스위트 1,458/0(`gates.py --only test-fleet` · DB 필수) · fmt · clippy 둘(관제 · `-D warnings`) · 시험대 결정 바이트(`traffic_bench` · `wait_bench`) 스위트 안 통과.
- **S2 Done (#543 · `01ded01a`)** — 리뷰 002 R1. 빨간 시험 = `a_drive_restored_with_no_route_recorded_goes_out_again`(고치기 전 = 새로 짠 경로를 저장함).
  - 판단: 원장에 경로가 없는 복원 주행은 「선 곳에서 다시 짠 경로」를 로봇 경로로 삼지 않는다 — 로봇은 받은 적 없는 경로라 번호 · 허가가 어긋난다(예: A B C D G 의 번호 3 을 C D G 에 읽음). 기존 장치에 잇는다: **임무 작업** = 경로를 찾을 수 있게 되면 취소 → 응답(`reroute_answer` · `reroute_cancels` 빈 집합) → 같은 로봇에 새 경로로 재배차 · 응답 때 `clear_route` 가 관제의 멈춤을 풀고 Resume · **관제 자체 이동** = 경로 없이 두면 `watch_lost_moves` 가 한 틱 뒤 새 ID 로 다시 보냄(그 감시가 보는 로봇만 · 판정 = 새 `sends_routeless_move_again` 한 곳) · 복귀 이동은 취소 응답을 다른 길로 받으므로 취소 방식에 넣지 않음. **그대로 = 경로를 새로 짬**: 주행 끝 노드에 서 있는 로봇(포트 작업 중일 수 있음 · 취소하지 않음) · 번호 · 허가를 말하지 않는 옛 계약 로봇.
  - 함께: 혼잡 읽기는 번호를 믿지 못하면 「선 노드부터」(서 있는 노드 · 뒤 노드를 세지 않음 · S1 의 「경로 전체」를 좁힘) · 문 계약은 있고 PIO 장착이 없는 로봇의 문뿐인 길 = 배차 0 + `ROUTE_UNAVAILABLE` 알람 시험(S1 고침이 이미 만족 · 보강) · `on_link_m` 주석 정정(A12).
  - 옛 설계를 전제한 시험 다섯 고침: `a_release_taken_back_never_reaches_past_the_route` → `a_restart_takes_back_the_route_the_robot_drives`(경로가 남은 경우) · 자체 이동 시험 → `a_move_driven_with_no_route_held_is_sent_again` · 길 잃은 로봇 풀림 시험 = 취소 → 응답 → Resume 한 번 · Resume 재전송 시험 둘 = 경로가 남은 장면으로(Resume 전달을 보는 시험).
  - 확인 = 관제 스위트 1,461/0(`gates.py --only test-fleet`) · clippy 둘 · fmt.
- **S3 Done (#545 · `f0ab062d`)** — 리뷰 002 R2 · R6 · R8 · R9. 빨간 시험 아홉(고치기 전 모두 의도한 단언에서 실패 확인).
  - R2 = 한 규칙 「보류된 임무는 정산 · 상위 철회로만 끝난다」를 `stop_mission` 한 곳에서 강제(`FleetDomainError::MissionHeld`) — 직접 취소는 거절 · 다시 운반 중인 임무의 취소 = 보류로 되돌림(`try_hold` · 원래 결과 유지) · 월드 교체가 목적지를 지운 보류 = 교체는 진행하고 보류는 남김 · 결과를 「취소」로 바꿔 재개만 막음(`can_resume` 거짓 · 정산 = 주문 취소로 끝남). 짐 위치를 단정해 로봇을 풀지 않는다. 시험 = `a_held_mission_is_not_cancelled_past_its_hold` · `a_cancelled_redirect_is_held_again` · `a_held_mission_whose_target_the_new_world_lacks_waits_for_a_person`.
  - R6 = 실패 원인은 「그 작업이 지금 실패를 받을 수 있을 때만」(handshake 와 같은 조건 · 끝난 작업 · 관제 자체 이동의 늦은 실패는 기록 안 함) · 작업별 부속 표(실패 원인 · 시작 전 실패 · 문 우회 · 재경로 · 취소 표 · 비켜 주기) 정리 = `forget_task_notes` 한 함수 — 실패 경로 · 메모리에서 걷을 때(`retire_finished` · 취소 · 미복원 정산 · 정산 모두 여기를 지남) · 보류 재개(같은 작업 ID 로 다시 도니 옛 우회를 들고 가지 않음). 시험 = `a_late_failure_of_settled_work_notes_no_cause` · `a_resumed_mission_keeps_off_no_link_its_earlier_run_did` · `a_cancelled_mission_leaves_nothing_noted_against_its_tasks`.
  - R8 = 철회 · 기한 초과 보류를 정산하면 `OrderCancelled` · `OrderFailed`(「deadline exceeded」)를 보류 없는 주문과 같게 남김 · 기한 알람은 보류 동안 이미 서 있어 새 알람 없음. 시험 = `a_withdrawn_held_order_settled_ends_on_the_timeline` · `an_overdue_held_order_settled_elsewhere_ends_on_the_timeline`(기한 보류 fixture 를 `held_over_its_deadline` 로 뺌).
  - R9 = 업데이트 보류를 여기서 시작시켰으면 `TaskStarted` 를 완료 앞에 남김 · 이미 착수 보고가 있으면 다시 안 남김. 시험 = `an_install_before_the_holds_start_notes_the_start_once`.
  - 확인 = 관제 스위트 1,470/0(`gates.py --only test-fleet` · DB 필수 · 첫 실행의 91 실패 = Docker 엔진이 꺼져 DB 연결 시간 초과 · 다시 켠 뒤 재실행) · fmt · clippy 둘(관제 · `-D warnings`).
- **S4 Done (#545 · `f14929b8`)** — 리뷰 003 R1 – R6 · 설계 = ADR-051 Am.6(AI 판단). 빨간 시험 = 새 둘 + 고친 셋(R2 · R4 · R5 · R6 은 기존 시험에 장면을 더함 · 고치기 전 모두 의도한 단언에서 실패 확인).
  - R3 = `RouteHead::heard`(로봇이 받은 경로인가) · 복원 때 다시 짠 경로 = `take_unheard_route` → `said_next` · `route_progress` · `field_ahead` · `recover_releases` 가 번호 · 허가를 읽지 않음. 시험 = `a_route_planned_anew_on_restore_does_not_take_the_robots_old_index`.
  - R1 = 경로 없이 허가로 달리는 로봇(관제가 살아 있다고 보는 작업 · 관제 자체 이동)은 남은 허가 수만큼 닿을 수 있는 노드 · 링크를 모두 잡음(`NodeHolds::take_reach`). 끝난 작업을 보고하는 로봇은 `unheard_way` 규칙 그대로(처음 넓게 걸었다가 기존 시험 둘이 깨져 좁힘). 시험 = `a_drive_restored_with_no_route_recorded_holds_what_its_release_may_reach`.
  - R2 = 복원 취소는 로봇이 선 뒤에만(`stands_still`) · S2 시험을 「움직이는 동안 취소 없음 → 선 뒤 한 번」으로 고침.
  - R4 = 경로 없는 자체 이동은 선 뒤에 「잃음」 · 대기 · 주차 · 복귀 이동은 로봇이 다른 작업을 보고하는 동안 보내지 않음(`free_for_own_move` · 세 발신기 공통). S2 시험 `a_move_driven_with_no_route_held_is_sent_again` 을 그 순서로 고침.
  - R5 = `Readiness::unannounced`(부팅 ID 는 있고 이번 부팅 신고 전) → 장착 능력 전부 뺌 · 포트 PIO 작업은 알람 없이 다음 틱에. 시험 = 기존 PIO 시험에 「신고 전 첫 틱」.
  - R6 = 혼잡 비용의 「선 노드 한 번만」은 실제로 선 로봇에만. 시험 = 기존 혼잡 시험에 움직이는 장면.
  - 확인 = 관제 스위트 1,472/0 · fmt · clippy 둘.
- **S5 Done (#545 · `1319527e`)** — 리뷰 002 R3 · R4 · R5 · R7. 빨간 시험 여섯(새 다섯 + 고친 하나 · 고치기 전 모두 의도한 단언에서 실패 확인).
  - R3 = 급상승 알람은 ADR-085 원문대로 「다음 정상 충전」이 끝나야 내림 — 충전 주기에 `jumped`(이번 충전에서 급상승을 읽음) · 정상 끝(목표 도달 · 장치 완료) = `charged_in_full` 한 곳에서만 내림 · 일 때문에 일찍 풀어 준 충전은 내리지 않음. 기존 시험 `a_soc_jump_while_charging_stands_an_alarm_until_the_next_full_charge` 를 그 뜻으로 고침(전에는 급상승을 잡은 바로 그 충전이 목표에 닿으면 내렸다) · 새 = `a_jump_that_reaches_the_target_still_stands_its_alarm`. 재시작 복원은 `jumped` 를 거짓으로 둠(정보 등급 알람 · 한 주기 일찍 내려갈 수 있음 · 수용).
  - R7 = 급상승 판정은 창(60 s)을 먼저 봄 — 창보다 오래된 기준은 재설정. 시험 = `a_reading_older_than_the_window_is_no_base_for_a_jump`(61 s 아님 · 59 s 급상승).
  - R4 = 충전기 0 대면 갈래 `no_charger`(콘솔 문구 세 언어 · `alarmText.test.ts`) · 재시도 대기 판정 `waits_out_a_charge` 한 곳 = 충전 시작 · 대기 이동 중 충전 호출 둘 다. 시험 = `a_robot_needing_charge_where_there_is_no_charger_says_so` · `a_robot_waiting_out_a_failed_charge_is_not_called_back_to_charge`.
  - R5 = 충전 주기를 끝내는 여섯 자리를 `end_charge_cycle` 한 길로(트립 · 경로 없음 두 곳이 끝난 작업 기록을 빠뜨렸다). 시험 = `a_charge_let_go_for_a_trip_takes_its_robots_late_reports_as_ended`.
  - 확인 = 관제 스위트 1,477/0 · fmt · clippy 둘 · tsc · vitest(`alarmText` · 로캘 49/0) · eslint.
- **S6 Done (#545 · `b98a6b86`)** — 리뷰 004 R1 – R8(REQ-179 · 처리 절 = 리뷰 004). 빨간 시험 일곱(새 넷 + 기존 셋에 장면) — 구현을 먼저 넣은 뒤 구현 파일만 치운 상태로 돌려 일곱 모두 실패를 확인했다.
  - R1 – R3 = 경로 없는 복원 주행의 설계를 바꿈(ADR-051 Am.6 개정): 임무 작업은 곧바로 일시정지 · 취소 조건 = `may_turn_here`(서 있고, 허가 끝이거나 다시 출발할 수 있고 회전 중 아님) · 판정 = `drives_unheld_release` 한 곳(점유 · 정체 감시) · 정체 감시에 들어가 한계를 넘으면 `robot_drive_stalled` 갈래 `restored`(콘솔 문구 세 언어). 관제 자체 이동은 일시정지하지 않음(잃은 이동을 바꿀 때 `clear_route` 가 멈춤을 풀어 옛 이동이 다시 달릴 수 있음) — 몇 ms 경우라 구역 · 통로 공백은 기록으로 남김. 시험 = `a_drive_restored_with_no_route_recorded_goes_out_again`(일시정지 단언 추가) · `a_drive_restored_with_no_route_recorded_that_does_not_settle_stands_the_stall_alarm`. 처음엔 새 갈래를 정체 알람의 맨 앞에 두어 기존 시험 셋이 깨짐 → 다른 사유가 없을 때만으로 옮김.
  - R4 = `own_moves` 가 `heard` 거짓 경로를 영속하지 않음. 시험 = `a_route_planned_anew_for_an_own_move_is_not_kept_for_the_next_restart`.
  - R5 = `try_hold` 가 다시 운반의 마지막 구간을 `Redirect.original` 로 되돌림. 시험 = `a_cancelled_redirect_is_held_again` 에 목적지 단언.
  - R6 = 월드 교체 목적지 확인이 보류 임무는 `Completed` 아닌 작업 전부를 봄. 시험 = `a_held_mission_whose_cancelled_leg_the_new_world_lacks_is_not_resumed`.
  - R7 = `ANNOUNCE_GRACE_MS`(10 s) 뒤 `ROBOT_PIO_MISSING`(`unannounced_since` · `announcing_soon`). 시험 = PIO 시험에 유예 뒤 알람.
  - R8 = 충전기 완료 사건 전에 같은 프레임 SoC 를 감시. 시험 = `a_jump_read_with_the_chargers_done_stands_its_alarm`.
  - 확인 = 관제 스위트 1,481/0 · fmt · tsc · vitest(`alarmText` · 로캘) · clippy 둘(시험 전용 재내보내기 지적 → 시험이 직접 가져오게 고친 뒤 통과 · lib 1,267/0).
- **끝 확인(§3)** — WSL 전체 게이트(`f1bced8b` · S5 시점) 초록: fmt · clippy 셋 · Solution 715 · agent 199 · 관제 1,477 · 워크스페이스 5,551 · tsc · eslint · vitest 912 · wasm clippy. Windows 서버 게이트(`f1bced8b`) 초록: clippy 둘 · Solution 715 · agent 195 · 관제 1,476 + `the_fleet_service_lists_the_counters_the_ledger_keeps` 1 실패(Docker 를 다시 켠 직후 DB 시계가 1.5 s 앞섬 · 혼자 재실행 통과 · 시계 차 재측정 수 ms) · `probe-system` 43. S6 뒤 게이트는 위 S6 확인.
- **S7 Done (#545 · `685a57d9`)** — 리뷰 005 중 S6 이 만든 결함 R1 · R3 와 작은 R7. 빨간 시험 셋(고치기 전 모두 의도한 단언에서 실패 확인).
  - R1 = 그 틱에 일시정지될 복원 주행이면 첫 인계(`InitRobot.paused`)도 멈춤으로 알림(`held_for_restore` 한 판정 · 인계와 복원이 함께 씀) · 이미 멈춰 선 로봇에 취소를 낼 때는 응답 전까지 멈춤 표식을 지킴(`call_off_restored`). 시험 = `the_handover_of_a_restored_drive_with_no_route_says_it_is_paused`.
  - R3 = 노드에서 제자리 회전 중이면 일시정지를 미룸(회전을 마치게 함). 시험 = `a_restored_drive_with_no_route_turning_on_a_node_is_let_finish_the_turn`.
  - R7 = 상태 프레임의 완료 목록으로 온 충전기 완료도 같은 프레임 SoC 를 먼저 봄(`watch_before_charge_done` · S6 R8 과 한 함수). 시험 = `a_jump_read_with_the_chargers_done_in_the_frame_stands_its_alarm`.
  - 확인 = 관제 스위트 1,484/0 · fmt · clippy 둘(`restore_routes` 103 줄 → `call_off_restored` 로 뺀 뒤 통과 · lib 1,270/0).
- **닫음 (#545)** — Master 「새 Task 로 근본 해결 등재 후 TASK-260 종료」. 남은 리뷰 005 R2 · R4 · R5 · R6 = [TASK-261](TASK-261.md).
