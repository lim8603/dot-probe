# ADR 빈 가지 감사 — 2026-09-29 (#232)

> **목적**: Accepted ADR 의 결정 절이 약속한 동작 가운데 코드에 없거나 한쪽 가지만 있는 것을 찾는다.
> **배경**: #232 에 ADR-051 D2(로봇 재접속 동기화)의 「다를 때」 가지가 없고, ADR-077 의 「적힌 것만 밖으로」가 로봇 명령에는 성립하지 않는 것을 찾았다. Master: 「야그니야그니 하면서 그때그때 안만들어서 이렇게 ADR도 기억못하는 상황이야」. 같은 메타 패턴의 앞선 정리 = [deferred_decisions_inventory.md](deferred_decisions_inventory.md)(2026-04-25 #058).
> **방법**: Accepted 79건(Proposed 046 · 047 · 058 · Superseded 013 제외)을 7묶음으로 나눠 분석 에이전트가 두 번씩 조사했다. 두 조사가 독립적으로 짚은 항목 = 「2회 일치」. 판정은 코드로만 했고(이름이 아니라 하는 일로 검색), 실행 재현은 하지 않았다. 줄 번호는 HEAD `5a758aa1` 기준.
> **처리 상태**: 이 문서는 발견 목록이다. 처리 결과는 각 행의 「처리」 칸과 세션 로그에 적는다.

## 1. 영향 높음

