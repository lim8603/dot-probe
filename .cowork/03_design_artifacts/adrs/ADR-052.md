# ADR-052 — `conduit` 네이티브 로봇 프로토콜: L0 는 교체 가능한 어댑터축, 충실도는 Capability, VDA5050 은 호환 하한선

## ADR ID
`ADR-052`

## 제목
로봇↔Fleet 명령 채널의 실 프로토콜(L0)을 **하나로 고정하지 않고 교체 가능한 어댑터축**으로 둔다:
**VDA5050 = 아무 표준 AGV나 붙는 호환 하한선** · **`conduit`(네이티브 gRPC) = 완전 충실도 상한선**.
어느 채널을 무느냐로 core 가 분기하지 않는다 — 채널이 **Capability** 로 자신의 충실도를 선언하고,
core 는 *"무슨 와이어냐"* 가 아니라 *"뭘 할 수 있나"* 만 물어 헥사고날 경계(BR-003/ADR-001)를 지킨다.
`.proto` 는 **공개 스펙**, **프로덕션 전송(순수 gRPC vs MQTT+protobuf)은 유보**, MVP 전송은 gRPC.

## 상태
**#253 개정 → [ADR-085](ADR-085_Equipment_Protocol_Execution.md) D3 · D9** — `DispatchRequest` 에 `target`(타입 있는 바인딩) · `equipment` 블록(풀린 규약 포함) · 끝 보고에 구조화된 실패.

