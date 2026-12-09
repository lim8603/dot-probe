# TASK-170 — Fleet 재시작 영속·복구 + 재커미션

| 항목 | 값 |
|---|---|
| 상태 | **Done — S0~S5 + ㉮ + ㉯ 전부 완료 (#160·#165·#175·#176)** — ADR-051 완전 실증. ㉯ = live conduit-robot 이 인플라이트 프론티어를 재-발화하고 Fleet 이 재배차 없이 이어받는 루프까지 실 mTLS 3서버 스택 관통. |
| 담당 | Forge |
| Milestone | MS-005 + MS-008 |
| Intent | INT-002 · INT-006 · INT-007 |
| 선행 | TASK-066 ④ (종결) |
| ADR | [ADR-051](../../03_design_artifacts/adrs/ADR-051_Fleet_Restart_Recovery.md) (Proposed) |
| 설계 노트 | [design_decisions_fleet_restart_recovery.md](../../03_design_artifacts/design_notes/design_decisions_fleet_restart_recovery.md) |

---


> **#545 번호 다시 매김 — 끝난 조각까지(Master 「이미 지나간것도 고쳐놓고」)** — 옛 S3b = **S6**. 커밋 메시지 · 세션 로그 · 리뷰 · 요청서는 옛 이름 그대로다(기록).

## 배경

TASK-066 ④ 착수 실사가 ④="플릿 재시작 생존"임을 드러냈다. Fleet 은 **전부 인메모리**라(디스크·DB SSOT 0)
재시작 시 오더 원장·미션 DAG·`mission_robot`/`task_robot` 바인딩·로스터·로봇 스냅샷이 전부 소실된다. ④ 는
가장 작은 것(`fleet-epoch` 재시작 신호 + order-sim 고아 정리)만 냈고, **"Fleet 은 어디까지 기억하고 로봇에게
되묻나"** 를 이 Task 로 넘겼다.

## 이음새 (ADR-051)

재시작 시 잃는 상태를 **truth-소유자로 가른다**:

- **① 기준정보** (로스터·월드·템플릿·기한) — 선언이 truth. **이미 복구된다**: InitFleet 멱등 + SyncFleet 해시
  no-op(ADR-039:155 "재동기화 공짜"). 새 작업 없음.
- **② 로봇 실행 상태·바인딩** — 로봇이 truth. 아키텍처가 이미 push-drain. **로봇 보고로 재-바인딩**(D2).
  ✅ 실효 = **conduit-robot 재-발화**(#176 실증). 실 vda5050 어댑터는 별도 Task — VDA5050 은 미션 진행도를 프로토콜상 못 실어 이어받기가 바인딩 레벨에 그치므로, D2 이어받기 실증엔 conduit 이 유효 경로다.
- **③ 배차 전 큐 오더** — 되물을 로봇 없음. **관제가 복구 정책을 고른다**(D1).

## Master 결정 (#160)

| | 결정 |
|---|---|
| **D1** 큐 오더 | **둘 다 관제 옵션** — `UpstreamResubmit`(상위 재발행, 기본 제안) ↔ `FleetPersist`(Fleet 최소 영속) |
| **D2** 바인딩 | **로봇 보고로 재-바인딩** — 보고 state 가 실행 id 를 실어 재접속 스냅샷만으로 재구성 |
| **D3** 범위 | 이 세션 = **ADR 초안 + tracer 슬라이스** |

## 슬라이스

- [x] **S0 — 이음새 확정 + 재구성 primitive (#160).** ADR-051 Proposed + 설계 노트. `FleetCore::reconcile_binding`
  (task→robot 재구성, **갭만 채우고 절대 안 옮김** · idempotent) + 테스트 `a_robot_report_reconstructs_a_lost_binding`.
  커밋 `bf90b00`. 검증 fleet lib **182** · clippy/fmt/serve-check 0.
- [x] **S1 — 재구성 배선 (#160, `2a9b05a`).** `RobotInput` += `reported_task`, 두 틱 경로(FleetRuntime::tick
  via `robot_states()` · FleetServer::tick)가 `snapshot.current_task` 로 채움, `begin_tick` 이 **fleet 이 아직 든
  task** 에 대해 `reconcile_binding` 호출(모르는 task 는 S3 애그리거트 문제). 테스트 `begin_tick_reconstructs_a_binding_from_a_robot_report`.
- [x] **S2 — 보고 계약 (#160, `2a9b05a`).** `RobotStateUpdated` += `executing_task`(serde default — **파급은 16곳이
  아니라 1곳**, 모든 기존 사이트가 `new()` 경유라 vda5050 매퍼 리터럴 하나만) → `apply_state` 가 `current_task` 를
  **갭일 때만** 채움(이벤트-known 안 덮음·누락으로 안 지움). **vda5050 매퍼가 `state.orderId`→task uuid 실매핑**
  (배차가 `order_id=task_id.to_string()` 세우므로 왕복 성립 · 빈값/비-uuid→None). 테스트 = fold 3케이스 + orderId 왕복 3케이스.
  ⚠ **재시작 후 full 복구는 S3 대기** — core 가 비면 미션이 없어 `begin_tick` 가드가 막는다(재접속·미션 보존 시엔 지금 발화).
- [x] **S3+S4 — 복구 정책 + 영속 seam (#160, `5c54ac4`).** ⚠ **전제 정정**: 로봇 보고는 **바인딩(task id)만** 주고
  **오더 애그리거트(origin·dest·payload)는 로봇이 모른다** → 진행 중 오더 **완전 복구 = 영속(FleetPersist) 일**이지
  로봇-보고 일이 아니다. 그래서 S3("로봇으로 재구성")은 실은 "**store 에서 reload → S1/S2 rebind**"이고, S3·S4 는
  **한 seam**이다. 구현(Master #160 = 포트 seam + 인메모리 스텁): `RecoveryPolicy{UpstreamResubmit(기본·무상태),
  FleetPersist}` + `PersistPort`(save/load) + `FleetPersistSnapshot`(오더+미션+바인딩 · **기준정보는 제외** —
  InitFleet/SyncFleet 로 돌아옴) + `FleetCore::with_persistence`/`restore`(startup)/`save_now`(매 틱 끝) +
  `InMemoryPersist` 스텁(`Arc<Mutex>` 공유, 프로세스 내 rebuild 는 견디나 실 재시작은 아님). 테스트 = ledger
  round-trip(오더·미션·바인딩 복구) + UpstreamResubmit 무저장. 검증 fleet lib **185**·serve **228**·clippy/fmt/workspace 0.
- [x] **S6 — durable 어댑터 (#165).** Master 결정(#165 AskUserQuestion) = **SQLite**. `SqlitePersist`(`persist-sqlite`
  feature·`serve` 가 활성화) 를 `PersistPort` 뒤에 drop-in — 스냅샷 전체를 단일-행 테이블 JSON blob 으로(정규화 안 함:
  fleet 은 통째로 원자 재적재하고 슬라이스 질의 안 함 → 행-당-오더는 필드 늘 때마다 마이그레이션만 부름), **WAL 모드**로
  크래시 일관성(반쯤 쓰인 스냅샷 안 읽힘). rusqlite `bundled`(시스템 libsqlite3 불요) — `probe-maintenance-sqlite` 선례.
  ⚠ **fleet lib 순수성 유지**: rusqlite optional + feature-gate → 기본 lib 은 DB 의존 0 으로 빌드(어댑터는 서버 크레이트 안
  feature-gate, 별도 크레이트 아님 = `PersistPort` 가 `ports/` 아닌 fleet 서버 안이라 역의존 회피). 직렬화 배선: `OrderRecord`
  +`FleetPersistSnapshot` 에 serde 파생(나머지 — `Order`·`Mission`·모든 id — 이미 serde). `#[serde(default)]` 로 옛 원장 하위호환.
  serve 배선: `FleetRuntime::set_persistence`/`restore` pass-through + `wire_persistence`(`FLEET_PERSIST_PATH` 있으면
  `FleetPersist`+`SqlitePersist`, 없으면 기본 `UpstreamResubmit` stateless) 를 order intake 전에 호출. **실 바이너리 실행
  검증**(verify-by-running): fleet-serve #1 store 생성 → #2 동일 파일 재개 → 배너 왕복 · 무경로 = stateless 배너.
  검증 = persist 실파일 왕복 tracer 2 · fleet lib **190**(default, DB 의존 0) · serve **235**(+2) · clippy(serve)/fmt 0.
  ⚠ **UpstreamResubmit 에서 진행 중 오더는 설계상 fleet-복구 불가**(로봇이 물리 작업 완료·상위가 큐만 재발행) — 갭 아니라 결정.
  ⚠ **실 오더 왕복 복구**(process #1 오더 접수 → kill → #2 restored>0)는 gRPC+certs 필요 = **S5/TASK-067 게이트** — 이번 슬라이스는
  어댑터 durability + startup 배선까지.
- [x] **S3 — 미션 재구성 (로봇 보고에 명시 진행도) (#165).** Master 결정(#165 AskUserQuestion) = **명시(계약 확장)**, 추론 아님.
  S1/S2 는 **바인딩만**·**Fleet 이 아직 든 task 만** 재구성했다. S3 는 로봇이 든 실행 진실을 싣는다: **실행 중 미션 + 이미 끝낸 태스크들**.
  계약: `RobotStateUpdated` += `executing_mission`+`completed_tasks`, conduit `RobotState` += `completed_tasks`(`executing_mission` 은
  전선엔 있었으나 `from_pb_state` 가 버렸다 — 이제 매핑). `RobotInput` 이 snapshot 경유로 `begin_tick` 에 전달 → `reconcile_mission_progress`:
  끝낸 태스크는 `Completed` 강제(후속 태스크 배차·재실행 방지) · 실행 중 태스크는 `InProgress` 핀(재배차 안 함·이후 실 `TaskCompleted` 유효).
  **명시 목록이 fan-in 을 산다** — 실행 태스크만으론 어느 병렬 leg 이 끝났는지 못 말한다. `Task::reconcile_state`(FSM 우회, 로봇=복구 진실).
  전방향·갭필: 절대 미완료로 되돌리지 않음·live 바인딩 안 옮김·Fleet 이 안 든 미션 무시(업스트림 재발행 = 범위 밖). 평시 무동작(빈 목록).
  **VDA5050 은 둘 다 못 실음**(미션 개념 없음·nodeStates 소멸) → 손실 채널이 FleetPersist 로 기우는 이유(ADR-051 D2). 검증 = fan-in
  코어 유닛 + **conduit 실 gRPC 왕복**(executing_mission+completed_tasks 전선 왕복·프론티어 전진·in-progress leg 재배차 안 함). fleet lib **191**·serve **236**·conduit **7**·conduit_recovery **2**·clippy/fmt 0.
- [x] **S5 — 실 프로세스 재시작 = 인플라이트 오더 복구 실증 (#165).** order-sim(밀집 스케줄) → **실 gRPC** → Fleet admit → 인플라이트 →
  **Fleet 만 kill(mid-flight) → 재시작(동일 `FLEET_PERSIST_PATH`)** → 배너 **"restored 12 orders, 12 missions"**(Fleet #1 배너 = restored 0, 신선 store).
  2프로세스·plaintext·**도커/Solution 불요**(order-sim 은 DB 불요·Fleet Redis 옵션). `run-local-stack.ps1` 에 `FLEET_PERSIST_PATH` 배선
  (출하 3서버 스택도 이제 영속). ⚠ **범위**: 실 오더 durable **복구**를 실 프로세스 kill/restart 로 실증. **전 mTLS+도커+Solution 3서버 드릴**은
  스크립트에 배선됐으나 실행은 TASK-067 도커 환경 · **live 로봇이 복구된 인플라이트 태스크를 이어받는 루프**는 S3 tracer(유닛+conduit 왕복)로 커버(라이브 재실행 안 함).
- [x] **㉮ — 전 mTLS + 도커 3서버 복구 드릴 실증 (#175).** TASK-067 종결(#174)로 도커 환경 게이트가 열려 실행. `run-local-stack.ps1`(mTLS 기본)으로 solution/fleet/order-sim 3프로세스 기동
  (Fleet `mutual=true`·gRPC https) → order-sim 상위 push 로 인플라이트 축적(kill 직전 189) → **Fleet 만 mid-flight kill → 동일 `FLEET_PERSIST_PATH` 재시작** → 배너 **`restored 136 orders, 140 missions`**.
  복구 후 시스템 처리 지속(OrderCompleted 0→9·TaskCompleted 39·상위 mTLS 재연결 err 0). Redis event stream 은 재시작 시 새 epoch(관측/rewind 용 = 런타임 재구축, ADR-051), 복구 대상 원장·미션·바인딩은
  SQLite persist 가 든다. **재현 배선**: `run-local-stack.ps1 -RestartFleet`(SSOT `Get-FleetEnv` 로 기동/재시작 env 공유 = drift 0 · Solution/order-sim 무영향) — 검증에서 fleet pid 교체 + `restored 176 orders, 187 missions` + stack.pids 정확 갱신.
  ⚠ **잔여 = live 로봇 이어받기 루프뿐**(non-conduit stub 로봇은 재시작 후 복구 미션을 재배차받아 완료까지 처리 — D2 "같은 로봇이 중단 지점 이어받기"의 실효는 ㉯ 에서 conduit-robot 으로 실증).

- [x] **㉯ — live conduit-robot 이어받기 루프 실증 (#176).** ㉮ 는 Fleet 재시작 후 persistence 복구(restored N)까지 봤고, ㉯ 는 그 위에서 **로봇이 인플라이트 프론티어를 재-발화 → Fleet 이 재배차 없이 이어받기**를 실 스택으로 닫는다.
  **실사로 게이트 정정**: TASK 문서가 게이트로 적던 "실 vda5050 어댑터 B2"는 이어받기의 유효 경로가 아니었다 — fleet 소비 seam(`reconcile_binding`/`reconcile_mission_progress`)은 어댑터-중립·이미 Done, gap 은 **MQTT 로봇이 재접속 시 idle 로 재-announce** 하던 것(`MqttConduitRobot` ConnAck arm)뿐. gRPC `ConduitRobotServer::report_recovery` 가 이미 형제 레퍼런스.
  **구현**(conduit 크레이트): `Frontier`(executing_task·executing_mission·completed_tasks) + `Frontier::advance`(같은 미션=이전 task 를 finished leg 로·새 미션=리셋). `MqttConduitRobot` 이 프론티어 보유 + **ConnAck 재접속 arm 을 idle → 현 프론티어 재-발화로 교체**(report_recovery 의 MQTT 형제) + `executing(task,mission,completed)` 빌더. `conduit-robot` 바이너리 `CONDUIT_ROBOT_EXECUTING_*` env(재현 결정론화). `robot_state()` 헬퍼가 프론티어 전부 싣도록 확장.
  **검증**: conduit 크레이트 **10/0**(신규 2 = seed 프론티어 재접속 왕복·dispatch 프론티어 전진)·clippy(expect_used→`PoisonError::into_inner`·too_many_lines→`advance` 추출)/fmt 0. **실 mTLS 3서버 스택 verify-by-running**: `-Conduit` 기동 → 로봇 dispatch(`e597f265`/mission `87f0c2a5`) executing → **Fleet 만 kill/restart** → 배너 `restored 161 orders, 187 missions` → 로봇 ~1s 재연결 → **30초간 재배차 0 = 이어받기**(idle 재announce 였다면 유일 로봇에 DEMO_PATROL 이 재배차했을 것).
  **스크립트 함정 구조로 차단**: `-RestartFleet` 를 `-Conduit` 없이 주면 재시작 fleet 이 임베디드 브로커를 안 띄워 로봇 재연결 불가였다(첫 드릴이 90초 무재연결로 물림). `-RestartFleet` 가 `stack.pids` 의 conduit-robot 줄을 감지해 브로커를 자동 유지하도록 수정 → `-RestartFleet` 단독 재검증 통과(로봇 ~2s 재연결·브로커 유지).

## 이월 / 유의

- ⚠ **재시작 후 core 완전히 빔** — 미션·오더·바인딩 전부 인메모리. "로봇 보고로 재-바인딩"은 단순 바인딩이 아니라
  애그리거트 재구성을 함의(S3).
- ✅ **실효 실증(#176)** — conduit-robot 재-발화로 live 이어받기가 실 mTLS 3서버에서 관통. vda5050 실어댑터는 별도 Task 로 분리(어느 서버도 안 뭄·미션 진행도는 VDA5050 프로토콜상 불가라 바인딩 레벨만 — TASK-170 이어받기 실증엔 conduit 로 충분).
- 교통 상태(`routes`/`paused`/`grants`)·`charge_assignments`·`SimClock` 재시작 의미는 런타임 재구축(별도).
- **복수 라이브**(TASK-060/B11)가 이 InitFleet 생명주기 위에서 열린다.

## 참조

- [ADR-051](../../03_design_artifacts/adrs/ADR-051_Fleet_Restart_Recovery.md) · [ADR-039](../../03_design_artifacts/adrs/ADR-039_Fleet_Data_Reconciliation.md) · [ADR-038]
- 코드 앵커: `fleet_core.rs:384-442,413,421,2247` (`confirm_dispatch`·`reconcile_binding`) · `runtime.rs:280-312,802-820,866` · `session.rs:101-143` · `snapshot.rs:22,90,130` · `serve.rs:782,1042` · `ports/probe-fleet-interface/src/state.rs:145`