| # | ADR · 조항 | 구현된 가지 | 빠진 가지 | 근거 | 이월 | 처리 |
|---|---|---|---|---|---|---|
| H1 | 051 D2 「로봇이 보고한 task 로 바인딩 재구성」 | 원장이 아는 task 만 이어받음 | 모르는 task · 끝난 task · 남에게 결속된 task 는 알람도 CancelTask 도 없이 무시. `completed` 는 보고한 로봇이 결속 로봇인지 확인하지 않음. 무시된 로봇은 `current_task` 로 할당에서 빠진 채 남음 | `fleet_core.rs:4428-4462` · `snapshot.rs:184-188` | 없음 | ✅ #232 `6f762c21` · ADR-051 Am.2 |
| H2 | 077 ③④ 「적힌 것만 밖으로」 | 상위 보고 · Redis 는 커밋 뒤 | 로봇 dispatch 가 커밋 전에 나감 | `serve.rs:485-491` | 없음 | ✅ #232 `2d2cbfea` · ADR-077 Am.2 |
| H3 | 001 인터럽트 넷 · 034 ④ · 070 Am.3 IMMEDIATE | stub · VDA5050 은 네 가지 처리 | conduit gRPC · MQTT 가 모든 인터럽트를 버리고 `Accepted`. **교통 Pause/Resume 도 같은 no-op** | `probe-fleet-interface-conduit/src/lib.rs:258-262, 763-767` · `fleet_core.rs:4146-4200` | B79(E-Stop · 취소만 적음, 교통 누락) | ✅ #236 `150308f2` · `76b68168` · ADR-052 Am.2 (TASK-199 S1) |
| H4 | 079 D4 「Danger → 일시정지(작업 유지), 풀리면 재개」 | Emergency · Critical 래치 정지, Caution · Warning 감속 | Danger 에서 멈추지 않고 계수 0.2 · 최대 0.3 m/s 로 주행. 일시정지 · 재개 상태 없음 | `core/probe-robot/src/safety.rs:106-110` · `core/probe-robot/src/runtime.rs:553-566` | 없음(B20 은 ③ 을 끝난 것으로 적음) | |
| H5 | 005 Am.#1 · #3 SafetyMonitor 직접 입력 · 012 Layer 1 ProtectiveStopPort · 스캐너 필드 | 판정 라이브러리 · 테스트 | 운영 경로의 안전 입력은 SoC 하나뿐(온도 25 °C · 플래그 빈 값 고정). `set_battery_status` · `set_contactor_status` 운영 호출 0 · ProtectiveStopPort 소비자 0 · 스캐너 `protective_violated` · `warning_violated` 읽는 곳 0 | `core/probe-runtime/src/control_thread.rs:492-494` · `safety_thread.rs:218-237` · `ports/probe-device/src/protective_stop/port.rs:12-42` · `scanner/types.rs:165-173` | 없음(TASK-195 P1 감사 §7-3 「P3 전에」가 반영 안 됨) | |
| H6 | 011 「PoseQuality 기반 속도 제한(Degraded 40 %, Lost 정지)」 | PoseQuality 산출 | 제어 루프가 측위 출력을 버림(`let _loc = loc_rx.latest()`) · 제한 · 정지 · 알람 없음 · `LOCALIZATION_DEGRADED` 발행자 0 | `control_thread.rs:503-506` · `core/probe-alarm/src/alarm.rs:49` | 없음(TASK-035 가 Done 인 TASK-027 로 미룸) | |
| H7 | 034 ④ + 077 「취소는 틱이 꺼낸다」 | 틱이 꺼내면 취소 + CancelTask | CancelOrder 가 원장에 안 적히고 메모리 큐에만 든 채 `accepted:true`. 재시작하면 사라짐 · `Connecting` 중 복원 전 틱이 「모르는 주문」으로 버림 · 일시정지 중엔 쌓이기만 | `serve.rs:1801-1808` · `fleet_core.rs:2746-2757` · `serve.rs:478-483` | 없음(B32 는 「모르는 id 202」만) | ✅ #232 `80b8fb79` · ADR-077 Am.2 (일시정지 중 쌓임은 남음 — 적혀 있어 재시작에도 산다) |
| H8 | 034 ③ 「대상이 월드에 없으면 DestinationUnavailable, 길이 없으면 NoRoute」 + 037 steps | Transport · Move 의 origin/destination | 상위 `steps` 대상 · 작업양식을 펼친 대상은 판정 안 함. Solution 은 빈 target 을 `""` 로, 모르는 action 을 Move 로 조용히 바꿈. 경로 계획 실패해도 route 없이 dispatch | `fleet_core.rs:2669-2672, 4239` · `order.rs:442-445` · `template.rs:100-119` · `servers/solution/src/fleet_client.rs:699-713` | 없음 | |
| H9 | 015 §1 · §4 · §11 「connection lost → 즉시 처리」 · 「Actor panic → 그 로봇만 재시작」 · 055 D3 `robot_comms_lost` · 033 ⑥ | EmergencyStop Fast Path · 실패 3회 브레이커 | `SafetyKind::ConnectionLost` 발행자 0 · 한 번 보고한 로봇은 Offline 으로 안 돌아감 · Actor panic 을 감지 · 재시작하지 않고 `Closed => continue` | `servers/fleet/src/runtime.rs:76-80, 1395, 1901` · `wire.rs:228-231` · `snapshot.rs:172, 258` · `supervisor.rs:1-60` · `serve.rs:2035-2038` | 부분(B54 · B83③) |✅ #237 TASK-199 S2 · ADR-052 Am.3 |
| H10 | 015 §9 「우선순위 변경 → Allocation 에서 재배정」 | `OrderSpec.priority` 저장 | 할당이 우선순위를 안 읽음 · 변경 RPC 없음 | `ports/probe-orchestration/src/scheduler.rs:9-32` · `fleet_core.rs:2182, 5342` · `proto/order.proto:12-23` | 없음(B11 종결 때 「급한 것은 강제 우선순위로」라 적었으나 읽는 곳 없음) | |
| H11 | 048 §2 · §4 「설치 → 배차 재개」 · 「실패 시 롤백 후 보고」 | 설치 성공 → `SoftwareUpdateInstalled` 로 hold 해제 | 설치 실패를 Fleet 에 안 알림(RPC 칸 없음) · 준비 · 완료 신호 1회뿐 · `sw_update_signals` 화면 없음 · hold 시한 · 알람 없음 | `servers/solution/src/sw_update_installer.rs:200-213` · `servers/fleet/src/bin/serve.rs:1619-1653` · `fleet_core.rs:3683-3687` · `proto/fleet.proto:31-55` | 없음 | ✅ #242 TASK-199 S7 · ADR-048 Am.6 |
| H12 | 077 ③ ⑦ 「쓰기 실패는 재시도 · 경보」 · 「DB 없으면 FleetNotReady, 헬스 · 배너」 | 백오프 재시도 · 접수 거절 | 경보가 `tracing::warn` 뿐 · 알람 코드 · `/status` · 배너 없음 · 거절이 사유 코드가 아닌 UNAVAILABLE | `ledger_outbox.rs:606-617, 668-684` · `wire.rs:1064-1079` · `serve.rs:1590-1593` | 없음 | #232 조각 1 로 틱 로그(보류 전환)만 생김 — 알람은 남음 |
| H13 | 067 D2 「라이브의 world_pack_hash 는 항상 있다」 × 075 예외 · 강제 승격 | 조립 성공 시 팩 저장 | `route_connected` 예외 → 조립 `skipped` → 통과, `background_assembles` 예외 · 강제 승격이면 팩 없이 라이브. 첫 승격이면 hash NULL. Fleet 은 빈 월드를 받으면 돌던 월드 유지 | `solutions.rs:1749-1755, 2287-2295, 2370` · `fleet_client.rs:467-477` · `servers/fleet/src/serve.rs:2126-2136` | 없음 | ✅ #243 TASK-199 S8 · ADR-020 Am.(#243) |
| H14 | 065 D1 · D5 「핀한 솔루션은 움직이지 않는다」 · 020 §4 무음 전파 없음 | 핀 기록 · 게이트 · 삭제 409 | 기동 때 작업양식 head 전송 · 작업양식 저장 즉시 라이브 Fleet 재동기화 · 작업지시서 핀 런타임 소비자 0 | `fleet_client.rs:646-659, 688-718, 830-840` · `job_templates.rs:317, 359, 393, 476` | 부분 B85(기동 경로만) | ✅ #243 TASK-199 S8 · ADR-065 Am.2 |
| H15 | 051 범위 밖 「교통 상태는 런타임이 다시 세운다」 | 경로는 dispatch 때만 | 재시작 뒤 되찾은 주행 로봇에 route 가 없어 구역 요청 · Pause 대상이 아님 | `fleet_core.rs:4240, 4107-4113` | 없음(TASK-170 메모뿐, Done) | ✅ #242 TASK-199 S6 · ADR-051 Am.3 |

