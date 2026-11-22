# 설계 노트 — `conduit` 네이티브 로봇 프로토콜 (VDA5050 강등 · 충실도=Capability)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-052. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> 상태: **탐색 정리(pre-ADR)** — 2026-08-21 #004 논의 산출. 코드 변경 0. 이 노트가 향후 conduit **ADR 의 바탕**이다.
> 관련: ADR-021(L0~L4 레이어링) · ADR-051(재시작 복구·`RecoveryPolicy`) · ADR-038(실행=보고 truth) · ADR-039(플릿 동기 no-op) · ADR-002 Amendment(factsheet=capability 원천) · ADR-001/BR-003(어댑터 계약·sim-agnostic)

---

## 1. 촉발 — 삼각모순

TASK-170(#160) 재시작 복구 작업이 세 원칙이 **동시에 못 선다**는 걸 드러냈다:

| # | 원칙 | 출처 |
|---|------|------|
| ① | 로봇 = 실행 상태의 truth | ADR-038 |
| ② | Fleet 무영속 — 재시작하면 **로봇에게 되묻어** 복구 | ADR-039 / ADR-051 |
| ③ | 로봇으로 가는 **유일 채널 = VDA5050**, 그런데 그게 우리 모델의 **진부분집합** | 실측 |

→ 우리가 truth 를 맡긴 주체(로봇)가, 그 truth 를 **담을 수 없는 채널** 뒤에 있다. 셋을 다 참이라 우기면 모순이고, 실제로 #160 의 `FleetPersist` 가 조용히 **②(무영속)를 포기**해 균형을 깼다. "표현력 비대칭"은 증상이고, 병은 이 삼각모순이었다.

```mermaid
flowchart TB
    A["① 로봇 = 실행 truth<br/>(ADR-038)"]
    B["② 무영속 · 로봇에 되묻어 복구<br/>(ADR-039/051)"]
    C["③ 유일 채널 VDA5050 ⊂ 우리 모델"]
    A --- B --- C --- A
    C -. "truth 를 못 담는 채널 뒤에<br/>truth-소유자를 둠" .-> X["⚡ 모순"]
```

---

## 2. 왜 VDA5050 만 있었나 — L0~L4 레이어링 (ADR-021)

작업 명령 도메인은 VDA5050 3.0 경계 **위**에 L0~L4 로 쌓여 있다. VDA5050 은 **L0 = 맨 아래 경계**다(L1 아님).

| 층 | 이름 | 담는 것 | 로봇이 아나 |
|---|------|---------|:---:|
| **L4** | 원천·클라이언트 | 상위계(MES/WMS)·상시규칙·수동 저작 | ✗ |
| **L3** | 작업정의·워크플로우 | 지시서(Pack)·템플릿·분기 | ✗ |
| **L2** | 조율 | 자원·교통·에너지·**다중로봇 결합** | ✗ |
| **L1** | Mission | 다중스텝 잡(`TaskDag`) | ✗ |
| **L0** | **VDA5050 경계** | 로봇 통신·factsheet·표준 action | ✔ (여기만) |

**가로지름:** Capability & 매칭 · 페이로드 인스턴스 · 에너지.
**캐노니컬 척추:** Order(트리거) → Mission(잡) → Task(스텝).

ADR-021 이 **의식적으로** 정한 원칙: (a) 경계서 VDA5050 과 안 싸운다 (b) 조율을 VDA5050 에 안 욱여넣는다 (c) **포괄 모델 ≠ 포괄 구현**.

**핵심:** L1~L4 는 **로봇으로 가는 와이어가 아니다.** Fleet in-process 도메인일 뿐이고, 로봇 경계에 닿는 순간 전부 L0 로 붕괴한다. 그래서 "왜 VDA5050 만 있나"의 설계상 답 = **L0 이기 때문**이고, 표현력 비대칭은 버그가 아니라 **L0 경계의 정의**였다.

---

## 3. 전송 실측 — L0 만 비-gRPC

실 MQTT 코드는 **vda5050 크레이트 한 곳**뿐. 나머지 머신-투-머신 평면은 **전부 gRPC**.

| 평면 | 전송 |
|------|------|
| **L0 · 로봇↔Fleet** | **MQTT** ← 유일한 비-gRPC (VDA5050 전용) |
| Fleet ↔ Solution | gRPC |
| Solution ↔ agent | gRPC |
| Console/상위계 ↔ Fleet | gRPC (+ `POST /orders` HTTP 브리지) |
| order-sim ↔ Fleet | gRPC |

*(브라우저 엣지(React)는 REST+WS — 사람 경계지 로봇·서비스 평면 아님.)*

→ **MQTT 는 오직 VDA5050 하나를 위해 실려 온 단일목적 전송.** VDA5050 을 강등하면 MQTT 도 함께 강등되고 시스템은 **gRPC 로 균일**해진다.

---

## 4. 해소 — `conduit` : 네이티브 gRPC L0 어댑터

포트 `FleetInterfacePort` 는 **완전 VDA5050-중립**이다. 계약이 전부 Probe 네이티브 타입(`TaskSpec`·`RobotStateUpdated`·`Interrupt`·`Capabilities`)이고 trait 에 `Vda5050` 단어가 없다. 주석은 **이미 gRPC 를 명시**한다(`adapter.rs:87` — *"Real I/O-driven adapters (MQTT, gRPC)…"*).

→ **`conduit`** 을 세 번째 어댑터로 붙인다. VDA5050 을 **버리지 않고** 한 어댑터/**호환 하한선**으로 강등하고, `conduit` 이 **완전 충실도 상한선**이 된다. 원래 의도("VDA5050 을 지원한다")와도 정합.

```mermaid
flowchart TB
    subgraph core["Fleet Core — 전송 무지 (BR-003)"]
        P["FleetInterfacePort<br/>(VDA5050-중립 계약)"]
    end
    P --> V["adapter: vda5050<br/>MQTT · 호환 하한선"]
    P --> C["adapter: conduit ★<br/>gRPC · 완전 충실도 상한선"]
    P --> S["adapter: stub<br/>in-process 시뮬"]
    V --> RV["표준 AGV (3rd-party)"]
    C --> RC["conduit 로봇 (우리/파트너)"]
```

**손실은 두 군데서 난다** — `conduit` 은 절반만 공짜다:

| 손실 지점 | conduit 이 고치나 |
|-----------|:---:|
| VDA5050 전선(flat nodes/edges·선형 sequence) | ✔ 공짜(스키마를 우리가 정함) |
| **포트 경계 `dispatch(task: &TaskSpec)` = 잎 태스크 1개 단위** | ✗ 안 고쳐짐 |

→ conduit 로봇에 L1~L4 충실도(미션 DAG·능력·오더 래퍼)를 실제로 실으려면 **전송만 갈아선 안 되고 포트가 넘기는 것도 넓혀야** 한다(TaskSpec 확장 or 미션/DAG 단위 dispatch). **그게 진짜 설계 몫**, transport 교체는 쉬운 절반.

---

## 5. 프로토콜 구분 메커니즘 — 판정=Capability · 표시=라벨

*"프로토콜을 구분한다"* 안에 질문이 둘 있다:

| 목적 | 메커니즘 | 이유 |
|------|----------|------|
| **결정** (매칭·복구·기능게이트) | **Capability** | core 가 "무슨 와이어냐" 안 묻고 "**뭘 하나**"만 물어야 헥사고날 경계(BR-003/ADR-001) 보존. `if protocol==Vda5050` 를 core 에 넣는 순간 경계가 무너짐. factsheet=capability 원천(ADR-002)이라 **표준 자신의 grain**. |
| **식별/표시** (관제 화면·인벤토리·진단) | **프로토콜 라벨** | 아무도 제어흐름을 분기 안 하는 자리. 정직한 식별이지 판정 입력 아님. |

**Capability 를 한 겹 더 쪼갠다** — flag 로 두지 않기 위해:
- **로봇 능력** (리프트·도킹·DAG 실행) = 로봇 속성
- **채널 충실도** (완전 실행상태 왕복 되나) = **(로봇, 어댑터) 쌍**의 속성

둘 다 어댑터 capability 선언으로 나오되 의미가 다르다. 프로토콜은 사라지고 *능력*과 *충실도*만 남는다.

```mermaid
flowchart LR
    F["리치 기능<br/>(비선형 DAG 미션 등)"] -->|"requires:<br/>dag-execution"| M{매처}
    M -->|"capability 보유"| RC["conduit 로봇 ✔ 배정"]
    M -.->|"capability 없음<br/>(VDA5050 천장)"| RV["VDA5050 로봇 — 안 제공"]
```

---

## 6. 귀결 — 세 실을 묶는다

1. **삼각모순 녹음.** `full-fidelity-state` capability 를 든 로봇은 무영속·로봇복구 성립(②), 없는 로봇(VDA5050)은 `FleetPersist`. **ADR-051 `RecoveryPolicy` 가 수동 토글이 아니라 capability 파생** — 매처가 로봇마다 자동으로 가른다.
2. **포괄 모델 ≠ 포괄 구현(ADR-021 5c)을 런타임으로 확장.** 새 기능이 VDA5050 로봇을 깨뜨리지 않는다 — 그냥 안 제공될 뿐, capability 가 게이트.
3. **제품 서사가 매칭 로직의 귀결이 된다.** VDA5050 = 아무 표준 AGV나 붙는 하한선 · conduit = 완전 해금. *"우리 걸 쓰면 관제를 다 쓴다"* 가 마케팅 문구가 아니라 코드의 귀결.

**정직한 대가:** 모든 리치 기능이 capability 게이트를 선언하며 저작돼야 하고, 관제 UI 가 *"이 로봇은 X 를 못 한다"*를 우아하게 말해야 한다. 이종 플릿을 정직하게 다루는 상시 설계세 — 그러나 옳은 세금.

---

## 7. 확정 결정 (2026-08-21 #004, Master 승인)

1. **스키마 공개** — conduit 은 독점 비밀이 아니라 **공개 초집합**. `.proto` 자체가 공개 스펙 문서(VDA5050 이 JSON 스키마 공개하듯). 포지션 = *secret-better 아니라 openly-more* — 표준과 안 싸우고 개방성 위에 확장. 락인이 아니라 **생태계 플레이**.
2. **스키마 결정 ≠ 프로덕션 전송 결정 (시간축 분리)** — protobuf 계약 + 공개는 전송 무관하게 보존. **프로덕션 전송 = B(MQTT+protobuf) 확정 (#162, ADR-052 §D6)** — Master 현장 사실(폐쇄망·이동로봇 5G/Wi-Fi·고정 이더넷·Class B 서브넷 분기) → 연결 방향(로봇→브로커, IP 변동·서브넷 경계 투명)·VDA5050 선례·rumqttd 내장으로 B. gRPC(A)는 MVP/개발/고정로봇용 유지.
3. **MVP 전송 = gRPC** — MVP tracer 는 우리가 통제하는 스택에서 도니 토폴로지와 무관. tonic·mTLS(`probe-tls`)·툴체인이 이미 있어 마찰 0 · 되돌리기 쌈(전송이 나중에 B로 가도 `.proto` 보존). **MVP 는 프로덕션 전송을 선점하지 않음.**

## 8. Phased 계획

네이티브 프로토콜을 한 번에 다 짓지 않는다 — **축이 존재함을 타입·결정에 박고**(포괄모델≠포괄구현 + 계약조각>메모), MVP 로 **삼각모순을 실증으로 녹인 뒤**, 프로덕션은 현장 사실 위에 얹는다.

### Phase 0 — 얇은 심 (seam) — ✅ **착지 (#162)**
| # | 심 | 성격 | 상태 |
|---|-----|------|------|
| ① | **ADR-052(conduit)** — L0=교체가능 어댑터축 · 충실도=Capability · **스키마 공개** · **프로덕션 전송 유보** · RecoveryPolicy=capability 파생 | 결정 앵커 | ✅ `adrs/ADR-052_*.md` |
| ② | capability 카탈로그에 `full_fidelity_state`(`Grain::Fidelity`)·`dag_execution`·`multi_robot_coupling`(`Grain::Ability`) 상수 + **vda5050 `VDA5050_CEILING` 으로 제외**(천장을 어댑터가 선언) | 타입에 축 실재화 | ✅ `types.rs`·vda5050 `lib.rs` |
| ③ | `recovery_policy_for(&Capabilities) -> RecoveryPolicy` — full_fidelity→UpstreamResubmit·없으면 FleetPersist. 지금은 아무도 안 부름 | 두 ADR 결선 | ✅ `persist.rs` |

> **Phase 0 검증**: port 33 · vda5050 46 · fleet lib 187 · serve 230 · clippy/fmt 0. `Grain` 은 §5 의 능력/충실도 분할을 타입에 박고, 천장은 (로봇,어댑터) 쌍 속성이라 **어댑터가** 선언한다.

### Phase 1 — conduit MVP tracer (gRPC) — ✅ **착지 (#162, TASK-171)**
**증명 목표:** *conduit 로봇이 완전 충실도 상태를 보고 → Fleet 이 재시작 후 로봇 보고만으로 미션 재구성 → `FleetPersist` 없이 복구.* = **삼각모순을 실증으로 녹이는 가장 작은 슬라이스.** ✅ 실증됨.
- ✅ 신설 `probe-fleet-interface-conduit` 크레이트 (**공개 `proto/conduit.proto`** + tonic-build + 어댑터)
- ✅ `ConduitAdapter` = `FleetInterfacePort` 구현 (vda5050·stub 형제) — `full_fidelity_state` 를 실어 VDA5050 이 못 하는 `executing_task` 왕복. 자체 tokio 런타임으로 async gRPC ↔ sync 포트 브리지.
- ✅ `ConduitRobotServer` = loopback 로봇(tonic 서버). tracer 2건: **크레이트** = `executing_task` 실 gRPC 왕복 · **fleet-server** = conduit 보고 → 재시작 코어 `reconcile_binding` 복구 + `recovery_policy_for(caps)=UpstreamResubmit`.

> **Phase 1 검증**: conduit 1 · fleet serve 230 + `conduit_recovery` 1 · clippy/fmt 0 · workspace 컴파일. ⚠ 지금은 tracer 라 adapter 가 자체 런타임 `block_on`(프로덕션은 I/O 전용 스레드 = Phase 2) · dispatch 는 아직 미션 맥락 미탑재(port `dispatch` 확장 = Phase 2, `.proto` 는 자리 보유).

### Phase 2 (진행 중, #162)
- ✅ **매처 게이트 실효 (dag_execution)** — 착수 실사가 밝힌 것: 매처(`RobotView::can_perform`)는 **이미 `required_capabilities` 를 강제**한다. 없던 건 conduit-tier 캡의 배선. **구조가 요구를 선언한다** — `TaskDag::new` 가 비선형(fan-in/out)이면 전 task 에 `dag_execution` 자동 스탬프 → VDA5050 로봇(천장이 제외) 자동 거절 · conduit 로봇 수용. 실 미션은 전부 선형(`plan_missions`)이라 잠재적. `tests/dag_gate.rs`. **= §6.2 "안 깨뜨린다, 그냥 안 제공"을 실효로.**
- ✅ **`recovery_policy_for` 배선 (로봇별 recovery 실효)** — Phase 0 계약조각이 실 저장 경로(`save_now`)에서 호출된다. §6.1 "매처가 로봇마다 자동으로 가른다"를 영속에 실현: full_fidelity 채널 로봇의 바인딩은 스냅샷에서 제외(재시작 후 로봇 재보고로 `reconcile_binding` 자가복구 — ADR-039 와 같은 "낡은 사본 금지"). 오더·미션 DAG 는 전량 영속. VDA5050-tier 로봇 바인딩만 저장.
- ✅ **포트 `dispatch` 확장 (미션 그룹핑)** — §4 "진짜 설계 몫". `TaskSpec.mission_id: Option<Uuid>`(가법·semver 안전) + `with_mission`, `pending_task_spec` 이 미션 루프서 채움, conduit dispatch 가 전선 탑재(VDA5050 매퍼는 안 읽음=천장). 크레이트 tracer 로 미션 그룹핑 왕복 실증.
- ✅ **dispatch 완전 충실도** — `TaskSpec` 에 `depends_on`(DAG fan-in/out)·`mission_source`(verbatim JSON) 추가, conduit dispatch 가 mission_id+depends_on+source 셋 다 전선 탑재(VDA5050 매퍼는 안 읽음=천장). §D2 ✗ 표의 능력·DAG·3계층·미션원본 전부 conduit 이 싣는다. (`Command::Dispatch` 는 `Box<TaskSpec>` 로 박스.)
- ✅ **MQTT+protobuf 전송 실배선 (B2 tracer, #163)** — 전송 = B 확정(§D6)이 코드가 됐다. **워크스페이스 최초의 실 MQTT**(rumqttc 클라 + rumqttd 내장 브로커 dev-dep). `MqttConduitAdapter`(FleetInterfacePort, gRPC `ConduitAdapter`의 형제·**연결 방향 역전** robot→broker) + `MqttConduitRobot`(loopback). 같은 `pb` 프로토콜 페이로드(prost encode/decode) — **전송만 스왑**(§D6). tracer 2건(실 임베디드 브로커): `executing_task` 왕복 · dispatch 완전 충실도(mission_id·depends_on·mission_source) 둘 다 MQTT로 실증. dispatch 빌더 `to_pb_dispatch` 추출(전송-중립 계약, gRPC/MQTT 공유). ⚠ 브로커 배치(내장 vs 별도 프로세스 vs 외부)는 TASK-067서 확정 — rumqttd 는 Fleet 내장 가능(§D6 한계비용 0), 코드는 broker addr 만 바꾸면 됨.
- ✅ **MQTT 앱-레벨 ack (#163)** — dispatch accept/reject 왕복. `DispatchAck.task_id` 상관 필드 추가, ack 토픽 `conduit/{robot}/ack`, 어댑터가 publish 후 task_id 상관해 ack 대기(10s)→`AdapterAck` Accepted/`Rejected{reason}`. 로봇 `rejecting(reason)` 훅. tracer +1(거부 왕복). MQTT dispatch 가 gRPC 와 **동등한 accept/reject fidelity**.
- ✅ **MQTT mTLS (#163, ADR-041)** — 전송 보안. **probe-tls 재사용**(서버들이 쓰는 재료 경로) — rustls 0.23 을 probe-tls·rumqttc·rumqttd 셋 다 공유. `connect_mtls`/`serve_mtls`(`Arc<rustls::ClientConfig>`) — conduit 는 probe-tls 미의존(ClientConfig 만 받음). 함정 2 회피: rumqttc `use-rustls-no-provider`(aws-lc 회피·ring 일원화) · rumqttd `verify-client-cert`(꺼지면 capath 무시=mTLS 무집행). tracer 2: mTLS 왕복 + **무인증서 거부**(실집행 실증).
- ✅ **오더 래퍼 전선 (#163)** — §D2 표의 **마지막 ✗**(external_id·상위 정체). VDA5050 은 `orderId=task_id` 로 오더 래퍼를 뭉갠다. `TaskSpec.external_id` + `OrderManager.external_id_for_mission`(task→mission→오더 역방향 조회) → `pending_task_spec` 태그 → conduit dispatch 가 싣는다(proto `external_id`). **→ §D2 ✗ 전량 conduit 커버**: 능력·DAG·3계층·미션원본·오더래퍼. 남은 ✗ = Task 재할당(fleet 결정·프로토콜 밖).
- ✅ **adapter I/O 전용 스레드 (#163)** — 프로덕션화. `MqttConduitAdapter` 가 멀티스레드 런타임 소유 + caller block_on(tracer 패턴)에서 **단일 전용 I/O 스레드**(current_thread·이벤트 루프 상시 구동)로. 포트 sync 메서드는 채널로만(connect=try_subscribe_many+ready 신호·dispatch=try_publish, block_on 제거) → fleet tick 무블로킹 · 로봇당 스레드 다발 대신 채널당 1 · drop-guard oneshot 으로 깨끗한 종료. gRPC=MVP 유지.
- **잔여**: 실 3프로세스(TASK-067·브로커 배치 내장 vs 별도 결정 동반) · 공개 스키마 배포 형태·파트너 노출. **Phase 2 코어(§D2 충실도 + I/O 스레드)는 닫힘 — 남은 건 실기동.**

> **착수 게이트:** Phase 0~1 범위 Master **승인 완료(#004)**. 코드 착수는 별도 `go` 에서. TASK 편성(신설 vs TASK-170 확장)은 착수 시 확정.

---

## 9. 이름 — `conduit`

`probe-fleet-interface-conduit` (미래 크레이트). `-vda5050` · `-stub` 형제 슬롯.

후보 경합 요약: **spectra**(구조 인코딩 최적이나 유축기·구형 세단 브랜드 충돌) · **conduit**(운반체·공장/Forge 산업 바이브·`bridge`/`gateway`/`relay` 처럼 중개자 함의 없이 엔드포인트로 읽힘) · native/synapse/pulse · flux(InfluxDB 충돌) · Psionic(옛 프로젝트 이름과 겹침 · 인조크·오블리크). **최종 = `conduit`** (Master, 2026-08-21).

---

## 10. 다음
- ✅ **Phase 0 착지 (#162)** — ADR-052 + capability 축(`Grain`·상수 3종·`VDA5050_CEILING`) + `recovery_policy_for`.
- ✅ **Phase 1 착지 (#162, TASK-171 신설)** — `probe-fleet-interface-conduit` + 실 gRPC loopback tracer 2건. **ADR-052 → Accepted.** 삼각모순 실증 해소.
- **다음 = Phase 2** (별도 `go`): ✅ MQTT+protobuf 전송 실배선(B2 tracer, #163) · 포트 `dispatch` 추가 확장(오더 래퍼) · 매처 게이트 집행(✅ 완료) · MQTT 앱-레벨 ack·mTLS · 실 3프로세스(TASK-067) · adapter I/O 전용 스레드 · 공개 스키마 배포 형태.
- ✅ **프로덕션 전송 = B(MQTT+protobuf) 확정 (#162, ADR-052 §D6)** — 현장 사실 제공됨. 실 MQTT 배선은 B2 후속.
- **후속 매듭:** 채널 충실도 선언·측정 방식(Phase 0 은 어댑터 자기선언 `VDA5050_CEILING` 을 택함).
- ✅ **현장 사실 제공됨 (#162)** — 폐쇄망·이동로봇 5G/Wi-Fi·고정 이더넷·Class B 서브넷 → 프로덕션 전송 **B(MQTT+protobuf) 확정**(§D6). 남은 것 = conduit 첫 타깃 로봇(우리 것 vs 3rd-party 채택 유도)은 제품 전략.
- **후속 매듭:** 채널 충실도를 어떻게 선언·측정하나 — 로봇 자가선언(factsheet 확장) vs 어댑터가 자기 종류로 단언.
