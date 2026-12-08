# TASK-260 — 관제 코어 규칙 한 벌로 (TASK-244 S3 조사 A 의 고침 · 동작이 바뀜)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#543)** — S1 Done `4ece4f04`(A1 경로 번호는 그 경로의 태스크일 때만 · A6 PIO · 문 통과는 부팅 신고로) · 리뷰 2026-12-09 002 로 범위 다시 씀 · **S2 Done `43362f3a`**(R1 복원 때 경로 없는 주행 = 다시 보냄) · 다음 = S3(R2 먼저) → S4 |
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
- **S2 안전 후속 (리뷰 2026-12-09 002 R1)** — 복원 때 원장에 경로가 없어 새로 짠 경로는 로봇이 받은 경로가 아니다: 같은 작업 ID 라도 경로 번호 · `released_until` 을 믿지 않는다(경로 출처를 `RouteHead` 에 남김) · 허가를 되살리지 않고 세운 뒤 새 경로로 다시 보냄. 함께 = 혼잡 읽기 「번호 없음 ↔ 다른 작업 번호」 시험 · 문 계약은 있고 장착이 없는 로봇의 문뿐인 길 시험 · `on_link_m` 주석 정정(A12).
- **S3 오더 기록과 보류** — R2(A3 · 보류 임무의 일반 취소 · 월드 교체가 보류를 고아로 만듦) → R6(A9 · 실패 원인 표 누수 · 부속 표 정리 한 길) → R8(A2 · 비배달 정산의 종결 사건) → R9(A8 · 업데이트 착수 사건).
- **S4 충전** — R3(A4 · 급상승 알람 해제) · R4(A5 · 충전기 0 대 알람 · 재시도 기한과 호출 복귀) · R5(A7 · 트립 뒤 늦은 보고) · R7(새 · 오래된 SoC 기준값을 창 안 상승으로 판정).
- **뺌** — A11(결함 아님 · 리뷰 동의) · A10(조건부 · 오버라이드 계약 확인 뒤) · A12(주석만 S2).
- 판정 근거 = 리뷰 2026-12-09 002(REQ-177 · A1 – A12 모두 분리 전 `092621d3` 부터 · 분리가 만든 결함 0).

## 3. 확인

- 조각마다 빨간 시험이 고친 뒤 초록 · 관제 스위트 · clippy 둘.
- 끝 = WSL 전체 게이트 · Windows 서버 게이트 · 틱 상한 · Sage 리뷰.

## 4. 기록

- **S1 Done (#543)** — 빨간 시험 다섯(고치기 전 다섯 모두 의도한 단언에서 실패 확인).
  - A1 = 한 규칙 `said_next_for(input, task)` · `FleetCore::said_next` (`traffic.rs`) — 쓰는 곳 = `route_progress` · `route_now`(speed_cap) · `nodes_held_ahead` · `node_holds` 못 들은 로봇 길 · `hold_shadowed` · `read_the_way`. 믿지 못할 때 = 경로 처음부터 잡음(점유 · 비켜설 자리) · 그림자 대기는 기록하지 않음 · 혼잡 읽기는 경로 전체를 셈(경로는 있는데 번호를 말하지 않는 로봇도 같음 · 전에는 세지 않았다). 시험 = `a_robot_reporting_another_task_holds_its_way_from_the_start` · `a_robot_reporting_another_task_is_bound_for_its_whole_route` · `a_shadow_wait_reads_the_next_link_only_for_the_routes_own_task`(새 `shadow/tests.rs`). 혼잡 시험 둘은 경로를 `take_route` 로 받는 모양으로 고침.
  - A6 = `pio_missing` → `usable_capabilities` · `Reach::of` 문 통과 PIO = 명단 ∧ 부팅 신고. 시험 = `a_bound_robot_that_did_not_announce_the_ports_pio_module_is_not_sent_the_pick` · 문 시험 `a_robot_passes_doors_from_the_contract_that_reads_them` 에 「명단에만 있음」 단언. 옛 동작을 전제한 문 시험 다섯(명단 PIO + 빈 신고로 문을 지남)은 PIO 를 신고하게 고침.
  - 확인 = 관제 스위트 1,458/0(`gates.py --only test-fleet` · DB 필수) · fmt · clippy 둘(관제 · `-D warnings`) · 시험대 결정 바이트(`traffic_bench` · `wait_bench`) 스위트 안 통과.
- **S2 Done (#543 · `43362f3a`)** — 리뷰 002 R1. 빨간 시험 = `a_drive_restored_with_no_route_recorded_goes_out_again`(고치기 전 = 새로 짠 경로를 저장함).
  - 판단: 원장에 경로가 없는 복원 주행은 「선 곳에서 다시 짠 경로」를 로봇 경로로 삼지 않는다 — 로봇은 받은 적 없는 경로라 번호 · 허가가 어긋난다(예: A B C D G 의 번호 3 을 C D G 에 읽음). 기존 장치에 잇는다: **임무 작업** = 경로를 찾을 수 있게 되면 취소 → 응답(`reroute_answer` · `reroute_cancels` 빈 집합) → 같은 로봇에 새 경로로 재배차 · 응답 때 `clear_route` 가 관제의 멈춤을 풀고 Resume · **관제 자체 이동** = 경로 없이 두면 `watch_lost_moves` 가 한 틱 뒤 새 ID 로 다시 보냄(그 감시가 보는 로봇만 · 판정 = 새 `sends_routeless_move_again` 한 곳) · 복귀 이동은 취소 응답을 다른 길로 받으므로 취소 방식에 넣지 않음. **그대로 = 경로를 새로 짬**: 주행 끝 노드에 서 있는 로봇(포트 작업 중일 수 있음 · 취소하지 않음) · 번호 · 허가를 말하지 않는 옛 계약 로봇.
  - 함께: 혼잡 읽기는 번호를 믿지 못하면 「선 노드부터」(서 있는 노드 · 뒤 노드를 세지 않음 · S1 의 「경로 전체」를 좁힘) · 문 계약은 있고 PIO 장착이 없는 로봇의 문뿐인 길 = 배차 0 + `ROUTE_UNAVAILABLE` 알람 시험(S1 고침이 이미 만족 · 보강) · `on_link_m` 주석 정정(A12).
  - 옛 설계를 전제한 시험 다섯 고침: `a_release_taken_back_never_reaches_past_the_route` → `a_restart_takes_back_the_route_the_robot_drives`(경로가 남은 경우) · 자체 이동 시험 → `a_move_driven_with_no_route_held_is_sent_again` · 길 잃은 로봇 풀림 시험 = 취소 → 응답 → Resume 한 번 · Resume 재전송 시험 둘 = 경로가 남은 장면으로(Resume 전달을 보는 시험).
  - 확인 = 관제 스위트 1,461/0(`gates.py --only test-fleet`) · clippy 둘 · fmt.