추가로 묶음 조사에서 영향 높음으로 나온 것:

| # | ADR · 조항 | 빠진 가지 | 근거 | 이월 |
|---|---|---|---|---|
| H16 | 020 §3 「롤백 = 직전 번들 재활성화」 | 롤백 때 월드팩을 되살리지 않고 **현재** 설비 포트로 새로 조립 · 옛 해시와 대조 없음 · 게이트도 현재 기준정보로 판정 | `solutions.rs:2291-2294, 2370, 685-697, 2074-2077` · `overlays.rs:1155-1176` | 없음 | ✅ #243 TASK-199 S8 · ADR-020 Am.(#243) |
| H17 | 020 Am.B47 「라이브는 자기가 얼린 SW 판을 든다」 | `sw_release_pins` 를 런타임에 읽는 곳 없음 — 라이브의 관제 설치본이 다른 판으로 바뀌어도 대조 없음 | `solutions.rs:2372` · `sw_releases.rs:309` · 설치 · 업데이트 경로에 `solutions` 참조 0 | 없음 | ✅ #243 TASK-199 S8 — 경고(`fleet_sw_drift`) · 막지는 않음 |
| H18 | 061 D4 · 063 D6 「초과 = 출력 클리어 + FAULT + `PIO_TIMEOUT` + 자동 리셋 · 재시도」 | 설비 규약 **실행 구동 전체가 없음** — Fleet 은 `direct_comm` 을 읽지 않고 IR 에 규약 버전 없음 · `PIO_TIMEOUT` 알람 코드 없음 | `world_ir.rs:268-280` · `fleet_core.rs:5764, 5791` · `protocols.rs:105` · `proto/fleet.proto` | 없음(TASK-174 「후행」 칸뿐) |
| H19 | 068 결정 6 · Am.2 「오버라이드 전달 실패는 사유와 함께 경고」 | 전달 1회 · 실패는 warn 로그뿐 · 재시도 없음 · 수동 `sync-fleet` 도 오버라이드를 안 보냄 · 화면은 Solution DB 기준이라 어긋남이 안 보임 | `fleet_client.rs:887-904` · `solutions.rs:1143-1181` · `solution_overrides.rs:174-181` · `FleetMap.tsx:235` | 없음 |

