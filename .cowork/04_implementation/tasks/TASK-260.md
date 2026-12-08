# TASK-260 — 관제 코어 규칙 한 벌로 (TASK-244 S3 조사 A 의 고침 · 동작이 바뀜)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#543)** — **S1 Done**(A1 · A6 · §4) · 다음 = S2 |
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
- **S2 오더 기록과 보류 정리 (A2 · A3 · A9)** — 공통 임무 끝내기 · 취소 루프 하나로.
- **S3 충전 알람 · 판정 (A4 · A5 · A7)** — 충전 필요 판정 한 곳으로.
- **남는 것** = A8 · A10 · A11 · A12(작음 · 의도 확인) — S1 – S3 이 닿는 파일에서 함께 보거나 뒤에.

## 3. 확인

- 조각마다 빨간 시험이 고친 뒤 초록 · 관제 스위트 · clippy 둘.
- 끝 = WSL 전체 게이트 · Windows 서버 게이트 · 틱 상한 · Sage 리뷰.

## 4. 기록

- **S1 Done (#543)** — 빨간 시험 다섯(고치기 전 다섯 모두 의도한 단언에서 실패 확인).
  - A1 = 한 규칙 `said_next_for(input, task)` · `FleetCore::said_next` (`traffic.rs`) — 쓰는 곳 = `route_progress` · `route_now`(speed_cap) · `nodes_held_ahead` · `node_holds` 못 들은 로봇 길 · `hold_shadowed` · `read_the_way`. 믿지 못할 때 = 경로 처음부터 잡음(점유 · 비켜설 자리) · 그림자 대기는 기록하지 않음 · 혼잡 읽기는 경로 전체를 셈(경로는 있는데 번호를 말하지 않는 로봇도 같음 · 전에는 세지 않았다). 시험 = `a_robot_reporting_another_task_holds_its_way_from_the_start` · `a_robot_reporting_another_task_is_bound_for_its_whole_route` · `a_shadow_wait_reads_the_next_link_only_for_the_routes_own_task`(새 `shadow/tests.rs`). 혼잡 시험 둘은 경로를 `take_route` 로 받는 모양으로 고침.
  - A6 = `pio_missing` → `usable_capabilities` · `Reach::of` 문 통과 PIO = 명단 ∧ 부팅 신고. 시험 = `a_bound_robot_that_did_not_announce_the_ports_pio_module_is_not_sent_the_pick` · 문 시험 `a_robot_passes_doors_from_the_contract_that_reads_them` 에 「명단에만 있음」 단언. 옛 동작을 전제한 문 시험 다섯(명단 PIO + 빈 신고로 문을 지남)은 PIO 를 신고하게 고침.
  - 확인 = 관제 스위트 1,458/0(`gates.py --only test-fleet` · DB 필수) · fmt · clippy 둘(관제 · `-D warnings`) · 시험대 결정 바이트(`traffic_bench` · `wait_bench`) 스위트 안 통과.
