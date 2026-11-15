# TASK-171 — `conduit` 네이티브 로봇 프로토콜 (Phase 1 MVP tracer)

| 항목 | 값 |
|---|---|
| 상태 | **Done (#291)** — 남은 것 없음(실 3프로세스 = TASK-067 Done #174 · ADR-052 Accepted #162). 이후 conduit 확장은 TASK-199 · 202 · 203 이 각자 〔닫기 전: **Phase 1 + Phase 2(매처 게이트 · `recovery_policy_for` 배선 · dispatch 완전 충실도 · **MQTT B2 tracer**) 착지 (#162·#163)** — 신설 `probe-fleet-interface-conduit` + 실 gRPC tracer + 비선형 DAG 매처 거절 + full_fidelity 바인딩 영속 제외 + dispatch 완전 충실도 + **MQTT+protobuf 실전송**(rumqttc/rumqttd·연결방향 역전·앱-레벨 ack·**mTLS**·**오더 래퍼 external_id → §D2 ✗ 전량 커버**·**adapter I/O 전용 스레드**·tracer 7). 잔여 Phase 2 = 실3프로세스(TASK-067)〕 |
| 담당 | Forge |
| Milestone | MS-005 + MS-008 |
| Intent | INT-002 · INT-006 · INT-007 |
| 선행 | ADR-052 Phase 0 심 (#162) · ADR-051 D2 (재시작 복구) |
| ADR | [ADR-052](../../03_design_artifacts/adrs/ADR-052_Conduit_Native_Robot_Protocol.md) (Proposed) |
| 설계 노트 | [design_decisions_conduit_native_protocol.md](../../03_design_artifacts/design_notes/design_decisions_conduit_native_protocol.md) §8 Phase 1 |

---

## 배경

ADR-052 Phase 0 (#162)이 conduit 축을 타입·결정에 박았다(`Grain`·상수 3종·`VDA5050_CEILING`·
`recovery_policy_for` — 전부 미호출 계약조각). Phase 1 은 그 축을 **실물 gRPC 왕복으로 실증**한다:
`conduit` 로봇이 **완전 충실도** 실행 상태를 보고하고, Fleet 이 재시작 후 **로봇 보고만으로** 실행을
재구성해 `FleetPersist` 없이 복구되는 것 — **삼각모순을 실증으로 녹이는 가장 작은 슬라이스**.

VDA5050 매퍼는 태스크 1개 = flat Order 1개로 투영해 미션 그룹핑·DAG·오더 래퍼를 전선에서 잃는다
(ADR-051 §D2). conduit 의 dispatch 는 미션 맥락(`mission_id`·`mission_source` verbatim)을 싣고,
state 스트림은 `executing_task`(+`executing_mission`)를 실어 그 손실이 없음을 보인다.

## 슬라이스 (Phase 1)

```mermaid
sequenceDiagram
    participant Core as FleetCore (재시작 후)
    participant Ad as ConduitAdapter<br/>(FleetInterfacePort)
    participant Wire as gRPC (loopback 127.0.0.1:0)
    participant Rob as ConduitRobotServer<br/>(conduit 로봇)
    Ad->>Wire: Dispatch(task_id, mission_id, mission_source)
    Wire->>Rob: 완전 충실도 (VDA5050 이 잃는 것)
    Rob-->>Wire: stream RobotState(executing_task=task_id)
    Wire-->>Ad: RobotStateUpdated{ executing_task }
    Note over Core: 바인딩 소실 (재시작)
    Ad->>Core: reported_task = executing_task
    Core->>Core: begin_tick → reconcile_binding
    Note over Core: recovery_policy_for(caps)=UpstreamResubmit<br/>→ FleetPersist 불요
```

**신설 `probe-fleet-interface-conduit` 크레이트** (vda5050·stub 형제 슬롯):
- `proto/conduit.proto` — **공개 스펙**. `Conduit` 서비스: `Dispatch`(미션 맥락 실음) + `StreamState`(→ stream `RobotState`).
- `build.rs` — tonic-build (server+client).
- `ConduitAdapter` — `FleetInterfacePort` 구현. 자체 tokio 런타임으로 gRPC 왕복을 sync mpsc 로 브리지.
  `capabilities()` 에 `full_fidelity_state` 를 실어 VDA5050 이 못 하는 왕복을 선언.
- `ConduitRobotServer` — loopback 로봇(tonic 서버). Dispatch 를 받고 `executing_task` 를 실은 state 를 스트림.

**Fleet-server tracer** (conduit = serve 옵셔널 dep, stub 형제):
- loopback conduit 로봇 기동 → adapter dispatch → 실 gRPC 로 `executing_task` 수신 → 재시작 코어에
  `reported_task` 로 먹여 `reconcile_binding` 복구 → `recovery_policy_for(caps)==UpstreamResubmit` 단언.

## 범위 밖 (Phase 2+)
- 프로덕션 전송 확정(A 순수 gRPC vs B MQTT+protobuf — 현장 토폴로지 사실) · 포트 `dispatch` 확장(잎→미션/DAG) ·
  매처 게이트 집행(선언만→강제) · MQTT 배선(B2) · 실 3프로세스(TASK-067) · adapter I/O 전용 스레드
  (지금은 tracer 라 자체 런타임 block_on) · 공개 스키마 배포 형태.

## 검증
- 크레이트 자체: 실 gRPC loopback 왕복 테스트(`executing_task` 왕복).
- fleet-server: 재시작 복구 tracer(conduit 보고 → reconcile → 정책 파생).

---

## Phase 2 — 매처 게이트 실효 (dag_execution) (#162, Master 선택)

착수 실사: **매처 게이트 메커니즘은 이미 존재** — `RobotView::can_perform` 이 `required_capabilities.all(|c| robot.has(c))`
를 강제. 없는 건 conduit-tier 캡을 실효시키는 배선. `order_manager::plan_missions` 는 **엄격한 선형 사슬**만 만든다
(각 task 는 `previous` 하나에만 의존) → 실 미션은 전부 선형이라 자동 스탬프는 **잠재적**(비선형 미션 생길 때만 문다).

**구조가 요구를 선언한다** — `TaskDag::new` 가 검증 뒤 `is_nonlinear()`(fan-in: 의존 2+ · fan-out: 피의존 2+)
이면 **모든 task 에 `dag_execution` 자동 스탬프**. VDA5050 `sequenceId` 는 선형만 표현하므로(ADR-051 §D2) 비선형
그래프는 DAG 실행 로봇을 요구한다. `TaskView` 가 `required_capabilities` 를 그대로 실어 매처로 흐르니 **추가 배선 0**.

- `is_nonlinear()` + `TaskDag::new` 자동 스탬프 (`task.rs`).
- 단위 2: 비선형 DAG=전 task 에 dag_execution · 선형 사슬=무스탬프.
- 통합 `tests/dag_gate.rs`: 비선형 미션 → VDA5050 로봇(nav만) **거절** · conduit 로봇(nav+dag_execution) **수용**.
  = "새 기능이 VDA5050 로봇을 안 깨뜨린다, 그냥 안 제공"(설계노트 §6.2)을 **실효로** 증명.

검증 fleet lib **189**(+2) · dag_gate 1 · clippy/fmt 0.

**잔여 Phase 2 (별도 `go`)**: 프로덕션 전송 A/B 확정(⛔ 현장 토폴로지 사실 대기) · 포트 `dispatch` 확장(잎→미션/DAG,
conduit 미션 맥락 전선 탑재) · 매처 게이트 나머지(full_fidelity_state 로 recovery 파생 실효 = `recovery_policy_for` 배선) ·
MQTT B2 · 실3프로세스(TASK-067).

---

## Phase 2 (2) — `recovery_policy_for` 배선 (로봇별 recovery 실효) (#162)

Phase 0 의 `recovery_policy_for` 계약조각이 **실 저장 경로에서 호출**된다. ADR-052 §6.1 *"매처가 로봇마다 자동으로
가른다"* 를 영속에 실현: `save_now(inputs)` 이 로봇별 능력에서 정책을 파생해, **full_fidelity 채널 로봇의 바인딩은
스냅샷에서 제외**한다 — 재시작 후 로봇이 executing_task 를 재보고해 `reconcile_binding` 으로 자가복구(S1/S2·conduit_recovery)
하므로, 영속하면 더 낡은 사본이 된다(기준정보를 안 영속하는 ADR-039 와 같은 논리). **오더·미션 DAG 는 전량 영속**
(로봇 보고는 *어느* 로봇인지만 복구, 그래프는 아님). VDA5050-tier 로봇 바인딩은 그대로 영속(대조 = 기존 rebuild 테스트, nav-only).

- `save_now(&mut self, inputs)` 이 `recovery_policy_for(caps)==UpstreamResubmit` 로봇 ids 를 모아 `task_robot`/`mission_robot` 에서 `retain` 제외.
- 테스트: full_fidelity 로봇 바인딩 **미영속** + 오더·미션 영속 유지. 기존 FleetPersist rebuild(nav-only) 테스트 무영향.

검증 fleet lib **190**(+1) · serve 11 스위트 green · clippy/fmt 0.

**잔여 Phase 2 (별도 `go`)**: 프로덕션 전송 A/B(⛔ 현장 토폴로지 사실 대기) · 포트 `dispatch` 확장(잎→미션/DAG, conduit
미션 맥락 전선 탑재) · MQTT B2 · 실3프로세스(TASK-067) · adapter I/O 전용 스레드.

---

## Phase 2 (3) — 포트 `dispatch` 확장 (미션 그룹핑 전선 탑재) (#162)

설계노트 §4 의 "진짜 설계 몫": 전송 교체는 쉬운 절반, **포트 경계가 잎 태스크 1개만 넘기는 것**이 어려운 절반.
conduit 이 미션 충실도를 실으려면 포트가 넘기는 것을 넓혀야 한다.

- `TaskSpec` 에 **`mission_id: Option<Uuid>`** 추가(가법·serde default·ADR-019 semver 안전) + `with_mission` 빌더.
  VDA5050 Order 는 flat(1 order=1 task, 미션 그룹핑 자리 없음, ADR-051 §D2) — conduit dispatch 는 이를 싣는다.
- **채우는 자리** = `pending_task_spec`(미션 루프 안이라 `mission.id()` 가시) → `task.to_task_spec().with_mission(...)`.
  Task 자신은 미션을 모른다(미션이 DAG 를 소유). charge 태스크는 미션 없음(None).
- conduit `dispatch` 가 `task.mission_id` 를 proto 로 전송(이전엔 빈 문자열). `ConduitRobotServer` 가 수신 미션을 `mission_receiver` 로 노출.
- vda5050 매퍼는 `mission_id` 를 **안 읽는다** — 그게 천장(버그 아님).
- 테스트: conduit dispatch 가 미션 그룹핑을 전선으로 왕복(loopback 로봇 수신 확인).

검증 port 33 · conduit **3**(왕복+미션+복구) · fleet lib 190 · serve green · workspace green · clippy/fmt 0.

**잔여 Phase 2 (별도 `go`)**: 프로덕션 전송 A/B(⛔사실대기) · **mission source(verbatim JSON)·DAG 의존 전선**(포트가 더 넓혀야 — proto 자리 보유) · MQTT B2 · 실3프로세스(TASK-067) · adapter I/O 전용 스레드.

---

## Phase 2 (4) — dispatch 추가 확장: DAG 의존 + verbatim 미션 소스 (완전 충실도) (#162)

§4 "완전 충실도" 마무리 — ADR-051 §D2 표현력 비대칭 표의 남은 ✗ 항목을 dispatch 가 싣는다.

- `TaskSpec` 에 **`depends_on: Vec<Uuid>`**(태스크 DAG 의존 — VDA5050 선형 sequence 가 못 담는 fan-in/out) + **`mission_source: Option<Value>`**(verbatim 미션 JSON) 추가. 가법·serde default·semver 안전 + `with_mission_source` 빌더.
- `depends_on` = `to_task_spec` 이 채움(Task 가 자기 의존 앎). `mission_source` = `pending_task_spec` 이 `mission.spec().source` 에서(Null 아닐 때).
- conduit proto `DispatchRequest.depends_on`(repeated) 추가, 어댑터가 depends_on+mission_source 전송. `ConduitRobotServer` 가 **전체 DispatchRequest 캡처**(`dispatch_receiver`).
- tracer: dispatch 가 mission_id+depends_on(fan-in 2)+verbatim source 셋 다 전선 왕복 확인. vda5050 매퍼는 셋 다 안 읽음=천장.
- **clippy `large_enum_variant`**: TaskSpec 성장으로 `Command::Dispatch` 변형이 224B → `Box<TaskSpec>` 로 박스(관용 수정).

검증 port 33 · conduit **2**(왕복+완전충실도) · fleet lib 190 · serve/workspace green · clippy(workspace)/fmt 0.

**남은 §D2 ✗ 1건**: 오더 래퍼(external_id·상위 정체) 전선 — 미션 소스에 부분 포함되나 명시 미탑재(후속). Task 재할당은 프로토콜 밖(fleet 결정).

**잔여 Phase 2 (별도 `go`)**: 프로덕션 전송 A/B(⛔사실대기) · 오더 래퍼 명시 전선 · MQTT B2 · 실3프로세스(TASK-067) · adapter I/O 전용 스레드.

## Phase 2 (5) — MQTT+protobuf 전송 실배선 (B2 tracer) (#163)

전송 = **B(MQTT+protobuf) 확정**(§D6, #162)이 코드가 됐다. §4 "transport 교체는 쉬운 절반"의 그 절반을 실물로.
**워크스페이스 최초의 실 MQTT** — rumqttc(클라)·rumqttd(내장 브로커)가 그동안 기술스택 예정이었을 뿐 배선 0이었다(vda5050 어댑터도 no-MQTT 초안).

- **의존성**: 워크스페이스에 `rumqttc`(default-features off — plaintext tracer, mTLS 후속) + `rumqttd`. conduit 크레이트: rumqttc = dep, **rumqttd = dev-dep**(tracer 브로커만 — 실배포는 fleet 이 내장).
- **`MqttConduitAdapter`** = `FleetInterfacePort`(gRPC `ConduitAdapter` 의 형제, conduit 크레이트 내). **연결 방향 역전** — gRPC 는 fleet→로봇(로봇=서버, 주소 알아야), MQTT 는 fleet·로봇 **둘 다 브로커로 나가 붙음**(로밍 로봇 IP 변동·서브넷 투명 = §D6 결정타). 토픽 `conduit/{robot}/cmd`(fleet→로봇)·`conduit/{robot}/state`(로봇→fleet). connect 가 subscribe→SubAck 까지 동기 구동(fail-fast + 구독 확립 후 dispatch 라 보고 유실 없음).
- **`MqttConduitRobot`** = loopback 로봇(MQTT). cmd 구독→dispatch 수신 시 DispatchRequest 디코드·기록(watch)·RobotState(executing_task) publish.
- **페이로드 = 같은 `pb` 프로토콜**(prost encode/decode) — **전송만 스왑**(§D6 "어댑터-축=전송"). dispatch 빌더 `to_pb_dispatch` 추출(전송-중립 계약, gRPC/MQTT 공유·gRPC dispatch 도 이걸 씀).
- **tracer 2건**(실 임베디드 rumqttd 브로커, 자유 포트): `executing_task_round_trips_over_mqtt`(왕복) · `dispatch_carries_full_mission_fidelity_over_mqtt`(mission_id·depends_on·verbatim source 셋 다 MQTT 전선 왕복). gRPC tracer 의 MQTT 미러.

검증 conduit **4**(gRPC 2 + MQTT 2) · probe-tests **72**(인벤토리 + **라이선스 tripwire** rumqttc/rumqttd 상용 재라이선싱 호환 green) · workspace `test --no-run` green · clippy/fmt 0.

⚠ **tracer 범위 명시**(memory `declared-is-not-effective`): mTLS(rustls/probe-tls) · adapter I/O 전용 스레드(지금은 자체 런타임 block_on) · 실3프로세스는 **미구현·후속 슬라이스**.

**잔여 Phase 2 (별도 `go`)**: 프로덕션 전송 A(gRPC) 유지 · 오더 래퍼 명시 전선(§D2 남은 ✗ 1건) · MQTT mTLS · 실3프로세스(TASK-067) · adapter I/O 전용 스레드.

## Phase 2 (6) — MQTT 앱-레벨 ack (dispatch accept/reject 왕복) (#163)

B2 tracer 가 미룬 fidelity 갭을 닫는다 — MQTT dispatch 가 "publish 성공=Accepted" 였던 것을 **실 accept/reject 왕복**으로. gRPC 는 `DispatchAck` 를 동기 반환하지만 MQTT 는 fire-and-forget 이라 로봇 거부를 표현 못 했다.

- **proto**: `DispatchAck.task_id`(uuid) 추가 — pub/sub 상관용(가법·semver 안전). gRPC 로봇도 일관성 위해 채움(gRPC 는 동기라 불요).
- **ack 토픽** `conduit/{robot}/ack`(로봇→fleet). 어댑터 connect 가 state+ack `subscribe_many` 함께 구독.
- **어댑터**: forwarding task 가 ack Publish→`ack_rx`(mpsc·`Mutex` Sync). `dispatch` 가 publish 후 `recv_timeout`(10s) 로 **task_id 상관** 대기→Accepted/`Rejected{reason}`·타임아웃→NotConnected.
- **로봇**: `rejecting(reason)` 빌더 — 거부면 ack(accepted=false)+state 미발행, 수용이면 ack(true)+state 발행.
- tracer +1(`dispatch_rejection_returns_over_mqtt`) + 기존 accept 2건이 실 ack 경로 태움.

검증 conduit **5**(gRPC 2 + MQTT 3: 왕복·완전충실도·거부) · workspace `--no-run` green · clippy/fmt 0.

**잔여 Phase 2 (별도 `go`)**: 오더 래퍼 명시 전선(§D2 남은 ✗ 1건) · MQTT mTLS(rustls/probe-tls) · 실3프로세스(TASK-067) · adapter I/O 전용 스레드.

## Phase 2 (7) — MQTT mTLS (전송 보안, ADR-041) (#163)

MQTT 전송에 mTLS 를 얹는다 — **probe-tls 재사용**(서버들이 쓰는 재료 경로 그대로), 새 crypto 배선 0.

- **버전 정합**: rustls 0.23.41 을 probe-tls·rumqttc·rumqttd 셋 다 공유 → `Arc<rustls::ClientConfig>` 를 rumqttc 에 직접 전달.
- **두 함정 회피**: rumqttc `use-rustls`(기본)=aws-lc 강제 → **`use-rustls-no-provider`**(ring 일원화, ADR-041) · rumqttd 클라 인증서 검증은 **`verify-client-cert` feature 뒤**(꺼지면 capath 무시=mTLS 무집행) → dev-dep 에 명시.
- **어댑터/로봇**: `connect_mtls`/`serve_mtls`(tls=`Arc<ClientConfig>`) 래퍼 + `*_inner(tls: Option<…>)`. Some 이면 `set_transport(Transport::tls_with_config(TlsConfiguration::Rustls(tls)))`. **conduit 는 probe-tls 미의존** — ClientConfig 만 받는다(TLS 재료/env 정책은 core 몫).
- **tracer 2건**: mTLS 왕복(probe-tls `issue` 로 PKI 발급→브로커 client CA 요구→로봇/어댑터 인증서 제시) · **무인증서 거부**(`connect_mtls` Err = mTLS 실집행).

검증 conduit **7**(gRPC 2 + MQTT 3 + mTLS 2) · probe-tests 72(라이선스 tripwire — 신규 TLS 전이 의존성 상용호환) · workspace `--no-run` green · clippy/fmt 0.

**잔여 Phase 2 (별도 `go`)**: 오더 래퍼 명시 전선(§D2 남은 ✗ 1건) · 실3프로세스(TASK-067·MQTT 브로커 배치 내장 vs 별도 결정 동반) · adapter I/O 전용 스레드.

## Phase 2 (8) — 오더 래퍼 전선 (§D2 마지막 ✗) (#163)

conduit dispatch 완전 충실도의 마지막 조각. §D2 표의 남은 ✗ = **오더 래퍼(external_id·상위 정체)** — VDA5050 은 `orderId=task_id` 로 오더 래퍼를 뭉갠다. Phase 2 (3)(4)가 mission_id·depends_on·source 를 실었고, 이번이 external_id.

- **실사**: `plan_missions` 는 미션 source 에 내부 `order_id` 는 넣지만 external_id(상위 MES/WMS 정체)는 `OrderManager.OrderRecord.external_id` 에만(미션은 오더 참조 미보유). 매핑 = task→mission→OrderRecord→external_id.
- **포트** `TaskSpec.external_id: Option<String>`(가법)+`with_external_id` · **OrderManager** `external_id_for_mission(MissionId)` · **fleet** `pending_task_spec` 이 태그 · **conduit** proto `DispatchRequest.external_id`(6)+`to_pb_dispatch`. 완전충실도 tracer 2(gRPC+MQTT)에 단언 추가.
- Task/Mission 은 오더 무지 유지(계층 경계) — 값은 OrderManager 역방향 조회.

검증 port 33 · conduit 7 · fleet lib 190 · fleet serve 233(DB) · clippy/fmt 0 · workspace green.

**→ §D2 ✗ 전량 conduit 이 싣는다**: 능력(매처 게이트)·DAG(depends_on)·3계층(mission_id)·미션원본(mission_source)·오더래퍼(external_id). 남은 ✗ = Task 재할당(fleet 결정, 프로토콜 밖).

**잔여 Phase 2 (별도 `go`)**: 실3프로세스(TASK-067·MQTT 브로커 배치 내장 vs 별도 결정 동반) · adapter I/O 전용 스레드.

## Phase 2 (9) — adapter I/O 전용 스레드 (프로덕션화) (#163)

tracer 패턴(어댑터가 멀티스레드 런타임 소유 + caller 스레드 block_on)을 프로덕션 자세로. `MqttConduitAdapter` 만(gRPC=MVP/dev 유지).

- **문제**: 어댑터가 `new_multi_thread` 런타임 소유 · `connect`/`dispatch` 가 caller 스레드 block_on → 로봇 多면 런타임 워커 다발 + 포트 sync 메서드가 fleet tick 을 I/O 에 묶음.
- **해소**: MQTT I/O 를 **단일 전용 스레드**(`conduit-mqtt-{robot}`·current_thread)로 상시 구동. 포트 메서드는 채널로만: `connect`=`try_subscribe_many`+ready 신호 대기(fail-fast) · `dispatch`=`try_publish`(block_on 제거)+ack 대기. **깨끗한 종료**=drop-guard oneshot + `select!`(재접속 스핀 잔류 방지). 런타임 소유 제거.

검증 conduit **7**(변경 없이 전부 통과 — 동작 동일, 배선만 프로덕션화) · clippy/fmt 0.

**잔여 Phase 2 (별도 `go`)**: 실3프로세스(TASK-067·MQTT 브로커 배치 내장 vs 별도 결정 동반). — conduit dispatch 완전 충실도(§D2 ✗ 전량) + adapter I/O 스레드 완료로 Phase 2 코어는 닫힘, 남은 건 실기동.
