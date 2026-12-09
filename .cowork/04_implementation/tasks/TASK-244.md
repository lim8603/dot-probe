# TASK-244 — 관제 코어 파일 분리 (`fleet_core.rs` 를 책임 단위 모듈로 · 동작 불변)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#542)** — S0 배정표(§6) · S1 단위 24 파일(§6.6) · S2 시험 이동(시험 584 · 공용 도우미 `fleet_core/tests.rs` · `pub(super)` 17 좁힘) · S3 조사(§6.7 · A 12 = 고침 조각 · 새 Task 여부 = Master) · §5 = WSL 전체 · Windows 서버 게이트 초록 · release 틱 같은 범위 · Sage 리뷰 2026-12-09 001 지적 0 |
| Milestone | MS-005 Fleet |
| 담당 | Forge + Sage · 창 조율 = Pulse(그 창에는 `pulse/next` 를 비우고 멈춤) |
| 착수 시점 | **도래(#535 확인 · TASK-238 D4 Done `a93cbd2f`)** — 다음 파일 충돌 없는 Forge 창에 · **S0 전에 상태 보고 길 회귀 시험 먼저**(`review_2026-12-07_007` R4 · 상태 보고만으로 끝나는 일반 임무 · 과정 변경 · 현재 작업 완료 · 과거 완료 목록 반복이 사건 길과 같은 결과 · 재시작 장면은 `tests/ledger_restart.rs`) · 원래 조건: **TASK-238 D4 혼잡 가중의 판이 끝난 직후**(그 전에 하면 D4 비교 기준 200f 가 낡는다 · 분리는 파일 전체를 건드려 Pulse 변경과 충돌한다) |
| 연결 | TASK-238(D4 는 처음부터 `fleet_core/congestion.rs`) · TASK-190(주석 규칙 · 동작 불변 확인 도구) · 이월 B153(계측 정리) · **TASK-248(Cargo 피처 정리 · 같은 창에서 · #446)** |


> **#545 번호 다시 매김 — 끝난 조각까지(Master 「이미 지나간것도 고쳐놓고」)** — 옛 S3-1 = **S4** · 옛 S3-2 = **S5**. 커밋 메시지 · 세션 로그 · 리뷰 · 요청서는 옛 이름 그대로다(기록).

## 1. 지금 모양 (2026-11-13 `8ee3622f` 실측)

`servers/fleet/src/fleet_core.rs` = 35,427 줄.

| 몫 | 줄 | 비고 |
|---|---|---|
| 시험(`mod tests`) | 약 17,700 | 시험 470 개 · 파일의 절반 |
| `impl FleetCore` | 약 12,700 | 할당 · 배차 · 경로 계획 · 교통 · 대기 노드 · 충전 · 알람 · 월드 교체가 한 `impl` |
| `impl WorldContext` | 약 2,600 | 경로 · 닫힌 것 · 구역 · 문 · 출발 판정 |
| 그 밖(타입 · 상수 · 자유 함수) | 약 2,400 | |

- 본체 함수 534 개. 이미 나간 것 = `fleet_core/wait_rings.rs` · 시험대 둘(`traffic_bench.rs` 3,027 · `wait_bench.rs` 1,273).
- 같은 크레이트의 다음 큰 파일 = `serve.rs` 8,681 · `runtime.rs` 6,761(이 Task 범위 밖 · 필요하면 뒤 Task).

## 2. 치르는 비용 (근거 = #436)

- 사람 · AI 가 한 번에 읽지 못한다 — D4 재료 조사를 분석 에이전트에 맡겼다.
- 편집 앵커가 겹친다(스크립트 편집 · 문서 주석 밀림 위험) · 함수 줄 수 한도에 자주 닿는다.
- 메인과 Pulse 가 같은 파일을 고쳐 「누구 몫」 조율이 파일이 아니라 함수 단위다.

## 3. 범위

- **한다**: 동작을 바꾸지 않는 이동 — `impl FleetCore` · `impl WorldContext` 를 책임 단위 파일로 나누고(같은 타입의 `impl` 블록을 여러 파일에), 시험을 각 모듈 옆으로 옮긴다.
- **하지 않는다**: 로직 변경 · 이름 바꾸기 · 공개 API 변경 · 중복 · 죽은 코드 걷기(나눈 뒤 모듈마다 조사 = S3).
- 후보 단위(S0 에서 함수 목록으로 확정): 월드(`WorldContext` · 경로 · 닫힌 것) · 구역 · 문 / 교통(허가 구간 · 구역 차례 · 노드 대기 · 그림자 연결) / 할당 · 예상 / 배차 · 경로 계획 / 대기 노드 · 주차 / 충전 / 알람 · 정체 감시 / 월드 교체 · 인계 / 팬아웃 보기.

## 4. 조각

- **S0** ✅ #542(§6) — 함수 534 개를 단위에 배정한 표(함수 → 파일) · 단위 사이 호출 수(쪼갠 뒤 `pub(super)` 가 되는 것) · 시험 470 개의 배정. 산출물 = 이 문서의 표.
- **S1** ✅ #542(§6.6) — 기계적 이동(단위마다 커밋 하나) · 커밋마다 fmt · clippy 둘 · 관제 스위트.
- **S2** ✅ #542 — 시험 이동 · 공용 시험 도우미(`core_with_world` · `input` · `nav_mission_to` 등)의 자리.
- **S3** ✅ #542(§6.7 · 고침은 따로) — 모듈마다 중복 · 죽은 코드 · 재사용 조사 → 고칠 것은 따로 등재. 함께 볼 것(#508 · 리뷰 2026-11-27 004 R6): 태스크 진척의 두 길(상태 보고 길 `reconcile_mission_progress` · 사건 길 `apply_robot_event`)이 같은 규칙을 따로 들고 있다 — 어긋남 둘(004 R5 · 2026-11-28 001 R2)은 시험으로 묶었고, 상태 보고 길만으로 완주하는 장면 시험 세트와 한 규칙으로 합치는 일이 이 단계 몫이다.

## 5. 확인 (끝났다고 말할 조건)

- 이동 전후 **공개 항목 목록이 같다**(`cargo doc` 항목 또는 `pub` grep 대조) · 시험 수가 같다(#542 기준 = `fleet_core.rs` 584 + 하위 모듈 108(`traffic_bench` 58 · `speed_cap/tests` 22 · `wait_bench` 15 · `congestion` 7 · `wait_rings` 4 · `traffic_bench/speed` 2) = 692 + 그 뒤 더해진 것) · 관제 스위트 · WSL 전체 게이트 통과.
- 시험대 장면의 결정 바이트가 같다(`traffic_bench` · `wait_bench` 가 이미 대조한다).
- 틱 상한 시험 통과(인라인 경계가 바뀌어 느려지지 않았는지) · release 판 한 번의 틱 보고가 분리 전과 같은 범위.
- Pulse merge 대기 0 에서 시작하고, 끝난 뒤 `pulse/next` 를 develop 에 맞춘다.

## 6. S0 함수 배정표 (#542 · develop `092621d3` 실측)

### 6.1 지금 모양

`servers/fleet/src/fleet_core.rs` = 44,543 줄(#436 의 35,427 줄에서 +9,116).

| 몫 | 줄 | 내용 |
|---|---|---|
| 시험(`mod tests`) | 약 22,650 | 시험 584 개(18,872 줄) · 도우미 187 개(2,891 줄) · 시험용 타입 |
| `impl FleetCore` | 약 15,960 | 함수 504 개 · 15,452 줄 |
| `impl WorldContext` | 약 1,900 | 함수 85 개 · 1,820 줄 |
| 그 밖 | 약 4,000 | `FleetCore` 구조체 537 줄 · 타입 85 · 상수 116 · 자유 함수 30 · 다른 타입의 impl 22 블록 |

이미 나간 하위 모듈 = `congestion` · `restart_state` · `speed_cap`(시험 = `speed_cap/tests.rs`) · `wait_rings` · 시험대 둘. 이 관례(단위 파일마다 `impl FleetCore` 블록 · `use super::{…}` · 시험 = `<단위>/tests.rs` · 공용 시험 도우미 = `super::super::tests::…`)를 그대로 따른다.

### 6.2 배정 규칙

1. `FleetCore` 메서드는 단위 파일의 `impl FleetCore` 블록으로, `WorldContext` 메서드는 `impl WorldContext` 블록으로 옮긴다(같은 타입의 impl 을 여러 파일에 둔다).
2. 다른 단위가 부르는 메서드만 `pub(super)` 로 넓힌다. 단위 안에서만 부르는 것은 비공개로 둔다.
3. 공개(`pub`) 타입 83 개는 루트에 그대로 둔다 — 공개 경로가 바뀌지 않고 re-export 가 필요 없다.
4. 비공개 타입 · 상수: 한 단위만 쓰면(시험 포함) 그 단위로 옮기고(86 개 후보), 여러 단위가 쓰면 루트에 둔다(37 개). 여러 단위가 필드를 만지는 타입(`NodeHolds` · `DoorSpan` · `ChargeAssignment` 등)은 **정의를 루트에 두고 impl 만 단위로** 옮긴다 — 정의까지 옮기면 필드마다 가시성을 넓혀야 한다. §6.4 의 「타입과 impl」은 impl 이 가는 자리다.
   하위 모듈은 `use super::*;` 를 쓰지 않는다(pedantic `wildcard_imports` 가 시험 모듈 밖에서는 경고 = 게이트 실패) — `speed_cap.rs` 처럼 `use super::{…}` 로 이름을 적는다.
5. 넷 이상의 단위가 부르는 작은 도우미(6 줄 이하: `sim_time_ms` · `envelope` · `append` · `find_task` · `find_task_mut` · `mission_of_task` · `alarm_params`)는 루트에 둔다. 루트의 비공개 항목은 하위 모듈이 그대로 본다. 그보다 큰 것(`clear_route` = 8 단위 · `route_progress` · `emit_alarm_transition` 등)은 제 단위에 두고 `pub(super)` 로 연다.
6. 시험: 두 단위 이상의 시험이 쓰는 도우미(128 개 · 1,851 줄)는 `fleet_core/tests.rs` 에 둔다. `crate::fleet_core::tests` 경로가 그대로라 지금 쓰는 곳(`congestion` · `speed_cap/tests.rs` · `traffic_bench` · `wait_bench` · `runtime.rs` 의 `held_transport`)을 고치지 않는다. 한 단위의 시험만 쓰는 도우미는 그 단위의 시험 파일로 간다.
7. 시험의 단위 = 시험 본문이 부르는 본체 함수(많은 시험이 부르는 함수일수록 가중치를 낮추고 · 틱 진입점은 세지 않음) + 도우미가 부르는 것의 절반 + 시험 이름의 낱말. 점수 차이가 작은 121 개 중 92 개는 앞뒤 시험의 단위로 메웠다 → **S2 에서 눈으로 확인**한다. 아래 표의 시험 수는 이 자동 배정의 분포다.

### 6.3 단위표

| 단위 | 파일(`fleet_core/`) | 맡는 일 | 함수 | 본체 줄 | 시험 수 · 줄 | 밖에서 부름 |
|---|---|---|---|---|---|---|
| root | `fleet_core.rs` | `FleetCore` 구조체 · 공개 타입 · 여러 단위가 쓰는 상수 · 넷 이상 단위가 부르는 작은 도우미 | 14 | 61 | 0 · 0 | 8 |
| setup | `setup.rs` | 생성 · 설정 · 조회 | 27 | 358 | 0 · 0 | 1 |
| tick | `tick.rs` | 틱 시작 · 끝 · 시계 · 배속 · 사건 꺼내기 | 14 | 358 | 2 · 38 | 2 |
| lifecycle | `lifecycle.rs` | 복원 · 정지 · 서버 인계 · 월드 설치 · 예약 교체 | 44 | 811 | 72 · 2,034 | 12 |
| world | `world.rs` | `WorldContext` — 경로 · 비용 · 출발 판정 · 장소 · 도크 · 대기 노드 | 83 | 1,499 | 60 · 1,948 | 60 |
| doors | `doors.rs` | 문 구간 · 문 감시 알람 · 문 우회 | 12 | 352 | 5 · 153 | 7 |
| node_holds | `node_holds.rs` | 노드 잡기(`NodeHolds` · `Lanes` · `ZoneBox` · `ReleaseStep`) · 허가 구간 기하(`WorldContext`) | 44 | 1,052 | 27 · 1,224 | 15 |
| traffic | `traffic.rs` | 교통 판정 — 구역 차례 · 허가 구간 늘리기 · 재전송 · 경로 진행 | 36 | 1,248 | 49 · 1,896 | 13 |
| shadow | `shadow.rs` | 그림자 연결 — 배치 · 일시정지 · 마주 보기 | 10 | 316 | 0 · 0 | 7 |
| give_way | `give_way.rs` | 비켜 주기 · 앞의 쉬는 로봇 밀기 · 필드 정지 | 15 | 663 | 13 · 482 | 6 |
| stalls | `stalls.rs` | 정체 감시 — 대기 고리 · 주행 멈춤 알람 · 긴 대기 | 9 | 456 | 11 · 357 | 4 |
| parking | `parking.rs` | 대기 노드 · 주차 · 쉬는 로봇 뒤 | 23 | 866 | 17 · 586 | 12 |
| rejoin | `rejoin.rs` | 그래프 밖 · 고립 로봇의 복귀 | 12 | 447 | 8 · 215 | 4 |
| allocation | `allocation.rs` | 예상 · 할당 · 대기 중 호출 · 지정 로봇 | 17 | 628 | 3 · 93 | 10 |
| dispatch | `dispatch.rs` | 배차 · 경로 계획과 붙이기 · 배차 거절 | 28 | 1,107 | 35 · 997 | 13 |
| interrupts | `interrupts.rs` | 취소 · 철회 · 정지 · 자기 이동 · 과정 변경 · 되돌리기 · 경로 다시 잡기 | 30 | 916 | 24 · 744 | 21 |
| intake | `intake.rs` | 주문 접수 · 판정 · 거절 · 기한 만료 | 29 | 911 | 17 · 570 | 13 |
| sw_update | `sw_update.rs` | SW 갱신 주문 · 감시 | 13 | 511 | 9 · 311 | 4 |
| order_end | `order_end.rs` | 주문 끝 · 상위 보고 · 원장 행 · 끝난 주문 퇴장 | 26 | 657 | 13 · 351 | 14 |
| holds | `holds.rs` | 보류 임무 — 보류 · 재개 · 돌림 · 정리 | 30 | 888 | 69 · 1,921 | 9 |
| progress | `progress.rs` | 임무 진척 — 상태 보고 길 · 사건 길 · 잃은 작업 | 21 | 949 | 13 · 568 | 8 |
| views | `views.rs` | 과제 · 로봇 보기 · 운반물 | 27 | 515 | 11 · 346 | 18 |
| charging | `charging.rs` | 충전 순환 · 충전기 고르기 · 충전기 인계 | 64 | 1,521 | 98 · 3,192 | 26 |
| charge_watch | `charge_watch.rs` | 충전 진행 · 소모 · 충전 길 감시와 알람 | 14 | 684 | 3 · 60 | 8 |
| alarms | `alarms.rs` | 알람 배관 · 로봇 상태 감시(준비 · 통신 · 시계 · 비상정지 걸쇠 · 재시작) | 32 | 756 | 25 · 786 | 13 |

- 단위 25 개 · 파일당 본체 316 – 1,521 줄 · 시험을 더해도 가장 큰 파일 = `charging`(약 4,900 줄 · 시험이 3,192 줄이라 S2 에서 `charging/tests.rs` 를 둘로 나눌 수 있다).
- 호출 간선 1,356 개 중 단위를 넘는 것 = 801 개. 밖에서 불리는 함수 308 개 중 228 개는 한 단위만 부르고, 넷 이상의 단위가 부르는 것은 24 개다. 가장 많이 오가는 짝 = progress → 루트 도우미(25) · parking → world(17) · charge_watch → alarms(15) · charging → world(14) · traffic → world · node_holds(14).
- **S1 동안 `pub(super)` 는 약 413 개**다: 단위 사이 308 · 시험이 직접 부르는 메서드 100(`core.gate_traffic(` 44 회 · `core.push_idle_blockers(` 14 회 등) · 기존 하위 모듈(`congestion` · `speed_cap`)이 부르는 5. 시험은 S2 까지 루트의 `tests` 에 남아 형제 모듈의 비공개 메서드를 못 보기 때문이다. S2 에서 시험을 옮긴 뒤 시험만 부르던 약 100 개는 다시 좁힌다(이름으로 다른 파일의 호출을 세면 가린다).

### 6.4 단위별 목록

표기: 이름만 = `FleetCore` 메서드 · `W::` = `WorldContext` 메서드 · `free::` = 자유 함수 · `Type::*` = 그 타입과 impl 전부. 순서 = 지금 파일의 순서. 여기에 없는 함수가 S1 전에 생기면 이 규칙으로 더해 적는다.

- **root** — free::distance free::alarm_params fmt sim_time_ms mission_of_task find_task find_task_mut envelope append
- **setup** — free::system_wall_ms free::default_max_live_orders new wall_ms set_wall_clock set_max_live_orders max_live_orders with_host set_host set_off_graph_tolerance set_park_limit_m set_drive_times drive_times set_claim_window_ms set_clock_tolerance set_templates set_payload_deadlines set_payload_facts payload_facts set_planner route_of missions robot_of_task drives_task set_drive_stall_timeout_ms set_comms_danger_after_ms set_site_policy
- **tick** — clock_reading event_log take_events tick_interval_ms rate set_tick_times is_paused set_rate pause resume frozen_tick after_allocation begin_tick finish_tick
- **lifecycle** — restore watch_restored_missions settle_unclaimed_work settled_or_reclaimed end_unclaimed_mission reclaim_outcome set_unstarted_on_stop unstarted_on_stop begin_stop stop_drained is_stopping resume_service await_handover end_handover awaiting_handover reclaiming claim_deadline_ms self_recovering with_world set_world set_world_with_ports set_world_with_ports_and_equipment install_world judge_routes_known set_overrides set_overrides_in_order overrides reserve_world withdraw_world set_layouts_ready world_reserved layout layout_ref reserved_layout layout_bundle swap_blockers try_swap_world hold_back_unstarted waits_on_the_reserved_world under_way drop_missions_the_world_lost process_order_on_admission_world swap_in_reserved_world · 타입과 impl: SwapBlockers::* · 타입: ReservedWorld UnclaimedWork · 상수 1
- **world** — free::hold_let_on free::links_by_node free::link_speeds free::cost_floor free::robot_outline free::body_reach free::stands_in free::follows_curves free::joins_links W::new W::with_ports W::with_ports_and_equipment W::with_protocols W::on_map W::layout W::layout_bundle W::set_overrides W::overrides W::build W::closed_for W::route W::route_for W::route_keeping_off W::travel W::quickest_route_for W::drive_route_for W::quickest_route_arriving W::starts W::can_set_off W::turning_on_a_node W::exits W::may_drive_on W::start_toward W::closed_toward W::costs_back W::admits_toward W::cost_from W::nearest_service_point W::kept_out W::charges_on W::plan_request W::forbids_ending_at W::knows_place W::node_of W::dock_at W::wait_nodes W::yield_nodes W::inside_a_lane_of W::sift_wait_nodes W::wait_tier W::dock_entry W::dock_entry_index W::standing_ahead W::binding_of W::equipment_step W::charger_step W::step_at W::lane_links_toward W::reaches_round W::pio_capability_of W::port_takes W::place_node W::canonical_place W::ports W::traffic_zones W::traffic_zones_boxed W::zones_meeting W::zones_of W::nearest_node_id W::nearest_node W::reached W::node_at W::standing_short_of W::on_link_m W::spot W::links_by_at W::links_of · 타입과 impl: DriveGrade::* GradeTimes::* Reach::* · 타입: Closed Exit RouteCosts Bound WorldDesign · 상수 1
- **doors** — W::door_passes W::door_run_ms W::door_links free::door_spans free::keep_out_of_doors door_left_open_alarm watch_doors confirm_door_closed detour_door · 타입과 impl: DoorSpan::* KeepOut::* · 타입: DoorSide · 상수 2
- **node_holds** — W::next_hop_zones W::first_entered W::route_entries W::knows W::known_route_entries W::any_contains W::clear_of W::release_window W::release_end W::release_step W::first_release W::link_speed W::drives W::hop_m · 타입과 impl: Lanes::* NodeHolds::* ReleaseStep::* TrafficTurn::* ZoneBox::* · 타입: Held · 상수 3
- **traffic** — free::drives_by_release zone_states evaluate_traffic traffic reassert_holds clear_traffic_waits progress_and_holds refresh_node_pairs traffic_requests gate_traffic by_wait take_turns way_out goes_on freed_by drives_on_clear node_holds charging_at charging_dock_entry read_spots spot_of holds_of_others standing_nodes nodes_held_ahead grow_release resend_releases recover_releases record_traffic_waits arbitrate_bundle resume_clear_ahead end_route take_route route_progress keep_unheard_ways clear_route · 타입과 impl: WaitKind::* · 타입: UnheardWay WaitedFor TurnsTaken RouteHead ZoneWait NodeWait · 상수 2
- **shadow** — free::stopping_way free::stopping_way_by place_robots shadow_lets_go standing_at_nodes pause_shadowed hold_shadowed stand_head_on resume_release_drivers release_ended_pauses · 상수 1
- **give_way** — may_give_way_off_own_drive push_idle_blockers in_the_way field_stopped field_ahead clear_the_way standing_in_the_way give_way gave_way_in_vain way_out_held_by give_way_place route_ahead give_way_answer held_for_giving_way · 타입과 impl: FieldAhead::* · 타입: YieldRank HeldInTheWay HeldBy InTheWay · 상수 1
- **stalls** — free::drive_ms judge_long_waits find_wait_rings in_rings_with_no_way_aside same_ring watch_drive_stalls drive_stall_alarm held_by_unmovable ring_stall_text · 타입: DriveWatch · 상수 3
- **parking** — park_for_swap busy_robots park_candidate needs_parking park_node_for park_spec send_charged_to_wait keep_off_ends_now wait_move_keeping_off_ends drive_target free_wait_node free_wait_node_where off_past_ends aside_place free_place_where cheapest_by_route send_idle_to_wait make_room on_a_wait_node judge_behind_idle still_behind_idle idle_with_nowhere take_back_behind_idle · 타입: OthersEnds · 상수 2
- **rejoin** — off_graph_tolerance detect_off_graph detect_stranded detect_off_network apply_rejoin_event judge_rejoins rejoin_to send_rejoins rejoin_dispatch rejoin_node_free withdraw_rejoin rejoin_spec · 타입: RejoinTo OffGraphText · 상수 3
- **allocation** — estimate unestimated_where_none_can named_while_waiting allocate call_back_from_wait release_charging_for_work backs_out_now callable_from_wait may_be_called_back pinned_robot resolve_robot allocate_pinned robot_in_service has_work_out work_capabilities needs_charging task_priority
- **dispatch** — plan_route restore_routes driving_task plan_from dispatch_allocations offer_elsewhere give_held_robots_on judge_held judge_unroutable judge_unworkable judge_unequipped pio_missing still_held waits_to_start plan_and_attach_route keep_round_doors plan_sent_round kept_off_sent_round try_plan_route plan_route_round_idle attach_route plan_round_lanes confirm_dispatch pending_task_spec work_ahead dispatch_not_taken refuse_dispatch pace_refused · 타입: Routed Refusal · 상수 3
- **interrupts** — cancel_mission withdraw_mission stop_mission own_move where_course_changes may_change_course take_answer settle_course_change note_course_change forget_course_changes holds_own_move own_move_of interrupt_undelivered settle_restored_own_moves let_go_moves_of_robots_at_work let_own_moves_go dispatch_unanswered settle_unanswered unstarted_needs take_back_answer own_move_let_go reroute_answer reroute_blocked cancel_out resend_restored_cancels forget_cancels being_sent_round steer_off_switched switched_off_ahead is_cancel_answer · 타입: CourseChange · 상수 1
- **intake** — free::unreadable_orders_alarm submit_mission submit_order order_deadline orders recent_orders host_step_kind host_step new_order order_from_host fail_intake required_capabilities intake_orders process_order submit_console_order ready_to_judge with_canonical_places judge_step_places judge_moves admit reject_order intake_cancellations holds_order_id awaits_intake hold_order withdraw_order expire_overdue_orders note_unreadable_orders signal_unreadable
- **sw_update** — resolve_sw_update_targets software_update_mission intake_software_update update_ready_signal held_update settle_software_update cancel_update end_update_watch set_sw_update_timeout_ms watch_software_updates adopt_held_updates judge_overdue_updates complete_software_update · 상수 1
- **order_end** — order_ledger_rows order_ledger_rows_of order_ledger_stamps ledger_row ledger_bindings witness_ledger retire_on_commit retire_finished note_ended_tasks report_outcome note_order_event note_event signal_order_holds report_upstream report_ended note_ending ending_place order_place end_targets send_report release_cancelled_mission end_order completed_ending · 타입과 impl: Hashed::* LedgerStamp::* · 타입: LedgerBindings · 상수 1
- **holds** — held held_robots try_hold report_held report_running_again quarantine_order held_missions order_of_task order_of_mission hold_scope resume_held run_again redirect_held redirect_of redirect_leg end_redirected settle_held close_hold held_handover_step stop_grace_ms door_stop_ms take_late_event take_late_ending relocate_hold learn_load_of_holds settle_unreadable settled_place close_withdrawn_or_overdue end_settled_mission watch_holds · 상수 1
- **progress** — apply_task_events take_own_task_endings reconcile_binding fail_tripped_robots_work reconcile_reports memory_not_held watch_lost_work watch_lost_moves judge_reported_task reported_task_variant plan_handovers reconcile_mission_progress take_mission_successes release_mission failure_taken_already left_as_late apply_robot_event is_stale_failure at_port_work note_task_started note_task_completed · 타입: EndedStop · 상수 2
- **views** — remembers_payload payload_judgements carrying_robots note_payload_left remember_payload take_payload_marks settle_payload last_handover last_handover_step handshake_confirms_drop load_at_start payload_type_of gather_task_views mission_pio mission_payload wanted_payloads hands_over mission_docks wanted_docks order_docks transport_payload drives_docks goes_on_regardless gather_robot_views robot_views robot_views_of · 타입과 impl: PayloadBusy::*
- **charging** — free::failed_charge_reason free::charge_rate free::fell_faster_than_drains free::clearly_sooner free::arrival_soc with_charger register_charger replace_chargers refresh_charger_stands charger_count charger_readouts charging_robots charger_occupants with_energy_policy set_energy_policy set_charge_policy charge_trip_to on_a_charger energy_tick start_charge_cycles may_start_charge charge_waited_s begin_charge_cycle charger_stand stands_on keeps reached_charger reserve_free_charger pick_free_charger pick_free_charger_except time_to drive_time_to route_drive_secs time_to_by charger_held charger_fits charger_equipped charger_drivable usable_capabilities settle_handed hand_over_charger charged note_charge_end note_failed_charge next_charge_wait judge_charger_ports contact_node_dock watch_release charger_dock charger_open charge_nav_spec drop_unrouted_charge charge_task_spec command_charger charger is_charge_task is_own_task apply_charge_event charge_trip_sent_round charge_trip_gives_way may_back_out lost_charge · 타입과 impl: ChargeAssignment::* · 타입: ChargeStage TripWatch ChargeWait · 상수 14
- **charge_watch** — signal_charge_held held_charge_grade signal_charge_trouble charge_waiting_alarm trip_late_alarm unfit_for_chargers watch_charge_progress read_drain stands_at_a_charger trip_drain read_trip_tops trip_pace watch_charge_trip give_up_trip · 타입과 impl: TripLate::* · 타입: SocJump DrainReading · 상수 11
- **alarms** — free::utc_offset_text free::to_domain_alarm free::category_name free::wire_grade_to_domain free::wire_recovery_to_domain readiness_of note_fleet_event stand_fleet_alarm stand_robot_alarm note_system_resets fold_reported_alarms reconcile_robot_alarms emit_alarm_transition detect_state_mismatches judge_ledger judge_estop_latch judge_history_sink detect_comms_lost holds_while_silent judge_readiness hold_clock_error expected_payload bound_missions signal_breakers takes_work signal_readiness signal_clock stand_alarm active_alarms robot_alarm_grade · 타입과 impl: HistorySink::* · 상수 3

### 6.5 S1 순서 (권고)

1. `world` — `impl WorldContext` 가 이미 따로 있는 블록이라 가장 기계적이다. 그다음 `doors` · `node_holds`(허가 구간 기하).
2. `charging` · `charge_watch`.
3. 교통 묶음 `traffic` · `shadow` · `give_way` · `stalls` · `parking` · `rejoin`.
4. `allocation` · `dispatch` · `interrupts` · `progress` · `views`.
5. `intake` · `sw_update` · `order_end` · `holds`.
6. `alarms` · `lifecycle` · `setup` · `tick` — 마지막에 루트에는 구조체 · 공개 타입 · 공용 상수 · 작은 도우미만 남는다(약 1,900 줄).

커밋마다 = 한 단위 · `cargo fmt` → clippy 둘(`-D warnings` · `--all-features`) → 관제 스위트. 공개 항목 목록 · 시험 수(§5)는 S1 의 처음과 끝에 잰다. S1 은 Pulse merge 대기 0 · Pulse 가 멈춘 창에서 하고(#542 Pulse 대기 중), 같은 창에 TASK-248 피처 정리를 묶는다.

### 6.6 S1 결과 (#542 · `73b9e5d3` – `224e50ab` · 커밋 24)

- 단위 24 파일(`fleet_core/` · 342 – 1,637 줄 · 합 19,775) · 루트 `fleet_core.rs` = 25,191 줄(본체 약 2,540 · 나머지는 S2 몫의 시험 모듈). 루트의 본체에 남은 것 = `FleetCore` 구조체 · 공개 타입 · 여럿이 쓰는 비공개 타입 · 상수 · 작은 도우미 · 단위 모듈 선언과 되들임.
- 커밋마다 확인 = fmt · clippy 둘(`-D warnings` · `--all-features`) · 관제 스위트 1,454 통과 0 실패 · 공개 항목 258 개 같음(재내보내기 `pub use intake::unreadable_orders_alarm` 하나 = 옮긴 `pub` 자유 함수의 경로 유지) · 옮긴 본문 글자 대조(도구 안 · 실패 0).
- `pub(super)` = fleet_core 아래 350 개(분리 전 루트 9 개). 시험이 루트에 남아 있어 시험만 부르는 메서드도 열려 있다 → S2 끝에 `fleet_core_split.py tighten 092621d3` 로 좁힌다.
- 도구가 만난 함정 13 가지와 고침 = 세션 로그 #542 「S1 진행」(모두 가져올 이름 계산 쪽 · 공개 `pub` 자유 함수 = 루트 재내보내기 · 트레이트 impl 메서드는 넓히지 않음 · 가져오기 정리의 시험 빌드 = `--lib --profile test`).

### 6.7 S3 조사 (#542 밤 · 분석 에이전트 셋 · 기준 `8e561121` · 코드 읽기와 이름 검색만 · 빌드 · 시험은 안 돌림)

결론 = 나누고 나니 **같은 규칙을 두 벌 이상 들고 있다가 이미 한쪽이 다르게 움직이는 자리**가 보인다. 아래 A 는 고치면 동작이 바뀌므로 시험부터 쓰는 고침 조각으로, B · C · D 는 동작 불변 정리로 나눈다. 「확인」 = 코드 경로를 따라감 · 「추정」 = 영향 판단(실행 안 함).

**A. 동작이 이미 갈라진 자리 (고침 조각 후보 · 시험 먼저)**

| # | 자리 | 무엇이 갈렸나 | 원칙 |
|---|---|---|---|
| A1 | `traffic.rs` `nodes_held_ahead` · `shadow.rs` `hold_shadowed` · `congestion.rs` `read_the_way` | 로봇이 보고한 `route_next` 는 보고한 태스크가 이 경로의 태스크일 때만 믿는다 — `route_progress` · `field_ahead` · `speed_cap` 셋은 지키고 이 셋은 안 지킨다(확인). 새 경로를 받은 직후 옛 태스크를 보고하는 로봇에서 잡는 노드 · 그림자가 어긋난다(추정) | 안전 |
| A2 | `holds.rs` `close_withdrawn_or_overdue` | 보류 주문을 사람이 정산하면 철회 = `OrderCancelled` · 기한 초과 = `OrderFailed`/`DEADLINE` 사건이 남지 않는다 — `withdraw_order` · `expire_overdue_orders` 는 남긴다(확인) | 오더 기록 |
| A3 | `interrupts.rs` `cancel_mission` · `lifecycle.rs` `drop_missions_the_world_lost` | 보류된 임무를 거르지 않는다 → 임무는 취소되고 `held` 항목이 남아 로봇을 묶는다(확인 · 영향 추정). 나머지 호출자 넷은 각자 거른다 | 무언정지 |
| A4 | `charging.rs` 충전기 완료 · `allocation.rs` 일하러 풀어 줌 | SoC 급상승 알람(`soc_jumps`)이 관제가 목표 도달로 끝낸 충전에서만 내려가고 충전기가 알린 완료로는 안 내려간다(확인 · 계약 = 「다음 목표 충전에서 해제」) | 알람 |
| A5 | `charge_watch.rs` `charge_waiting_alarm` · `allocation.rs` `call_back_from_wait` | 충전 필요 판정 7 벌 — 충전기 없는 현장에서 60 s 뒤 `no_free_charger` 알람(확인) · 대기 중 호출이 충전 재시도 대기를 안 봐 불러 놓고 세울 수 있다(추정) | 알람 · 무언정지 |
| A6 | `dispatch.rs` `pio_missing` | PIO 보유를 명단으로만 본다 — 충전 · 일반 배정은 부팅 때 알린 능력(`usable_capabilities` · ADR-088)을 본다(확인) | 안전 |
| A7 | `charging.rs` 차단기 트립 경로 | 충전 사이클 정리 여섯 벌 중 이것만 `note_ended_tasks` 가 없다 → 늦게 온 충전 작업 보고를 「unknown」으로 읽는다(추정) | — |
| A8 | `sw_update.rs` `complete_software_update` | 태스크 완료 기록 네 벌 중 이것만 `TaskStarted` 를 먼저 남기지 않는다(확인) | 기록 |
| A9 | 태스크별 부속 표 | `failure_causes` 는 비임무 태스크 실패에도 넣고 지우는 곳이 하나뿐(영구 누수 · 확인) · `end_unclaimed_mission` · `stop_mission` 이 `reroutes` · `door_detours` · 취소 표를 안 지움 → 재개된 임무가 옛 우회를 물려받을 수 있다(추정) | — |
| A10 | `world.rs` `dock_entry` ↔ `yield_nodes` | 도크 입구를 설계 그래프 · 지금 그래프로 따로 찾는다 → 오버라이드로 진입 링크가 꺼지면 둘이 갈린다(추정) | — |
| A11 | `holds.rs` `end_settled_mission` | 정산으로 「배달함」 끝난 임무는 `mission_successes`(차단기 해제 근거)에 안 들어간다 — 의도인지 미확인 | — |
| A12 | `world.rs` `on_link_m` ↔ `node_at` | 도착 반경을 그래프 기본값 · 노드별 값으로 따로 쓴다 — 의도 확인 뒤 맞추거나 주석 고침 | — |

**B. 동작 불변 정리 (중복 합치기)** — 교통: 「남이 지키는 노드」 복사본(`parking` ↔ `charging::keeps`) · 서 있어도 되는 노드 필터 네 벌 · 정지 거리 공식 두 벌(`drive_shadow::reach_m`) · 경로 구간 모양 다섯 벌 · 태스크 다시 내보내기 네 벌 · 알람 배관을 `stand_alarm` 없이 쓴 곳 열둘 · 로봇 표시 이름 세 벌. 주문: 「(로봇, 태스크) → `CancelTask`」 네 벌 · `cancel_mission` = `withdraw_mission` 본문 같음 · `release_mission` ↔ `release_cancelled_mission` · 상류 주문 → 주문 객체 복제 · 임무 능력 계산 두 벌. 충전: 충전 풀어 주기 순서 세 벌 · 충전기 서는 자리 계산 다섯 벌 · 능력 맞음 판정 네 벌(포트 `can_perform` 과 겹침) · `drives_task` = `is_own_task` 재구현 · 픽/드롭 → 이송 방향 세 벌 · `still_held` 인라인 재구현.
**C. 죽은 코드** — `FleetCore::evaluate_traffic` + `FleetServer::evaluate_traffic`(저장소 전체 호출 0) · `FleetCore::with_host`(호출 0). 시험만 쓰는 `pub` 빌더(`with_charger` · `with_energy_policy` · `charger_count` · `set_wall_clock`) — `set_wall_clock` 의 문서 줄이 `wall_ms` 위에 잘못 붙어 있다.
**D. 배치가 어색한 함수 스물하나** — 예: `KeepOut::of`(doors → world) · `judge_long_waits`(stalls → lifecycle) · 자기 이동 묶음(interrupts → parking) · `release_charging_for_work`(allocation → charging) · `settle_unreadable`(holds → intake) · `judge_behind_idle`(parking → dispatch). 전체 목록 = 세션 로그 #542.

**다음 고침 조각 권고** = ① A1 · A6(안전 · 교통과 PIO) ② A2 · A3 · A9(오더 기록과 보류 정리 · 공통 `finish_mission` · 취소 루프 하나로) ③ A4 · A5 · A7(충전 알람 · 판정 한 곳으로). 각 조각 = 빨간 시험 → 한 규칙 한 함수로 → 나머지 호출자. B · C · D 는 그 조각이 닿는 파일에서 함께. 이 몫은 새 Task 로 올릴지 Master 에게 묻는다(TASK-244 는 동작 불변 범위).

### 6.8 닫음 (#542 · 2026-12-09 03:0x)

- §5 확인 — 공개 항목 258 같음(재내보내기 하나 = 경로 유지) · 시험 584 + 하위 모듈 108 같음(Sage 독립 대조 = 누락 · 중복 0) · 관제 스위트 1,454/0(커밋마다) · **WSL 전체 게이트 `84660406` 초록**(Solution 715 · agent 199 · 관제 1,454 · 워크스페이스 5,517 · vitest 912) · **Windows 서버 게이트 초록**(clippy 둘 · Solution 715 · agent 195 · 관제 1,454 · `probe-system` 43) · 시험대 결정 바이트 = `traffic_bench` · `wait_bench` 가 스위트 안에서 대조(통과) · 틱 상한 다섯 통과 · **release `tick_on_a_frame` 분리 전후 같은 범위**(p50 4.6 – 8.9 ms · A B A B).
- Sage 리뷰 2026-12-09 001 = 지적 0(함수 1,721 · 선언 283 보존 · 리터럴 변경 0) · S4 도구 raw 문자열 고침 · S5 독립 검사 = 다음 분리 때.
- 남는 것 = §6.7 A 고침 조각(동작이 바뀌는 일 · 이 Task 범위 밖) · TASK-248 피처 정리(이번 창에 묶지 못함 · Planned 그대로) · `serve.rs` 9,679 · `runtime.rs` 8,175 분리는 필요하면 뒤 Task.