**Accepted (#162)** — Phase 0 심 + Phase 1 MVP tracer 착지.
**Phase 0**: ① 이 ADR · ② capability 카탈로그에 `full_fidelity_state`(Grain::Fidelity)·
`dag_execution`·`multi_robot_coupling`(Grain::Ability) 상수 + vda5050 어댑터가 `VDA5050_CEILING` 으로 셋을
제외(천장 선언) · ③ `recovery_policy_for(&Capabilities) -> RecoveryPolicy` 계약조각(미호출).
**Phase 1 (TASK-171)**: 신설 `probe-fleet-interface-conduit`(공개 `.proto` + tonic) — `ConduitAdapter`
(FleetInterfacePort 형제, `full_fidelity_state` 실음) + `ConduitRobotServer`(loopback 로봇). **실 gRPC 왕복
tracer 2건**: conduit 로봇이 `executing_task`(완전 충실도)를 보고 → 재시작 fleet 이 `reconcile_binding` 으로
그 보고만으로 복구 · `recovery_policy_for(caps)=UpstreamResubmit`(FleetPersist 불요). **= 삼각모순 실증 해소.**
**Accepted 근거**: Phase 1 tracer 가 핵심 주장(완전 충실도 왕복이 무영속 복구를 성립시킨다)을 실물로 증명.
프로덕션 전송은 이 ADR 이 애초에 유보·Phase 2 범위라 Accepted 의 블로커 아님.
**Phase 2 진행 (TASK-171, #162)**: §6.2 매처 게이트 **실효** — `TaskDag::new` 가 비선형(fan-in/out) DAG 에
`dag_execution` 을 자동 스탬프해 기존 매처(`can_perform`)가 VDA5050 로봇을 거절(천장이 문다)·conduit 로봇 수용.
잔여 = 프로덕션 전송(⛔ 사실 대기)·port dispatch 확장·`recovery_policy_for` 배선·MQTT B2·실3프로세스.

**개정 색인** — Amendment 1 – 3(이 문서 아래쪽의 절). 개정이 본문 결정을 바꾼 자리는 그 줄의 표지와 개정 절을 따른다.

## 날짜
2026-08-22

---

## ADR 필요성 판단

- [x] **제약**: 로봇↔Fleet 실 프로토콜 어댑터는 **VDA5050 유일**(`-vda5050`, `-stub`(시뮬)). 그마저 어느 서버도
  아직 안 문다(B2 미배선). VDA5050 은 표준 AGV 상호운용의 하한선이지 **Probe 미션 모델의 초집합이 아니다** —
  ADR-051 §D2 가 구조 실측으로 **(미션+태스크) ⊃ VDA5050** 을 확인했다(DAG 의존·3계층·미션 원본·오더 래퍼가
  전선에서 소실).
- [x] **번복 방지**: *"왜 그냥 VDA5050 만 쓰지 않나"* 를 반드시 묻는다. 답 = **삼각모순.**
  ① 로봇 = 실행 truth(ADR-038) · ② Fleet 무영속·로봇에 되물어 복구(ADR-039/051) · ③ 로봇 유일 채널
  VDA5050 ⊂ 우리 모델. → truth 를 맡긴 로봇이 그 truth 를 **담을 수 없는 채널** 뒤에 있다. #160 `FleetPersist`
  가 조용히 ②를 포기해 균형을 깼다. 네이티브 채널이 truth 를 온전히 실으면 ②가 다시 성립한다.
  *"왜 별도 프로토콜인가, VDA5050 확장이 아니라"* → 표준과 싸우지 않는다. VDA5050 은 하한선으로 **보존**하고
  그 위에 **개방된 초집합**을 얹는다(secret-better 아니라 openly-more).
- [x] **경계**: 이 ADR 은 **축의 존재와 구분 메커니즘**을 박는다. **프로덕션 전송 확정**(A 순수 gRPC vs
  B MQTT+protobuf — 현장 토폴로지 사실 필요) · 포트 `dispatch` 확장(잎→미션/DAG) · **매처 게이트 집행**
  (선언만→강제) · MQTT 배선(B2) · 실 3프로세스(TASK-067) · 공개 스키마 배포 형태는 **이 ADR 밖**(Phase 2+).
- [x] **계약**: 신규 = ⓐ capability 상수 3종 + `Grain`(로봇 능력 / 채널 충실도) ⓑ `VDA5050_CEILING`
  (어댑터가 못 싣는 capability 선언) ⓒ `recovery_policy_for` 파생 함수. Phase 0 은 셋 다 **아무도 안 부른다** —
  타입·결정에 축을 박고(포괄 모델 ≠ 포괄 구현, ADR-021 5c), 집행은 뒤로 미룬다.

---

## Context (맥락)

#160 이 Fleet 재시작 복구(TASK-170/ADR-051)를 짜면서 **표현력 비대칭**을 드러냈다: 로봇이 든 VDA5050 투영으로는
**실행 코어만** 복구되고, Probe 고유 미션/태스크 세부는 `FleetPersist` 가 들어야 한다. 그 순간 ADR-039 의
*"복구는 공짜"*(무영속)가 로봇마다 성립하지 않는다 — **채널의 충실도에 달렸다.**

L0~L4 레이어링(ADR-021)에서 로봇으로 가는 와이어는 **L0 하나뿐**이고, 실 MQTT 코드는 **vda5050 크레이트 한
곳뿐**이다. 나머지 M2M 평면(Fleet↔Solution·Solution↔agent·Console↔Fleet·order-sim↔Fleet)은 **전부 gRPC**다.
즉 비-gRPC 는 L0 뿐이고, MQTT 는 VDA5050 전용 단일목적 전송이다. 포트 `FleetInterfacePort` 는 이미
**완전 VDA5050-중립**(trait 에 vda5050 타입 0)이라, **네이티브 gRPC L0 어댑터를 형제로 추가**하는 데 코어
변경이 필요 없다.

```mermaid
flowchart LR
    C["FleetCore<br/>(VDA5050-중립)"] --> P["FleetInterfacePort"]
    P --> A1["-vda5050<br/>(호환 하한선)"]
    P --> A2["-conduit<br/>(완전 충실도 상한선)"]
    P -.-> A3["-stub (시뮬)"]
    A1 -->|"full_fidelity_state 없음<br/>(VDA5050_CEILING)"| R1["표준 AGV"]
    A2 -->|"full_fidelity_state 있음"| R2["Probe 로봇"]
```

---

## Decision (결정)

### D1 — L0 는 교체 가능한 어댑터축, VDA5050 은 강등이 아니라 재배치

VDA5050 은 버리지 않는다 — **한 어댑터/호환 하한선**으로 자리를 옮긴다. `conduit` 은 완전 충실도 상한선.
"우리 걸 쓰면 관제를 다 쓴다" 가 마케팅 문구가 아니라 **매칭 로직의 귀결**이 된다.

### D2 — 판정 = Capability, 표시 = 프로토콜 라벨

*"프로토콜을 구분한다"* 안에 질문이 둘이다:

| 목적 | 메커니즘 | 이유 |
|------|----------|------|
| **결정**(매칭·복구·기능 게이트) | **Capability** | core 에 `if protocol == Vda5050` 를 넣는 순간 헥사고날 경계가 무너진다. factsheet = capability 원천(ADR-002)이라 **표준 자신의 grain**. |
| **식별/표시**(관제 화면·인벤토리·진단) | **프로토콜 라벨** | 아무도 제어흐름을 분기 안 하는 자리. 정직한 식별이지 판정 입력 아님. |

### D3 — Capability 를 한 겹 더 쪼갠다 (`Grain`) — flag 로 두지 않기 위해

- **로봇 능력**(`Grain::Ability`) = 리프트·도킹·DAG 실행 = **로봇** 속성
- **채널 충실도**(`Grain::Fidelity`) = 완전 실행상태 왕복 되나 = **(로봇, 어댑터) 쌍** 속성

프로토콜은 사라지고 *능력*과 *충실도*만 남는다. Phase 0 카탈로그: `full_fidelity_state` = Fidelity ·
`dag_execution` · `multi_robot_coupling` = Ability. VDA5050 어댑터는 `VDA5050_CEILING` 으로 셋 다 못 실음을
**어댑터 자신이 선언**(채널 충실도는 (로봇,어댑터) 쌍 속성이므로 어댑터가 단언하는 게 옳다).

### D4 — `RecoveryPolicy` 는 capability 파생 (ADR-051 결선)

수동 토글이 아니다. `recovery_policy_for(&Capabilities)`:
- `full_fidelity_state` **보유** → `UpstreamResubmit`(로봇이 완전 truth 를 들어 무영속 복구 성립 — 삼각모순 ②)
- **미보유**(VDA5050) → `FleetPersist`(손실 투영이라 로봇 보고로 완전 복구 불가)

Phase 0 은 계약조각(미호출). 매처가 로봇마다 자동으로 가르는 집행은 Phase 2.

### D5 — 스키마 공개 · 전송은 시간축 분리 (Master #161)

1. **스키마 공개** — `.proto` 자체가 공개 스펙(VDA5050 이 JSON 스키마 공개하듯). 락인이 아니라 생태계 플레이.
2. **스키마 결정 ≠ 프로덕션 전송 결정** — protobuf 계약 + 공개는 전송 무관하게 보존(값비싸고 오래 감).
3. **MVP 전송 = gRPC** — 우리 통제 스택이라 토폴로지 무관, tonic·mTLS(`probe-tls`) 이미 있어 마찰 0,
   되돌리기 쌈(`.proto` 보존). **MVP 는 프로덕션 전송을 선점하지 않는다.** 개발·loopback·고정 이더넷 로봇용으로 유지.

### D6 — 프로덕션 전송 = **B (MQTT + protobuf)** (2026-08-22, Master 현장 사실 제공 후 확정)

#161 이 유보했던 A(순수 gRPC) vs B(MQTT+protobuf)를, Master 가 실 배포 토폴로지 사실을 제공해 **B 로 확정**한다.

**현장 사실 (Master #162):** 관제↔로봇은 **폐쇄망** — 이동 로봇은 **로컬 5G(이음5G)·Wi-Fi**, 고정 로봇은
**이더넷**. 대형 사내망은 **Class B(/16)까지 서브넷 분기**가 흔하다.

**B 를 가른 결정타 = 연결 방향과 주소 안정성:**
- MVP 는 **fleet → 로봇** 접속(어댑터가 `ConduitClient::connect(robot_addr)`). 무선 이동 로봇은 로밍·5G 재접속으로
  **IP 가 바뀌고**, 서브넷 분기(Class B)에서 로봇은 서브넷별 DHCP 라 **주소가 예측 불가**하며, fleet→로봇 **인바운드는
  서브넷 경계 방화벽에 막히기** 쉽다.
- MQTT 는 **로봇 → 브로커**(고정 주소)로 방향을 뒤집어 로밍·IP 변동·서브넷 경계를 투명하게 만든다(아웃바운드는 보통 열림).
  이것이 **VDA5050 가 AMR 표준 전송으로 MQTT 를 고른 이유**다.
- 부차 근거: 무선 순간 단절에 **store-and-forward·QoS·LWT·retained** 가 맞고, **rumqttd 가 이미 내장**(VDA5050 용)이라
  B 의 한계 비용 ≈ 0. 폐쇄망이라 NAT 통과는 논거가 아니지만(그 축은 제거), 위 방향·주소 논거만으로 충분하다.

**귀결:** conduit 스키마(protobuf)는 그대로, 프로덕션 전송만 MQTT 토픽 페이로드로 실린다(완전 충실도 보존). gRPC(A)는
버리지 않고 MVP/개발/고정 이더넷 로봇용으로 남는다 — conduit 의 어댑터-축 철학대로 **전송도 스왑 포인트**. **실 MQTT 배선은
B2 후속**(이 ADR 은 결정 기록).


---

## Amendment — 채널을 capability 로 선언한다 (2026-09-25 #215, PROP-003 D3, Master 「제안대로」)

conduit 도 VDA5050 과 같은 층에서 본다. 로봇이 **어느 채널로 말하는지를 capability 로 선언**하고, 채널이 쓸 수 있는 기능의 상한을 정한다.

| 항목 | 결정 |
|---|---|
| 카탈로그 | `vda5050` · `conduit` 를 `Grain::Fidelity` 채널 capability 로 추가(로봇 전용). 선언 자리는 다른 capability 와 같다 — 모델에 선언, 개체가 덮어쓴다 |
| 채널 선택 | Fleet 은 로봇이 선언한 채널 중 **가장 풍부한 것**(conduit > vda5050)으로 연결한다(`capability::declared_channel`) |
| 게이트 | `capability::CONDUIT_TIER`(`full_fidelity_state` · `dag_execution` · `multi_robot_coupling`)는 **`conduit` 를 선언한 로봇만** 쓴다. 그 밖의 로봇은 선언에 있어도 떨어진다(`capability::within_channel`). Phase 0 의 `VDA5050_CEILING` 은 이제 이 상수를 가리키고, 처음으로 읽힌다 |
| 어댑터 원천 | **roster**(`InitFleet` · `SyncFleet`). `conduit` 를 선언한 개체는 Fleet 이 그 개체의 master-data id(= conduit 토픽 키)로 채널을 열어 serial 로 등록한다. 새 기준정보 칸 · proto 변경이 필요 없다 — `RobotConfig.capabilities` · `robot_id` 가 이미 인계된다 |
| 연결 위치 | runtime 은 「선언됐지만 연결 안 된 채널」 목록만 내고(`unconnected_channels`), 블로킹 연결은 gRPC 계층이 `spawn_blocking` 으로 한다. serial 이나 id 로 이미 등록된 로봇은 다시 열지 않는다(같은 id 로 둘을 열면 브로커 세션을 서로 빼앗는다) |
| 연결 못 할 때 | 브로커가 없는 Fleet(`CONDUIT_MQTT_LISTEN` 없음)이나 `vda5050` 채널(MQTT 배선 없음 — 첫 VDA5050 로봇이 트리거, 결정 D1 그대로)은 **선언은 서고 연결만 기다린다** — 경고 로그, 다음 roster 에서 다시 시도 |
| env | `CONDUIT_MQTT_ROBOTS` 는 **개발용 오버라이드**로만 남는다(serial `CONDUIT-NN`) |

실측 = mTLS 로컬 스택에서 개체 하나에 `conduit` 를 선언하자 Fleet 이 그 id 로 채널을 열었고, 같은 id 로 띄운 conduit 로봇이 브로커로 붙어 작업 할당까지 받았다.

## Amendment 2 — 인터럽트 · 태스크 끝 · 멈춤을 계약에 싣는다 (2026-10-02 #236, TASK-199 S1)

지금까지 계약에는 관제 → 로봇 방향의 개입이 없었다. 세 어댑터는 `interrupt` 를 보내지 않고 `Accepted` 만 돌려줬고, 그래서 비상정지 방송 · 교통 Pause/Resume · 취소가 conduit 로봇에 닿지 않았다. 취소되거나 실패한 태스크를 알릴 길도 없어서, 그런 태스크는 관제의 `current_task` 를 영영 풀지 못했다(감사 H3 · 이월 B79).

| 항목 | 결정 |
|---|---|
| 인터럽트 | `rpc Interrupt(InterruptRequest) returns (InterruptAck)` · MQTT `/tenants/{t}/conduit/interrupt` → `…/interrupt_ack`. `kind` = CANCEL_TASK · EMERGENCY_STOP · PAUSE · RESUME. 응답 짝은 `request_id`(인터럽트마다 새 uuid)로 맞춘다 |
| 응답의 뜻 | 「로봇이 받아 실행했다」. 결과(끝난 태스크 · 멈춤)는 따로 온다. 모르는 `kind` 는 로봇이 거절한다 |
| 전달 실패 | 2 s 안에 답이 없으면 `NotConnected`, 로봇이 거절하면 `Rejected`. **`Accepted` 를 지어내지 않는다** |
| 태스크 끝 | `rpc StreamTaskEvents` · MQTT `…/event` 로 `TaskFailed{task_id, error}` 를 보낸다. 완료는 여전히 상태의 `completed_tasks` 로 온다. 끝은 사건이므로 retained 상태에 두지 않는다(재접속 때 다시 읽히면 중복이 된다). `error` 관례값 = `cancelled` · `emergency_stop`(포트 · stub 과 같은 낱말) |
| 멈춤 | `RobotState.paused`. 실행 상태는 그대로 두고 표시만 한다 |
| 순서 | 로봇은 상태 → 태스크 끝 → 응답 순으로 낸다. 관제가 응답을 받을 때 그 결과는 이미 도착해 있다 |

관제 쪽 귀결:

- 전달 못 한 교통 Pause/Resume 은 코어의 가장자리를 되돌려 다음 틱에 다시 나간다(`FleetCore::interrupt_undelivered`). 취소의 안전망은 재접속 대조(ADR-051 Am.2)이고, 이제 그 취소가 실제로 닿는다.
- 관제가 보낸 취소 · 비상정지로 끝난 태스크는 차단기의 연속 실패로 세지 않는다(`RobotSession`). 그런 태스크 셋이 이어지면 멀쩡한 로봇이 일에서 빠지던 결함이 stub 에도 있었다.
- 최소 로봇(`MqttConduitRobot` · `ConduitRobotServer` · `conduit-robot`)은 움직이지 않는다. Pause 는 `paused` 보고로, 비상정지는 `estop_activated`(Emergency · Manual) 알람과 진행 중 태스크의 끝으로 나타난다. 원격 해제 인터럽트는 포트에 없다.

실측 = 허브 + MQTT 로봇 둘의 관제 드릴(`servers/fleet/tests/conduit_interrupts.rs`): 한 구역을 두고 Wait → 로봇이 `paused` 로 보고 · 미션 취소 → 로봇이 태스크를 놓고 다시 할당 가능 · ~~한 로봇의 비상정지 → 다른 conduit 로봇도 비상정지~~ **한 로봇의 비상정지 → 그 로봇만 · 주변 conduit 로봇은 계속(#350 · ADR-015 Amendment 2026-10-24 · 도메인 원칙 P17)** · 거절된 Pause 는 다시 나감. 설계 = [TASK-199_S1_design.md](../design_notes/TASK-199_S1_design.md).

## Amendment 3 — 상태 박동과 Offline 판정 (2026-10-03 #237, TASK-199 S2)

conduit 로봇은 상태가 **바뀔 때만** 보냈다(retained). 할 일 없이 서 있는 로봇은 아무것도 보내지 않으므로, 관제는 「서 있는 로봇」과 「끊긴 로봇」을 가를 수 없었다. 허브는 접속 끊김을 알리지 않고, 관제에는 마지막 보고 시각도 없었다. 한 번 보고한 로봇은 끊겨도 Ready 로 남아 작업을 계속 받았다(감사 H9).

| 항목 | 결정 |
|---|---|
| 박동 | 로봇은 바뀔 때에 더해 **1 s 마다** 상태를 다시 보낸다(`STATE_HEARTBEAT` · gRPC `StreamState` · MQTT 상태 토픽 같음). 박동은 버퍼가 차면 건너뛴다(밀린 사본을 쌓지 않는다) |
| 판정 | 관제는 로봇 액터가 실제로 보고를 받은 때를 단조 시계로 적고, **판정 시간(기본 10 s)** 동안 아무것도 오지 않으면 그 로봇을 `silent` 로 읽는다. 보고 채널이 닫히면 곧바로 `silent`. 한 번도 보고하지 않은 로봇은 `silent` 가 아니다(원래의 Offline) |
| 귀결 | `silent` = 명단 `Offline` · 할당 제외 · Control 알람 `robot_comms_lost`(Warning · Auto). **든 작업은 그 로봇에 둔다** — 짐을 든 로봇의 미션을 다른 로봇에 주면 짐의 행방을 잃는다. 다음 보고가 오면 풀리고 알람이 내려간다 |
| 비상정지가 아니다 | 끊김은 함대 비상정지 경로(`safety_tx`)로 보내지 않는다. ~~그 경로는 종류와 무관하게 함대 전체를 세운다.~~ **그 경로는 안전 기록일 뿐이고 함대를 세우지 않는다(#350).** 통신이 끊긴 로봇의 정지는 로봇 자신의 몫이다 |
| 판정 시간 | 현장 네트워크의 성질이라 관제 설정으로 둔다(Master #237): 관제 뷰 기어 「관제 설정」 · `GET/PUT /config/comms` · 3~300 s(하한 = 박동 세 번) · 관제 DB 에 저장해 짝이 같은 값으로 넘겨받는다(ADR-056 Amendment) |
| 액터 | 액터의 동기 단계(폴 · 디스패치 · 인터럽트)는 panic 을 잡아 그 단계만 잃는다. 세 번 이어지면 액터를 멈추고, 멈춘 액터의 로봇은 곧바로 `silent` 로 읽는다. 런타임은 어댑터를 다시 만들 방법을 갖지 않으므로 「그 로봇만 재시작」(ADR-015 §4)은 이 모양으로 성립한다 |
| 전달 못 한 명령 | 액터 큐에 넣지 못한 교통 인터럽트(큐가 참 · 액터가 멈춤)도 거절과 같은 길로 되돌려 다음 틱에 다시 판단한다. 디스패치는 확정되지 않아 다음 틱에 다시 나가고, 취소는 로봇이 끝난 태스크를 계속 보고할 때 다시 나간다. 어느 경우도 조용히 버리지 않고 경고를 남긴다 |

실측 = 허브 + MQTT 로봇 드릴(`servers/fleet/tests/conduit_comms_lost.rs`): 서 있는 로봇은 판정 시간을 넘겨도 Online · 연결은 연 채 침묵하는 로봇(`MqttConduitRobot::radio_shadow`)은 판정 시간 뒤 Offline · 알람 · 들고 있던 태스크를 예비 로봇에 주지 않음 · 침묵을 풀면 복귀 · 알람 해제. 설계 = [TASK-199_S2_design.md](../design_notes/TASK-199_S2_design.md).

---

## Amendment 4 — gRPC 전송을 은퇴한다 (2026-12-12 #558 · Master 「권장대로」)

**맥락.** 이 ADR 은 MVP 전송을 gRPC 로 두고 운영 전송(순수 gRPC vs MQTT+protobuf)을 유보했다. 운영 전송은 ADR-053 에서 MQTT(관제 내장 브로커 · 허브)로 정해졌고, 관제는 로봇을 허브로만 잇는다(`servers/fleet/src/bin/serve.rs`). gRPC 전송(`ConduitAdapter` · `ConduitRobotServer` · `conduit.proto` 의 gRPC 서비스)은 시험에서만 쓰이는 두 번째 경로로 남아 있었다(약 740 줄 · Pulse 코드 다이어트 L1).

**결정.** gRPC 전송을 걷어 낸다. 그것으로 증명하던 관제 시험은 운영과 같은 허브 경로로 옮긴다. 메시지(`.proto` 의 공개 스펙)는 그대로이고, 지운 서비스 번호 · 이름은 `reserved` 로 둔다. 관제 쪽 MQTT 다이얼러(`MqttConduitAdapter`)는 남긴다 — ADR-053 이 외부 브로커 배치를 되돌리기 쉽게 두려고 일부러 둔 경로다.

**바뀐 문장.** 「MVP 전송은 gRPC」 → 「전송 = MQTT(ADR-053) · gRPC 전송은 은퇴(Amendment 4)」.

---

## Consequences (귀결)

- **삼각모순 녹음.** `full_fidelity_state` 로봇은 무영속·로봇 복구 성립(②), 없는 로봇은 `FleetPersist`.
  복구 정책이 채널 충실도에서 자동 파생된다.
- **포괄 모델 ≠ 포괄 구현(ADR-021 5c)을 런타임으로 확장.** 새 리치 기능이 VDA5050 로봇을 깨뜨리지 않는다 —
  그냥 안 제공될 뿐, capability 가 게이트.
- **정직한 대가:** 모든 리치 기능이 capability 게이트를 선언하며 저작돼야 하고, 관제 UI 가 *"이 로봇은 X 를
  못 한다"* 를 우아하게 말해야 한다. 이종 플릿을 정직하게 다루는 상시 설계세 — 그러나 옳은 세금.
- **후속 매듭(미제공):** ① ~~프로덕션 전송 A/B 를 가를 현장 토폴로지·타깃 로봇 사실~~ **매듭지음 — D6 이 B(MQTT + protobuf)로 확정**(#350 정정 · 2026-08-22) · ② 채널 충실도 선언·측정
  방식(로봇 자가선언 factsheet 확장 vs 어댑터 자기 종류로 단언 — Phase 0 은 후자를 택함).

### 범위 밖 (후속 — Phase 1~2+)
Phase 1 conduit MVP tracer(신설 크레이트 + full-fidelity 왕복 + loopback 실증) · 프로덕션 전송 확정 ·
매처 게이트 집행 · MQTT 배선(B2) · 실 3프로세스(TASK-067) · 공개 스키마 배포 형태. TASK 편성(신설 vs
TASK-170 확장)은 Phase 1 착수 시 확정.

---

## 참조
- 설계 노트: `design_decisions_conduit_native_protocol.md`(삼각모순·L0~L4·명명 경합 상세)
- ADR-021(L0~L4 레이어링) · ADR-051(재시작 복구·`RecoveryPolicy` · §D2 표현력 비대칭 표) ·
  ADR-038(실행 = 보고 truth) · ADR-039(플릿 동기 no-op) · ADR-002 Amendment(factsheet = capability 원천) ·
  ADR-001/BR-003(어댑터 계약 · sim-agnostic)
- 코드: `ports/probe-fleet-interface/src/types.rs`(`Grain`·상수·카탈로그) ·
  `plugins/adapters/interfaces/probe-fleet-interface-vda5050/src/lib.rs`(`VDA5050_CEILING`) ·
  `servers/fleet/src/persist.rs`(`recovery_policy_for`)