### 현장 시나리오 (요약)

- **H1 + H2**: 관제가 dispatch 직후 커밋 전에 죽으면 재시작 뒤 같은 주문을 새 task 로 다른 로봇에 다시 계획한다. 먼저 받은 로봇의 보고는 무시되어 이중 이송이 되고, 그 로봇은 알람 없이 할당에서 빠진다.
- **H3**: 교차로에서 conduit 로봇 B 에 Wait(Pause)를 보내도 어댑터가 `Accepted` 만 답해 B 가 A 의 구역으로 들어간다. 플릿 E-Stop · 취소도 닿지 않는다.
- **H4 · H5 · H6**: Danger(BMS 통신 끊김 · 접촉기 과열)에도 0.3 m/s 로 적재까지 계속한다. 실 BMS 의 셀 과열 · 열폭주, 스캐너 보호 필드 침범이 판정기에 닿지 않는다. 측위 Lost 에도 오도메트리로 전속 주행한다.
- **H7**: MES 가 취소를 보내 `accepted:true` 를 받았는데, 관제가 일시정지 · 원장 연결 중 · 곧 재시작이면 취소가 사라진다.
- **H8**: 오타 난 `steps` 대상이 수락되어 짐을 실은 뒤 경로 없이 출발한다.
- **H9**: Wi-Fi 음영 · Actor panic 에도 화면은 Ready, 작업은 계속 배정되고 명령은 닫힌 채널에 버려진다.
- **H11**: 업데이트 한 대가 실패하면 그 로봇은 서비스 지점에 무기한 선다.
- **H16 · H17**: 롤백해도 「예전 그대로」가 아니고, 화면의 SW 핀과 실제 설치본이 달라도 모른다.
- **H18**: 설비 PLC 의 준비 · 완료를 기다리지 않고 적재 · 이재를 시도할 수 있다.
- **H19**: 링크를 끄는 순간 전달이 실패하면 화면은 「사용 안 함」인데 로봇은 그 링크로 계속 다닌다.

## 2. 영향 중간

