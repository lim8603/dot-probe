# TASK-170 — Fleet 재시작 영속·복구 + 재커미션

| 항목 | 값 |
|---|---|
| 상태 | **In Progress** — ADR-051 + S0·S1·S2·S3·S4 (#160) + **S3b durable 어댑터 (#165)** · 잔여 = S3 미션 재구성(B2 게이트) · S5 실3프로세스(TASK-067 게이트) |
| 담당 | Forge |
| Milestone | MS-005 + MS-008 |
| Intent | INT-002 · INT-006 · INT-007 |
| 선행 | TASK-066 ④ (종결) |
| ADR | [ADR-051](../03_design_artifacts/adrs/ADR-051_Fleet_Restart_Recovery.md) (Proposed) |
| 설계 노트 | [design_decisions_fleet_restart_recovery.md](../03_design_artifacts/design_decisions_fleet_restart_recovery.md) |

---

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
  ⚠ 오늘 어댑터는 StubAdapter, 실효는 실 vda5050 어댑터(B2).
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
- [x] **S3b — durable 어댑터 (#165).** Master 결정(#165 AskUserQuestion) = **SQLite**. `SqlitePersist`(`persist-sqlite`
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
- [ ] **S5 — host 재조정 + 실 3프로세스 실기동** (TASK-067 도커 게이트).

## 이월 / 유의

- ⚠ **재시작 후 core 완전히 빔** — 미션·오더·바인딩 전부 인메모리. "로봇 보고로 재-바인딩"은 단순 바인딩이 아니라
  애그리거트 재구성을 함의(S3).
- ⚠ **실효는 B2** — vda5050 어댑터를 어느 서버도 안 문다(#150). 그전까지 재-바인딩은 시뮬로만 검증.
- 교통 상태(`routes`/`paused`/`grants`)·`charge_assignments`·`SimClock` 재시작 의미는 런타임 재구축(별도).
- **복수 라이브**(TASK-060/B11)가 이 InitFleet 생명주기 위에서 열린다.

## 참조

- [ADR-051](../03_design_artifacts/adrs/ADR-051_Fleet_Restart_Recovery.md) · [ADR-039](../03_design_artifacts/adrs/ADR-039_Fleet_Data_Reconciliation.md) · [ADR-038]
- 코드 앵커: `fleet_core.rs:384-442,413,421,2247` (`confirm_dispatch`·`reconcile_binding`) · `runtime.rs:280-312,802-820,866` · `session.rs:101-143` · `snapshot.rs:22,90,130` · `serve.rs:782,1042` · `ports/probe-fleet-interface/src/state.rs:145`
