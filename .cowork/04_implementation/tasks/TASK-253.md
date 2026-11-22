# TASK-253 — 관제 재시작 때 잃는 판정 상태 복원 (리뷰 2026-11-21 001 R2 확장)

| 항목 | 값 |
|---|---|
| 상태 | **In Progress (#482)** — S0 설계(#470) · **S1 Done #480** `8f37c65f` · `9bf56d11`(A1 – A5 · B2 · 리뷰 R2 · `ledger.fleet_state` 0019) · 장면 5 고침 `d7aac1a3` · **S2 B1 · B3 구현 #482** · 다음 = Pulse 재시작 판 charge · e 재실행(#483) → S3 ⑦ 충전 기억 장면 |
| Milestone | MS-005 Fleet |
| 담당 | 관제 = Forge(메인) · 검증 = Sage · 재시작 드릴 = Pulse |
| 근거 | 리뷰 review_2026-11-21_001 R2(지명 표식) · 확장 조사 = 세션 로그 #470 「재시작 때 잃는 것」(analyst-agent · 메인이 상위 두 건을 코드로 확인: 원장 결속 필터 `fleet_core.rs` 6241 · `is_own_task` 12624) |
| 연결 | ADR-051(관제 재시작 복구 · Am.3 「남김」 = 충전 · 주차 이동) · ADR-052(스스로 되찾는 로봇의 결속은 원장에 안 씀) · ADR-077(원장) · ADR-085 #281(충전 기억 = 수용) · 도메인 원칙(오더 유실 금지 · 무언정지 금지 · 이중화) |

## 1. 왜

관제 재시작 스냅숏(`FleetPersistSnapshot`)은 주문 · 미션 · 결속 · 보류 등 열한 가지만 남긴다. 나머지 판정 상태는 로봇 보고 · 월드 · 인계로 다시 만들어진다는 전제인데, **접수 때 한 번 정해지는 사실**과 **관제 자신이 보낸 일의 표식**은 다시 만들 출처가 없다. 리뷰 R2(지명 표식)는 그 한 사례였고, 조사에서 같은 꼴이 더 나왔다.

## 2. 잃는 것 (조사 #470 · 무거운 순)

**A. 잘못된 수행 · 정지 · 안전**

| # | 필드 | 재시작 뒤 장면 | 근거 |
|---|---|---|---|
| A1 | 지명 결속 `mission_robot` + `named_missions` | 원장은 스스로 되찾는 로봇(conduit)의 결속을 빼고 쓴다(6241) → 시작 전 지명 미션은 로봇이 보고할 것이 없어 결속이 다시 서지 않음 → 다른 로봇이 가져감. SW 업데이트의 주차 · 대기 미션 결속(7623)도 같다. `restore` 주석(5779)의 가정과 다름 | 6229 – 6243 · 7412 – 7416 · 18042 |
| A2 | 관제 자신의 이동 `charge_assignments` · `wait_moves` · `park_moves` · `rejoin_moves`(+ `calling_back` · `giving_way`) | 그 작업을 보고하는 로봇 = 「모르는 작업」 → `robot_task_mismatch` Danger · 인계 판정 Hold(서서 사람 대기) · 경로 복원 대상 아님(`restore_routes` 는 미션 작업만 · `recover_releases` 는 경로 머리가 있는 로봇만) → 이미 받은 주행 구간을 교통이 잡지 않음. ADR-051 Am.3 은 충전 · 주차만 「남김」으로 적었다 | 12615 – 12629 · 16272 – 16339 · 12746 · 14432 |
| A3 | `unanswered` | 응답 없던 디스패치를 그 로봇 몫으로 잡은 기록 → 재시작 뒤 그 로봇이 안 들리면 다른 로봇에 감 = 이중 수행(TASK-251 A2 가 막으려던 경우) | 18250 – 18291 · 17851 |
| A4 | `unheard_ways` | 들리지 않는 로봇이 받은 주행 구간을 잡지 않음 → 그 앞을 남에게 내줌(좁은 창 · 최종 방어선 = 스캐너) | 2638 · 18302 · 14080 |
| A5 | `take_backs` · `reroute_cancels` · `yield_cancels` | 다시 내주려고 보낸 취소의 응답을 보통 실패로 읽음 → 미션 실패 · 주문 실패(짐 가능성이면 보류) | 18891 · 18920 · 19295 · 10484 |

**B. 상위 보고 · 알람 누락**

| # | 필드 | 장면 |
|---|---|---|
| B1 | `endings` | 미션 여럿인 주문에서 먼저 실패한 미션의 사유 · 짐 위치가 최종 보고에서 빠짐(8387 · 16809) |
| B2 | `door_left_open` 알람(+ `task_doors` · `doors_left_seen`) | 로봇 보고에 한 프레임만 실림 → 재시작하면 문이 열린 채 알람 없음(8579) |
| B3 | `stopped_charges` · `failed_charges` · `soc_jumps` | 충전 재시도 대기 · 「다른 충전기 먼저」 · 알람이 사라짐(ADR-085 #281 에 수용으로 적힘 → 다시 판정) |

**C. 효율 · 사소** — `door_detours` · `reroutes`(못 연 문 · 막힌 노드로 다시 감) · `task_doors`(정지 유예 5 s → 거짓 `ended_kept`) · `trip_left` · `handed` · `changed_at` · `stood_in_the_way` · `rejoin_refused`.

미확인(조사 밖) = 플러그인 내부 상태(교통 · 스케줄러 · 충전기 포트 예약) · 재시작 뒤 retained 출생 신고에 Hold 판정이 실제로 나가는지 · 취소 응답의 재배달 여부 · Draining 중 재시작 · 짐 든 로봇 지명 「내려놓기」의 결속 상실 뒤 배정.

## 3. 조각

- **S0 설계(메인 · 안 = [design_notes/TASK-253_restart_state.md](../../03_design_artifacts/design_notes/TASK-253_restart_state.md) #470)** — 원칙 = **접수 · 관제가 정한 사실은 원장에, 로봇이 말할 수 있는 것은 로봇 보고로**. A1 = 지명은 결속이 아니라 **주문의 사실**로 원장에 쓴다(스스로 되찾는 로봇 필터와 무관) · A2 = 관제 자신의 이동을 원장(또는 작은 표)에 쓰고 복원 · 경로 복원 대상에 넣는다(ADR-051 Am.3 「남김」을 닫는 개정) · A3 – A5 = 표식을 원장에 · B 는 묶어서 · C 는 비용 대비로 고름. ADR-051 개정(Am.N) 한 번.
- **S1 A 묶음(메인)** — 각 항목 재시작 시험(`ledger_restart.rs` · 고치기 전 빨강) · R2 시험 초안 포함. **순서 = TASK-202 S4 다음(#475 당김)** — 드릴 빨강 = 재시작 드릴 판 e 재실행(Pulse #476 · 로그 `e10\`): 장면 2 = A2(관제 자신의 비켜 서기 이동 중 재시작 → `robot_task_mismatch` Danger · paused · 첫 프레임 경로 없음) · 장면 3 = A5(양보 취소 응답 뒤 재시작 → 새 실행이 인계 세션을 여는 순간 주문 failed/task_failed · **알람 없음** = 오더 유실 + 무언). **판 door 장면 8 = B2**(#475 · Pulse 로그 `d2\` · 문이 안 닫힌 채 `door_left_open` Warning 이 선 뒤 재시작 → 새 실행에서 알람이 다시 서지 않음 · 문은 열린 채 · `ledger.door_closures` 0 행 = 무언) — B 묶음(S2)이지만 무언정지라 S1 과 같은 조각에서 본다. **판 charge 장면 5 · 6 = A2 가 배터리 소진까지**(#476 · Pulse 로그 `c1\` · 충전 중 · 충전하러 가던 로봇이 재시작 뒤 `robot_task_mismatch` Danger · paused · 경로 없음 → 장면 5 의 C01 은 848 s 뒤 `BATTERY_SOC_EMERGENCY` · `STOP_LATCHED` = 배터리 바닥 정지).
  - **S1 Done #480** — `8f37c65f` = A1(`bindings.named` · SW 업데이트 고정도 지명) · A2(`own_move` · 경로는 로봇이 그 이동을 보고할 때 `restore_routes` 가 되살림 · 충전기 명령 다시) · 새 표 `ledger.fleet_state`(0019 · 틱과 같은 트랜잭션 · outbox 의 주문 없는 행 길). `9bf56d11` = A3(`unanswered` · 재시작 뒤 첫 안정 보고로 정산 · 인계 뒤 클레임 창 상한) · A5(`cancel_mark`) · A4(`unheard_way` · 같은 상한) · B2(`door_open` · 알람 다시 · 같은 보고 한 번) · 리뷰 R2(세션 `LinkMarks` = 의심 번호 · 안정 번호 · 액터는 무응답 ack 전에 의심을 게시). 시험 = 항목마다 고치기 전 빨강 → 초록(코어 8 · 세션 1 · DB 왕복 1) · 기존 시험 하나 장면 맞춤(`a_robot_paused_for_a_body_is_resumed_once_its_route_ends` = 이동도 함께 끝나게). 코드 = 새 자식 모듈 `fleet_core/restart_state.rs`.
  - **드릴 확인 #480(Pulse 15:19 – 15:54)** = 판 door 장면 8 PASS(B2) · 판 e 장면 2 PASS(A2) · 장면 3 NOT REACHED(kill 전에 답함 · 새 실행은 비켜 주기로 읽음) · 판 charge 장면 6 PASS · **장면 5 FAIL** = A2 의 빈틈: `recover_releases` 가 release 시도 번호를 미션 작업에서만 찾아 관제 자신의 이동(충전 주행)은 재시작 뒤 release 를 되살리지 않음 → release 로 달리는 로봇이 받은 구간 끝에서 선 채 배터리 바닥. 고침(관제 이동이면 시도 번호 0) + 시험은 메인 작업 트리에 미커밋 → 다음 세션 첫 일(`project_state.md` 다음 시작점 ⓪).
  - **#482** = 고침 `d7aac1a3`(`recover_releases` 가 관제 자신의 이동이면 시도 번호 0 · 시험 = 고침 끄면 빨강 · 켜면 초록 · 남겨진 시험은 컴파일이 안 돼 바로잡음). 판 e 두 번째 장면 2 FAIL(경로 없음)은 관제 결함이 아니라 **드릴 판정 경합**(세계가 들어오기 전 ≈ 0.4 s 의 첫 프레임만 봄 · 장면 5 도 같은 꼴) → Pulse `4e943536` · 장면 3 NOT REACHED 는 구조상(결정 → 취소 답 14 ms) → Pulse `6300ca34`(작업을 받는 순간 링크를 붙잡고 kill 뒤 놓음) · 재실행 = Pulse #483.
- **S2 B 묶음 · C 고른 것(메인)** — **B1 · B3 구현 #482**: B1 = `Ending` 을 주문 행 `bindings.ending` 에(변경 표지 = `bindings` 해시라 끝맺음이 생긴 주문만 다시 씀 · 미션 여럿 = SW 업데이트 주문) · B3 = `fleet_state` `charge_memory`(정지 · 실패 대기 = 충전기 · 사유 · 대기 단계 · **남은 대기 10 s 올림** · SoC 급등) · 시험 셋 = 고치기 전 빨강(B1 `OperatorCancel` 로 나감 · B3 대기 중 다시 보냄 · 급등 알람 없음) → 초록. **C `task_doors` = 남기지 않음**(근거 = ADR-051 Am.5 「남기지 않는 것」 줄 · 더 알리는 쪽의 오차 · 몇 초 창). ADR-051 Am.5 B1 · B3 줄 · ADR-085 「기억」 줄 뒤집음 포인터.
- **S3 드릴(Pulse)** — 관제 재시작 드릴(지명 주문 · 충전 중 · 대기 노드 이동 중 · 비켜 주기 취소 직후)을 robot-sim 으로. ⑦ 충전 기억(B3) 장면 준비 = [design_notes/TASK-253_B3_drill_scene.md](../../03_design_artifacts/design_notes/TASK-253_B3_drill_scene.md)(#479 · 메인 B3 설계 입력 셋: sim 시각 `next_ms` 는 재시작에 못 남김 · 원인은 로봇을 따라감 · dev 모델 대기 중 소모).

## 4. 확인 (끝났다고 말할 조건)

- A 항목마다 재시작 시험이 고치기 전 실패 · 고친 뒤 통과.
- 재시작 드릴에서 지명 주문 오배정 0 · 관제 자신의 이동 중이던 로봇 Hold 0 · 이중 수행 0.