| ADR · 조항 | 빠진 가지 | 근거 | 이월 |
|---|---|---|---|
| 033 ② 「external_id 필수」 | Submit 에서 빈 값이면 Fleet 이 UUID 를 만들어 수락 — 재전송 멱등 무력 | `serve.rs:1529-1535` | 없음 |
| 034 #225 재전송 멱등 | `FLEET_LEDGER=off` 에서 내용 비교 없이 Conflict · host_queue 가 external_id 키로 덮어씀 | `fleet_core.rs:2611-2618` · `host_queue.rs:79-86` | 없음 |
| 077 ⑤ 헬스에 미발행 건수 · 나이 | `StreamLag` 을 `.is_some()` 으로 버림 | `bin/serve.rs:1968-1969` · `ledger_stream.rs:46-75` | 없음 |
| 077 Am.1 `standby_incompatible` 알람 | 알람 없음 · 콘솔 · Solution 이 phase 를 안 읽음 | `bin/serve.rs:1249-1256, 1310-1322` | 부분(TASK-193 R6) |
| 081 D9 W2 「뒤처진 대기 자동 승격 금지 · 알람 · 사람이 승격」 | 거절까지만 — 알람 없음(대기 stderr 한 줄) · 사람이 승격하는 길 없음 | `fleet_witness.rs:276-281` · `bin/serve.rs:1294-1299, 1332-1335` | 부분(TASK-193 R14) |
| 081 D9 `lease_length_differs` | 알람 · 감시자 기록 없음 — 전환 순간에만 조용히 막음 | `fleet_witness.rs:262-265` · `bin/serve.rs:1340-1343` | 없음 |
| 081 D9 #229 설명 없는 승격 · 분할 알람 | 알람 코드가 `fleet_db_rejoined` + `variant=failed` 하나 — 콘솔이 「대기로 다시 붙지 못함」으로 오도 | `fleet_witness.rs:488-525` · `client/src/locales/ko/fleet.json:99` | 없음 |
| 051 결과 charge_assignments 재시작 | 재시작 뒤 충전 결속 재구성 경로 0 | `fleet_core.rs:766, 3947` | 없음(TASK-170 메모, Done) |
| 035 Am.1 「예외 대기 종결은 사람이」 | 월드 교체 때 `drop_missions_the_world_lost` 가 보유 여부를 보지 않고 cancel | `fleet_core.rs:1666-1671, 1737-1760, 3191-3237` | 없음 |
| 015 §3 「Tick→Actor 명령 손실 불가」 | `cancel_mission` 인터럽트 전송 실패를 `let _` 로 버림 · 교통 Pause 는 Closed 를 조용히 넘김 | `runtime.rs:1703-1716, 1786-1798, 1313-1320, 1069-1071` | 없음 · ✅ #237 TASK-199 S2(교통은 다음 틱에 다시 · 취소 · 리셋은 경고 + 끝난 태스크 보고에서 다시) |
| 015 §10 운영자 일시정지 · 재개 · 수동 경로 입구 | `interrupt_robot` 을 테스트에서만 부름 · REST · WS 입구 없음 | `runtime.rs:1583-1598` · `serve.rs:2702-2770` | 없음 |
| 018 Am. 인터록 모델별 구현 | 로봇 서버가 `PermissiveInterlock` · `at_port_with_load` 채우는 곳 0 · `TeleopBinding::apply` 운영 경로 없음 | `servers/robot/src/main.rs:114-116` · `teleop_interlock.rs:19-29` · `attachment_runtime.rs:459-470` | 없음 |
| 005 Am.#3 BMS 드라이버 계약 · 온도 임계값 | `COMMUNICATION_LOST` 세우는 곳 0 · staleness 없음 · `set_thermal_thresholds` 운영 호출 0 | `ports/probe-device/src/bms/port.rs` · `safety.rs:420` · `safety_thread.rs:42-66` | 없음 |
| 079 D3 「Critical 과 Emergency 구분」 | 고장 축이 둘 다 EmergencyStop 으로 접힘 — BMS · 브레이크 Critical 이 사용자 E-Stop 해제로 풀림 | `core/probe-robot/src/runtime.rs:450-471` · `brake_binding.rs:150-158` | 없음 |
| 055 D4 모순 검출 | conduit 에선 구조적으로 안 울림 · stub · VDA5050 은 모든 fault 에 `fault_without_alarms` | `fleet_core.rs:3330-3365` · vda5050 `mapper.rs:277-282` | 없음 |
| 054 D4 · 079 D6 VDA5050 근사 알람 | 근사 0 | vda5050 `mapper.rs:277-282, 343-349` | 없음(B2 · B54 와 같은 트리거) |
| 038 「선언이 보고를 이긴다 … 대조 필요」 | 다를 때 조용히 덮어씀 · 알람 없음 | `runtime.rs:736-770` | 없음 |
| 038 · 002 Am. `capability_params` | Solution 이 InitFleet 에 빈 맵 | `fleet_client.rs:190-194` | 매칭만 TASK-143 |
| 069 결정 2 적재 자리 수 409 | 검사 없음 | `robot_instances.rs:211-212` | 사실상 고아 |
| 070 · 073 로봇 시뮬레이터 켜기 · 끄기 | 없음 — 시뮬레이션 시작 시 로봇 0대 | `solutions.rs:1308-1330, 1475` | 등재(TASK-129 · MS-006 · B64) |
| 083 D3 · 048 Am.5 크래시 루프 되돌림 = Solution | 에이전트가 아직 스스로 되돌림 · Solution Rollback 호출 0 | `servers/agent/src/control.rs:553-556` | 등재(TASK-197 A2 — 에이전트 쪽을 걷을 때 Solution 호출자를 함께) |
| 048 §3 「전원」 조건 | 배터리 문턱 판정 없음 | `fleet_core.rs:2442-2466, 5401-5423` | 없음 |
| 048 §1 · §7 · §8 Stage 선행 · N대 페이싱 · 카나리 플래그 · 에이전트 자기 업데이트 | 없음 | `sw_operations.rs:441-451` | 없음(설계 문서 「범위 밖」) |
| 080 D3 · D4 시간 역할 재적용 · 정리 | 설정에서 벗어나도 재적용 없음 · 재발견 시 `time_role` 안 지움 · `site_it` 전환 시 되돌리지 않음 | `time_roles.rs:58-60, 196-203` · `agent_discovery.rs:1198-1202` | 없음 |
| 080 D5 「따름인데 붙어 있지 않으면 알람」 | 로그뿐 | `clock_watch.rs:156-174` · `time_roles.rs:281-286` | 화면만 TASK-194 T2 |
| 075 D7 `evasion_space` · `push_chain_finite` | 카탈로그에 줄 자체가 없음 | `gate_catalog.rs:62-86, 93-212` | 엔진만 B15 · TASK-134 |
| 056 매체 변경 → TimescaleDB `history` | 여전히 로컬 `ops_history.sqlite` · 페일오버하면 당일 이력 사라짐 · README 는 동작하는 것처럼 안내 | `bin/serve.rs:346-372, 1389-1431` · `deploy/README.md:177` | 없음 |
| 076 「모든 코드의 ko · en · zh 키」 | `simulation_not_draft` 키 없음 · 게이트 판정 한국어 문장 · OpenAPI 코드 목록 없음 | `simulation_jobs.rs:293` · `useScenario.ts:65, 87` | TASK-192(이 키는 없음) |
| 061 · 063 D1 규약 조직 가시성 | 목록 · 단건 · 복제에 조직 검사 없음 — **ADR-030 D1 과 문서끼리 모순**(정책 판단 필요) | `protocols.rs:517-523` · `ADR-030:95` | 없음 |
| 063 D1 · A1 D8 규약 참조 보호 | 배치 안 된 개체 포트만 가리키는 규약은 지워짐 | `protocols.rs:672-677` · `0062:97-135` | 없음 |
| 063 A1 D12-14 양방향 규약 갈래 단계 오버라이드 | 화면이 공통 앞머리만 그려 갈래 단계를 못 고침 | `equipmentPortList.ts:72-82` · `PortProtocolField.tsx:36` | TASK-182 메모뿐 |
| 066 결과 「꺼진 칸의 임무 배정 제외」 | Fleet 은 `payload_slots` 를 안 읽음 | `servers/fleet` 에 `payload_slots` 0건 | 없음 |
| 020 §4 「Run Bundle = … + 상시 규칙(`OrderPattern`)」 | 라이브용 상시 규칙 엔터티 · 화면 없음 | `OrderPattern` 검색 0건 | 없음 |
| 020 §4 「Draft · Live 모두 번들이라 재현 균일」 | 초안은 월드를 안 보냄 — 관제에 남은 다른 월드 위에서 시뮬레이션 | `fleet_client.rs:467-476, 512-519` | 없음 |
| 020 §3 · 071 「검증 + 전환 원자」 | 검증이 트랜잭션 밖 · 전환 UPDATE 에 `version` 조건 · 행 잠금 없음 — 사이에 들어온 초안 편집이 검증 없이 라이브(코드 읽기만) | `solutions.rs:2253-2276, 2367-2377` | 없음 — ✅ #243 TASK-199 S8(`version` 조건) |
| 068 결정 6 재시작 복원 | 부팅 월드가 있는 Fleet 은 인계 기한이 지나면 오버라이드가 빈 채로 영업 | `runtime.rs:1130-1142` · `bin/serve.rs:1437-1446, 2055-2121` | 없음 |
| 065 작업지시서 핀 | 런타임 소비 0 · Fleet `FetchWorkInstructionPack` unimplemented | `servers/fleet/src/serve.rs:2594-2601` | 없음(B85 는 작업양식만) |

