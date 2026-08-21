# TASK-170 — Fleet 재시작 영속·복구 + 재커미션

| 항목 | 값 |
|---|---|
| 상태 | **In Progress** — ADR-051 + S0·S1·S2 (#160) |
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
- [ ] **S3 — 애그리거트 재구성.** 재시작 후 core 는 완전히 비므로 바인딩만으론 부족 — 로봇 보고(vda5050 state)에서
  오더/미션을 재구성. ⚠ **실효는 실어댑터 B2 에 묶임.**
- [ ] **S4 — D1 정책 토글.** `UpstreamResubmit`↔`FleetPersist` 관제 설정 + `FleetPersist` 의 durable 기반
  (WAL/SQLite/Redis 미정) + 크래시 일관성.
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