## 3. 영향 낮음

등재되지 않은 것: 075 수동 `POST promotion-gates` 가 호출자 status 를 그대로 저장 · 게이트 포트 검사가 설비 `enabled=false` 를 안 봄 / 020 §6(b) 재핀 때 재검증 없음 · Draft NULL 핀이 최신 판을 따라감 · 콘텐츠 해시 대조 없음 · 은퇴 솔루션 삭제 가드 없음 / 071 D1 문서 표류(`ui_spec.md:83`) / 079 D2 카탈로그 만료 · 조치 칸 · 해시 교환 / 054 D2 `alarm_grade` 클라 소비 0 / 052 D2 채널 라벨 / 039 ⑥ 역방향 확인 큐 / 029 로그아웃 즉시 소켓 끊기 / 015 §7 Dead Reckoning / 014 bundle 크레이트 0 / 038 ⑤ `payload_presence_detection` 소비 0 / 073 · 070 되돌림 트리거 감시 / 040 cargo 면제 재검토 기한 경고(첫 기한 2026-12-01) · SBOM 목록 / 045 npm 라이선스 검사 / 057 콘솔 placeholder 옛 포트 47412 / 080 D3 옮긴 폭 · UDP 123 점검 / 083 D2 자동 되돌림이 `Busy` 를 안 잡음 / 049 로봇별 거부 상세 / 048 Am.4 관제 매니페스트 원본 / 077 ⑥ 버린 건수 / 037 `pack_id` / 036 ⑤ conduit `DispatchRequest` 에 target · parameters 칸 없음(판정 보류 — 확인 필요) / 021 · 033 MissionGroup · CompositeRobot / 022 멀티 플릿 Coordinator / 005 Emergency 자동 복구 / 035 ① 근거 등급 / 007 · 008 · 009 / 030 D5 / 004 §6 / 024 낱말 / 023 / 081 F1 `RequestHandover.pair_id` 소비 0 · F6 알람에 diverged_lsn 없음 · F7 `end_run` 실패 시 리스 유지 · F8 `world_hash` 대조 없음 · F9 옛 주 DB 판정 전제 / 063 규약 쪽 변경 시 참조 포트 재검사 · 라이브 오버레이 조회가 head / 061 D3 종류별 프리셋 제안 / 065 은퇴 솔루션 핀 정리 · 버전 diff / 068 마이그레이션 주석 「robot instance id」 표류.

곁가지: E-Stop · full-stop 때 어태치먼트(리프트)를 멈추는 운영 경로 없음(`AttachmentCommand::EmergencyStop` 송신처 0 — `core/probe-runtime/src/attachment_runtime.rs:275`) · `solution_fleets.rs:393` 영문 문구에 줄 이어쓰기 `\` 누락.

## 4. 빈 가지 없음으로 확인

010 · 016 · 017 · 019 · 025 · 026 · 028 · 029 · 032 · 041 · 042 · 043 · 044 · 049 · 050 · 053 · 059 · 062 · 064 · 072 · 074 · 081(위 F 항목 제외) · 082. 036 · 037 · 039 · 052 · 054 · 066 · 067 · 069 · 070 · 071 · 073 · 075 · 080 은 표에 적은 항목 말고는 확인.

## 5. 확인하지 못한 조항

006 §1.1~§7(예정 서술) · 015 §5 · §9 · §10 · 021 · 022 UI · 033 ⑥ · 035 월드 교체 재현 · 043 활성 잡 1개 · 048 Am.1 · 052 Phase 2 · 064 D3 · 065 D10 · 062 D6 · 020 §2 · 073 결정 1 · 076 D4 · 077 Am.1 동작 · ⑨ · 079 D1 · D7 · 083 해시 재대조 실동작 · `.bat` 이 `cmd.exe` 를 거치는 문제(확신 중간) · 002 · 003 · 004 · 005 Am.#2 · #4 · 010 · 018 · 026 · 028 · 030 · 040 · 042 · 056 D6 · 059 D5 · 실행 거동(route 없이 보낸 task 처리 · 재시작 뒤 충전 이중 예약).
