# SW 업데이트 주문 — 오더 축 결선 설계 (TASK-064 ④)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-039 · ADR-049. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> ADR-048 이 **무엇을** 지을지 정했다. 이 문서는 실사 위에서 **어디에 붙일지**를 정한다.

---

## ⚠ Master 정정 2건 (#151) — 초안이 오더를 **해법 모양**으로 모델링했다

> ① *"Order 는 반드시 운반물을 포함하지 않아. 그냥 **A로봇을 B구역까지 보내라**도
> 오더로 내려올 수 있어."*
>
> ② *"오더는 **목적을 담아서** 내려오는 것일 뿐, 그 목적을 해결하기 위해 **우리가
> 미션으로 변환**하지, **Capability 등을 이용해서.**"*

**초안이 두 군데서 틀렸다.**

**ⓐ 「운반 전제가 무너진다」는 대가 계산이 틀렸다.** 그 전제는 **애초에 없었어야 하는
것**이다 — `origin`·`destination`·`payload_type` 을 필수로 둔 것이 이미 결함이었고,
SW 업데이트는 그 결함을 **드러낸 것**이지 만든 것이 아니다. 「확장의 대가」로 적은 줄은
사실 **부채 상환**이다.

**ⓑ 그리고 이 문서가 지으려던 「보류 맵」은 필요 없다.** 오더가 목적이고 우리가 미션으로
바꾼다면, SW 업데이트 오더는 **미션 하나**가 되고 그 미션의 작업을 든 로봇은
`current_task.is_none()` 이 거짓이라 **이미 배차에서 빠진다.** 새 게이트가 아니라
**있는 규칙이 그대로 답이다.**

> 실측이 이를 뒷받침한다 — `charge_assignments` 는 **배차를 막으려고** 있는 것이 아니다.
> 충전도 *"synthetic nav task"* 를 만들고 그 작업이 배차를 막는다. 그 맵은 *"이건
> 운영자 일감이 아니다"* 를 **표시**하려고 있다(`charging_robots()`).

〔**같은 교훈 세 번째다**〕 메모리 `master-data-and-capability-are-the-machine` —
*"신설 제안 전에 능력 카탈로그·기준정보를 먼저 조회, 답이 이미 있다"*(#132 Master 반복
지적, #145 재발). **칸을 늘리기 전에 그 칸이 무슨 일을 하는지 센다.**

---

## 0. 이 슬라이스가 지어야 하는 것 넷 〔⚠ 위 정정으로 셋이 됐다〕

ADR-048 §Decision 2·3 이 요구하는 것을 지금 코드에 대면 이렇게 나뉜다.

| | 무엇 | 지금 |
| --- | --- | --- |
| **ⓐ** | **SW 업데이트 주문**이라는 것이 존재한다 | ⛔ `OrderSpec` 은 **운반 전제**다(출발지·목적지·운반물) |
| **ⓑ** | 관제가 **안전 넷**을 만든다 (위치 · 전원 · 작업 보유 0 · 모드) | ⚡ **판정은 있고 만들기가 없다** — `is_available()` 이 모드·이상·손 빔을 보지만, 로봇을 **안전한 곳으로 보내는** 일은 없다 |
| **ⓒ** | **배차 보류** — 준비된 로봇에 새 작업이 안 붙는다 | ⚡ **선례가 있다** — `charge_assignments` 가 정확히 그 모양이다 |
| **ⓓ** | **Fleet → Solution** 신호 | ⛔ **그 방향이 아예 없다** (ADR-048 §B-2 가 예고한 그 자리) |

---

## 1. 실사 — 집이 이미 들고 있는 것

### 1-1. 배차 제외는 이미 있다 (`charge_assignments`)

```rust
// fleet_core.rs — allocate_pinned
let free = inputs.iter().any(|i| i.robot_id == robot_id && i.available && !i.tripped)
    && !self.charge_assignments.contains_key(&robot_id)   // ← 배차 제외가 여기 산다
    && claimed.insert(robot_id);
```

충전 배정이 **로봇 단위 제외 맵**으로 서 있다. SW 업데이트 보류도 **같은 모양**이다 —
새 기계를 만들 것이 아니라 **두 번째 소비자**가 된다.

⚠ **다만 `is_available()` 에 넣으면 안 된다.** 그 함수는 *"이 로봇을 써도 되나"* 라는
**로봇의 사실**에 답하고, 보류는 **관제 자신의 결정**이다 — #150 이 Circuit Breaker 를
`Offline` 에 접으면 안 된다고 판정한 것과 **같은 저자 테스트**(이월 B53). 사실과 판정을
한 칸에 섞으면 화면이 *"연락이 안 된다"* 와 *"우리가 뺐다"* 를 같은 말로 한다.

### 1-2. 로봇 지정 작업도 이미 있다 (`pinned_robot`)

`allocate_pinned` 이 **특정 로봇에 묶인 작업**을 먼저 배정한다. *"110번을 충전소로
보내라"* 는 이 경로를 그대로 탄다.

### 1-3. 그래서 ⓑ 는 새 기계가 아니라 **새 목적지**다

「안전한 곳으로 보낸다」 = **그 로봇에 핀된 이동 작업 하나**. 도착하면 그 로봇은
`current_task.is_none()` 이 되고 보류 맵이 새 작업을 막는다.

---

## 2. 구조 — 무엇이 새로 서나

```mermaid
flowchart TB
    subgraph console["관제 화면"]
        BTN["[+ 주문 추가] → SW 업데이트<br/>(이월 B11 의 그 버튼)"]
    end

    subgraph fleet["Fleet"]
        ORD["**SwUpdateOrder**<br/>대상 로봇 N + 릴리즈"]
        HOLD["**보류 맵**<br/>charge_assignments 형제"]
        SEND["안전한 곳으로 보내기<br/>= 핀된 이동 작업"]
        GATE{{"안전 넷<br/>위치·전원·작업0·모드"}}
    end

    subgraph solution["Solution"]
        RECV["**FleetSignalService**<br/>← 새 방향"]
        INST["Install 명령<br/>(③-b 가 이미 있다)"]
    end

    subgraph agent["probe-agent"]
        ASK["QuerySafety<br/>그 SW 자신의 셋"]
    end

    BTN --> ORD
    ORD --> HOLD
    ORD --> SEND
    SEND --> GATE
    HOLD --> GATE
    GATE -->|"넷 다 참"| RECV
    RECV --> INST
    INST --> ASK
    ASK -->|"AND"| INST

    style GATE fill:#E8F5E9,stroke:#2E7D32
    style RECV fill:#FFF3E0,stroke:#E65100
```

**주황 = 이 리포에 없는 방향.** 나머지는 있는 것에 얹는다.

---

## 2-A. 결정 (Master #151) — 그리고 그 결정이 문제를 다시 세웠다

> ③ *"**주문은 고객이 원하는 걸 말하는 게 주문**이지, 어떻게 누가 만드냐는 **우리가
> 해결해야 할 일**이고."*

| | 결정 |
| --- | --- |
| **오더 타입** | ✅ **`OrderSpec` 확장**(kind + `Option` 필드). 별도 집합체 기각 |
| **안전한 장소** | ✅ **「대기 존 또는 충전소」가 아니라 「안전한 곳」** — *"대기존이냐 충전소냐보다는 안전한 곳"*. ⚠ **이것은 오더의 칸이 아니라 우리의 규칙이다**(위 ③) |
| **범위** | ✅ **④-a** |

### 그래서 오더가 담는 것은 **원하는 상태**이지 절차가 아니다

| 오더 | 고객이 원하는 것 | 우리가 정할 것 |
| --- | --- | --- |
| 운반 | *"이 운반물이 B 에 있기를"* | 어느 로봇 · 어느 경로 · 몇 스텝 |
| 이동 | *"A 로봇이 B 구역에 있기를"* | 경로 · 교통 |
| **SW 업데이트** | *"이 로봇들이 이 릴리즈를 돌기를"* | **어디에 세울지** · 순서 · 미션 모양 |

**「안전한 곳」이 오더 밖인 이유가 이 표에 있다** — 그것은 *원하는 것*이 아니라
*푸는 방법*이다. 초안이 그것을 오더 설계의 결정거리로 물은 것 자체가 층을 섞은 것이다.

### ⚠ 그래서 ④-a 의 내용이 바뀐다

「보류 맵」이 사라졌으므로(§Master 정정 ⓑ) ④-a 는 **오더가 목적을 제대로 담게 만드는
것**이 전부다. 로봇을 붙잡는 일은 **미션이 서면 저절로** 되고, 미션을 세우는 것은
④-b 다.

| | ④-a 에 든다 | 왜 |
| --- | --- | --- |
| `OrderKind`(운반 · 이동 · SW 업데이트) | ✅ | 원하는 것이 셋 다 다르다 |
| 운반 세 필드를 `Option` 으로 | ✅ | **부채 상환** — 이동 오더는 운반물이 없다 |
| kind ↔ 필드 검증 | ✅ | `Option` 만 두면 *"무엇이 필수인지"* 를 아무도 모른다 |
| SW 업데이트가 원하는 것(릴리즈 · 대상) | ✅ | 오더가 담아야 할 목적 그 자체 |
| 안전한 곳 선택 · 미션 변환 | ⛔ **④-b** | 푸는 방법이라 오더 밖이다 |

---

## 3. 〔초안〕 결정거리 — **위 2-A 로 대체됨**

### ① SW 업데이트 주문을 **`Order` 로 만들 것인가**

`OrderSpec` 은 운반 전제다 — `origin` · `destination` · `payload_type` 이 필수 필드이고,
`StepKind` 는 `Move`/`Pick`/`Drop`/`WorkInstruction` 넷이다. SW 업데이트는 그중 어느 것도
아니다(목적지는 *"아무 안전한 곳"* 이고 운반물이 없다).

| | 안 | 값 | 대가 |
| --- | --- | --- | --- |
| **A** | **별도 집합체**(`SwUpdateOrder`) — 오더 원장과 같은 수명·같은 화면 자리, 다른 타입 | 운반 계약이 안 흔들린다 · 「목적지 없음」을 억지로 채우지 않는다 | 화면·원장·되감기가 **두 종류**를 알아야 한다 |
| **B** | `OrderSpec` 확장 — `kind` 칸 + 운반 필드를 `Option` 으로 | 원장 하나 · 화면 하나 | **운반 전제가 무너진다.** 지금 모든 소비자가 세 필드를 무조건 읽는다 |
| **C** | `extra_json` 에 실어 보낸다 | 계약 변경 0 | ⛔ **원장이 거짓을 말한다** — TASK-161 이 정확히 이 병(`HostSystem` 기본값)을 고쳤다 |

**AI 의견 = A.** 근거는 #150 의 저자 테스트다 — 운반 주문은 **상위 시스템이 준 것**이고
SW 업데이트 주문은 **우리가 만든 것**이다. 한 타입에 담으면 *"MES 가 업데이트를
지시했나"* 라는 질문에 답할 수 없다. 다만 **화면과 원장에서는 한 목록**으로 보인다
(그것이 Master 가 말한 「주문 현황 아래 [+ 주문 추가]」의 요구다).

### ② 「안전한 장소」를 **누가 정하나**

ADR-048 은 *"보통은 관제가 파악"* 이라고만 적었다. 후보 셋:

| | 안 | 판정 재료 |
| --- | --- | --- |
| **A** | **지금 선 자리 그대로**(안 움직인다) | 가장 싸다. 하지만 통로 한가운데 선 로봇을 세워 두면 그것이 곧 장애물이다 |
| **B** | **충전소·대기 존으로 보낸다** | `ChargerStatus` 와 존이 이미 있다. ⚠ 충전소를 점유하면 **정작 배터리 낮은 로봇이 못 간다** |
| **C** | **Zone 에 「정비/대기」 성질을 선언**하고 거기로 | 기준정보가 답을 든다(ZoneTaxonomy 가 이미 있다) |

**AI 의견 = C, 단 이번 슬라이스는 B 의 대기 존까지.** ⚠ **Master 현장 지식이 필요한
자리다** — 실제 현장에서 SW 업데이트하는 로봇을 **어디에 세우는지**는 추론할 것이 아니다.

### ③ **Fleet → Solution** 을 무엇으로 세우나

| | 안 | 대가 |
| --- | --- | --- |
| **A** | **gRPC 신규 서비스** (Solution 인바운드, 47420 에 얹거나 별도) | ②-b 가 mTLS 인바운드를 이미 세웠다 — 형제가 된다 |
| **B** | Fleet 이 Solution 의 **REST** 를 부른다 | 인증 체계가 하나 더 는다(JWT 발급자가 Solution 자신) |
| **C** | 이벤트 축(Redis)로 흘린다 | 방향이 흐려진다 — 누가 받는지 계약에 안 적힌다 |

**AI 의견 = A.** ADR-047 §Decision 4(*"새 신뢰 체계를 만들지 않는다"*)를 그대로 따른다.

### ④ 이 슬라이스를 **어디까지 할 것인가**

④ 전체가 한 세션에 들어갈 크기가 아니다. 제안:

| | 무엇 | 판정 |
| --- | --- | --- |
| **④-a** | **오더 타입 + 보류 맵** (Fleet 안, 신호 없이) | 업데이트 주문을 내면 대상 로봇에 **새 작업이 안 붙는다**. 단위·통합 테스트 |
| **④-b** | **안전 넷 판정 + 안전한 곳으로 보내기** | 로봇이 지정 존에 도착하고 넷이 다 참이 되면 **「준비됨」이 원장에 선다** |
| **④-c** | **Fleet → Solution 신호 + 설치 관통** | 실기동에서 **주문 하나로 로봇 한 대가 실제로 업데이트된다** |
| (④-d) | 화면 — [+ 주문 추가] 다이얼로그 | 이월 **B11** 과 한 몸. 💬 시안 필요 |

**AI 의견 = 이번 세션은 ④-a.** ①②③ 결정이 ④-b 의 입력이라, 결정 없이 ④-b 를 열면
되돌릴 것이 생긴다.

---

## 3-A. 실행 기록 (#151) — 「너무 크다」는 **내가 만든 착시**였다

⚠ **측정이 틀렸다.** 「146곳」이라 보고한 참조는 **order-sim 자기 타입**이었다 — 필드
이름이 같아서 grep 이 섞어 셌다. Fleet 의 `OrderSpec` 을 쓰는 파일은 **5개, 전부
`servers/fleet` 안**이다. 크기를 근거로 안을 고르려던 판단 전체가 그 위에 서 있었다.

**한 것**

| | 무엇 |
| --- | --- |
| **`OrderIntent` 신설** | 운반 · 이동 · 작업양식 · SW 업데이트 4변형. **포트에 산다**(`probe-host-interface`) — 상위가 말하는 것과 Fleet 이 계획하는 것이 **같은 낱말**이어야 어댑터가 옮기다 뜻을 잃지 않는다 (Master #151) |
| **`HostOrder`·`OrderSpec` 이 그것을 든다** | 운반 삼종을 필수로 둔 자리가 사라졌다 |
| **`effective_steps()` 가 종류별로** | 운반 두 다리 · **이동 한 다리** · 양식/SW **빈 벡터**(스텝의 출처가 주문 밖이다) |
| **`admit()` 이 종류별로** | 이동은 **갈 곳 하나만** 묻는다 — 출발지가 없으니 「경로 없음」을 물을 대상이 없다 |
| **미션 이름·`source`** | `intent` 를 통째로 실어 **무슨 주문이었는지**까지 남는다(옛 판은 못 말했다) |
| **전선** | `SubmitOrderRequest.kind`(field 9) + `OrderKind` proto 열거. **기본값이 운반**이라 지금 도는 상위 시스템은 한 글자도 안 바뀐다 |

**검증** — 워크스페이스 **2256**(2251 → +5) · serve fleet **212** · clippy 0 · fmt 0.
소비처 변경은 `servers/fleet` + 포트 + **order-sim 한 줄**(새 proto 필드 기본값)뿐이고,
solution · client · e2e 는 **0**이었다.

**안 한 것** — 작업양식 펼치기(`InitFleet` 인계 + 스텝 치환) · SW 업데이트 미션 변환.
둘 다 계약만 서 있고, ④-b 가 그 값을 세운다.

---

## 4. 범위 밖 (이 슬라이스에서 안 한다)

- **대역폭 페이싱**(동시 N대 `Stage`) — ADR-048 §③ 이 요구하지만 **전송 국면**이고
  ③-a 가 이미 선 축이다. 순번을 정하는 기계는 별도.
- **카나리 플래그** — ADR-048 §7 이 *"플래그 하나"* 로 좁혀 뒀다. 로봇 기준정보 칸이라
  이 축과 독립.
- **agent 자기 업데이트** — ADR-048 §8. 같은 형태지만 대상이 로봇이 아니다.

---

## 5. ④-b-① 착수 설계 — 작업양식 펼치기 (#153)

> ④-a 가 `OrderIntent::JobTemplate { template_id, bindings }` 를 계약으로 세웠다. 이 절은
> 그 계약을 **실제로 미션으로 펼치는** 배선을 정한다. **끝까지 관통**(Master #153): Solution 이
> 양식을 내려주고 → Fleet 이 보유 → planner 가 치환 → 미션이 실제로 돈다.

### 5-1. 실사가 뒤집은 전제 하나

포트 주석(`OrderIntent::JobTemplate`)은 *"양식은 `InitFleet` 이 …… 넘겨준 것이라 새 방향이
필요 없다"* 고 적었다. **실측하니 그 인계가 구현돼 있지 않다** — `InitFleet` 은 `robot_configs`
(로스터)만 나르고, 작업양식 레지스트리는 Fleet 어디에도 없다(양식은 Solution DB `0018` 에 산다).
그래서 「새 방향이 필요 없다」는 여전히 참이되(Solution→Fleet InitFleet 은 **이미 있는 방향**),
**그 방향에 양식을 실어 보내는 일이 이 슬라이스의 본체**다.

### 5-2. 무엇이 새로 서나

```mermaid
flowchart LR
  subgraph SOL["servers/solution"]
    DB[("job_templates<br/>(migration 0018)")]
    IC["fleet_client::init_fleet<br/>+ job_templates 실어 보냄 ⚠신규"]
  end
  subgraph FL["servers/fleet"]
    IF["serve::init_fleet<br/>→ TemplateRegistry 구성 ⚠신규"]
    REG["FleetCore.templates<br/>(world 형제 필드) ⚠신규"]
    INT["intake_orders<br/>JobTemplate → 펼침 ⚠신규"]
    ADM["admit (기존 · 스텝을 읽음)"]
    PLAN["plan_missions (기존 · 무변경)"]
  end
  DB --> IC -->|"InitFleet(+templates)"| IF --> REG
  REG --> INT
  INT -->|"spec.steps 채움"| ADM --> PLAN
```

`plan_missions` 와 `admit` 은 **손대지 않는다** — 펼친 결과를 `spec.steps` 에 담으면
「상위가 불러 준 스텝(발행 모드 B)」과 **같은 경로**로 흐른다. 종류별 분기가 늘지 않는다.

### 5-3. 시퀀스

```mermaid
sequenceDiagram
  participant S as Solution
  participant F as Fleet (core)
  participant U as Upstream (order-sim/MES)
  S->>F: InitFleet(robot_configs, job_templates[])
  F->>F: TemplateRegistry 구성 · set_templates
  U->>F: OrderIntent::JobTemplate{template_id, bindings}
  F->>F: templates.expand(id, bindings) → Vec<Step>
  alt 성공
    F->>F: host_order.steps 채움 → admit → submit_order → mission
    F-->>U: Processing
  else 미지 양식 / 미결속 자리
    F-->>U: Rejected(UnknownJobTemplate | UnboundTemplateBinding)
  end
```

### 5-4. 결정 (AI 판단 — 근거 포함)

| # | 결정 | 왜 |
|---|---|---|
| **D1** | **인계는 `InitFleet` 확장** — `InitFleetRequest` 에 `repeated JobTemplateConfig job_templates`. 런타임 갱신(`SyncFleet` scope)은 후속 | 양식은 로스터처럼 **부트스트랩 기준정보**다. `SyncFleet` 는 이미 scope oneof 를 열어 뒀으나(ADR-039) 소비자와 함께 온다 — 이 슬라이스는 InitFleet 로 충분(양식은 자주 안 바뀐다) |
| **D2** | **양식 모델은 Fleet 이 제 것으로 든다** — `template_id` + 순서 있는 `Vec<TemplateStep{ kind, target }>`. 경계에서 미러(포트가 서버 크레이트에 의존 안 하듯) | Solution 스키마에 직접 결합하지 않는다. proto `StepKind` → 도메인 `StepKind` 매핑은 이미 있다(`host_step_kind`) |
| **D3** | **치환 자리 = `{name}`** — `target` 안의 `{station}` 을 `bindings["station"]` 로 바꾼다. 자리 없는 양식은 bindings 무시 | ④-a 주석의 *"같은 코스라도 오늘은 STK-01 에서"* 가 이 모양이다. 리터럴 노드/존 id 는 그대로 통과 |
| **D4** | **펼침은 intake 에서, `host_order.steps` 로** — `admit` **전에** 펼쳐 스텝을 채운다 | `admit` 의 `required_capabilities` 가 스텝을 읽는다(#127 인테이크·배정 한 줄). 펼친 뒤 채우면 `WorkInstruction` 스텝의 능력 판정이 옳게 선다. 이후는 발행 모드 B 와 동일 |
| **D5** | **거부 사유 2종 신설** — `UnknownJobTemplate`(레지스트리에 없음) · `UnboundTemplateBinding`(자리에 값이 없음). 닫힌 어휘라 포트·proto 에 미러 | 운영자의 다음 수가 다르다(양식 등록 vs 값 보충). `extra_json` 처럼 「요청이 애초에 안 됐다」가 아니라 **원장에 서는 주문의 판정**이라 `INVALID_ARGUMENT` 가 아니라 거부다(양식 id 는 목적지처럼 **없는 것을 가리킬 수 있는 참조**) |
| **D6** 〔실행 중 발견〕 | **`SubmitOrder` 전선도 넓힌다** — proto `OrderKind += JOB_TEMPLATE` · `SubmitOrderRequest += template_id, map<string,string> template_bindings`. serve 가 이를 `OrderIntent::JobTemplate` 로 짓는다 | ④-a 는 **포트**에 4변형을 세웠지만 **전선(`SubmitOrder`)에는 운반·이동만** 실었다(`OrderKind` 2값). 넓히지 않으면 JobTemplate 주문이 **어떤 gRPC 클라이언트로도 들어올 수 없어** 「끝까지 관통」이 성립 안 한다. order-sim 은 운반만 내므로 무변경(기본값=운반) |

⚠ **D5 파급** — `RejectionReason`(fleet 7값) · `HostRejectionReason`(포트) · proto `order.proto`
`RejectionReason` 세 곳에 각 2값 추가 + 매핑(+ order-sim 은 「모르는 사유=None」에 묶음 —
운반만 내므로 도달 불가). 「닫힌 어휘가 세 곳에서 어긋나지 않게」가 이 설계의 유일한 넓은
변경면이다.

### 5-4a. 실행 기록 (#153) — 관통 완료

**선 것** — proto(`order`·`fleet`, D1·D5·D6) → 포트(사유 2값) → fleet `template.rs`
(`TemplateRegistry` + `{자리}` 치환 `expand`) · `RejectionReason` 2값 → 코어(`templates` 필드 +
intake 펼침, admit **전**) → serve(`init_fleet` 레지스트리 구성 + `SetTemplates` 명령 배선 ·
`SubmitOrder` JobTemplate · `proto_rejection_reason` 2값) → Solution `fleet_client`
(`job_template_configs` — `mission_skeleton` → proto 스텝, `Primitive`/`PackRef` 매핑) →
order-sim(운반 전용 빈 필드 · 사유 매핑).

**검증** — fleet lib **153** + serve **193** · solution lib **107** · order-sim serve **55** ·
신규 테스트 **13**(치환·펼침·거부 단위 8 · 코어 통관 3 · gRPC 전선 2). clippy 워크스페이스 0 +
serve 엣지 0 · fmt 0.

⚠ **다중 프로세스 실기동 미실시** — 자동 테스트가 각 구간(전달·전선·펼침·미션)을 덮지만,
`InitFleet(양식)` → 주문 → 미션의 **한 프로세스 관통**은 Postgres + 3서버가 필요해 인프라
가용 시로 미룬다(#142 크로스OS 이월과 같은 부류).

⚠ **Solution 스키마 한계** — `mission_skeleton` 스텝은 구조만 검증(tracer)이라 `target`/자리
형식이 미형식화. 지금은 best-effort 로 읽는다. **형식화는 후속**(TASK-146).

### 5-5. 슬라이스 관통 판정

Solution 이 양식 1건을 `InitFleet` 로 내려주고 → 상위가
`OrderIntent::JobTemplate{ template_id, bindings }` 를 내면 → Fleet 이 그 양식을 **자리 치환하여**
스텝으로 펼치고 → 미션 하나가 그 스텝대로 계획돼 **실제로 돈다**. 음성 대조: **없는 양식**은
`UnknownJobTemplate` 로 거부되고 원장에 미션이 서지 않는다. **미결속 자리**는
`UnboundTemplateBinding`.

### 5-6. 범위 밖 (④-b-①)

- **런타임 양식 갱신**(`SyncFleet` 양식 scope) — D1 후속.
- **양식 자체의 CRUD·화면** — Solution 마스터(이미 있음). 이 슬라이스는 **읽어 나르기**만.
- **`bindings` 로 스텝 kind·개수 변경** — 자리 치환은 `target` 값만. 구조가 바뀌는 양식은 별도.
- **SW 업데이트 미션 변환 · 「안전한 곳」** — **④-b-②**. 「안전한 곳」은 운영자 지정 플래그
  (노드·영역) 두 개 따로 — **`service_point`**(정비 주차) · **`muster_point`**(비상 대피, 산업안전
  집결지 표준어). 확정 #153, `Safety`(키프아웃)와 비충돌.

---

## 6. ④-b-② 착수 준비 (#153 실사 — 다음 세션)

> Master #153: ④-b-② 는 **새 세션**에서. 이 절이 착수 지점을 고정한다.

### 6-1. ⚠ 발견 — 「배차 전 로봇 핀」이 미구현

`SoftwareUpdate { release_id, robots }` 는 **지목된 로봇들**을 대상으로 한다. 그런데
`mission_robot` 바인딩은 [`fleet_core.rs:1701`](../../../servers/fleet/src/fleet_core.rs) 에서
**첫 배차 시점에만** 걸린다(`entry().or_insert`). 즉 지금은 **주문이 지목한 로봇을 미션에
미리 묶는 경로가 없다** — `allocate_pinned` 은 `mission_robot` 에 **이미 있는 것만** 우선
배정하고, 없으면 일반 배정(아무 능력 로봇)으로 흐른다. ④-a 의 `OrderIntent::Move { robot }`
도 **필드만 있고 소비처가 없다**(§1-2 의 *"'110번을 보내라'는 이 경로를 탄다"* 는 서술은
아직 **미구현**이었다).

**→ ④-b-② 는 단순 미션 변환이 아니라 「배차 전 로봇 핀」이라는 기계를 세우는 슬라이스다.**

### 6-2. 범위 (4)

| | 무엇 | 근거 |
|---|---|---|
| 1 | **월드 `service_point` 플래그** — `RouteNode` + `Zone`(IR 계약, serde 기본 false) | 「안전한 곳」은 운영자가 노드·존에 찍는다(#153). `muster_point` 은 비상용이라 이 슬라이스 밖 |
| 2 | **배차 전 로봇 핀** — 주문이 지목한 로봇(`SoftwareUpdate.robots`·`Move.robot`)을 미션에 선-바인딩 | 6-1 의 구멍 |
| 3 | **SoftwareUpdate → 미션** — 대상 로봇마다 **가장 가까운 `service_point` 로 핀된 이동**. 도착하면 `current_task.is_none()` 거짓 → 배차 제외(충전과 같은 모양) | ④-a 계약 + §1-1 `charge_assignments` 선례 |
| 4 | **선택 로직 + 거부** — 최근접 `service_point`(그래프 거리). 없으면 거부(사유 후보 `NoServicePoint`) | |

**④-c**(그 다음) = Fleet→Solution 신호 + 설치 관통(주문 하나로 실제 업데이트).

### 6-3. 착수 시 정할 것 (AI 잠정 의견)

- `service_point` 표현 = **타입 불리언 필드**(`RouteNode`/`Zone`) vs 노드 constraint 문자열 vs
  ZoneTaxonomy 값 → **불리언 필드**(플래그 · 노드+존 대칭 · `Safety` 와 별개 축).
- 핀 = `mission_robot` 재사용 vs 별도 pre-pin 맵 → **인테이크에서 미션 생성 시 바인딩**이 자연.
- N로봇 = **N미션**(Order:Mission 1:N — 로봇마다 독립 주차) vs 1미션 N다리.

### 6-4. ②a 실행 기록 (#154) — 배차 전 핀 기계, Move.robot 소비처

> Master #154: ④-b-② 를 **②a(핀 기계 + `Move.robot` 소비처) / ②b(service_point + SoftwareUpdate)**
> 로 나눠 ②a 선착수. 핀은 새 기계라 **가장 짧은 경로**(Move)로 먼저 세워 증명한다.

**실사가 굳힌 것** — 핀은 `mission_robot` 재사용이 맞았다. `begin_tick` 이 이미
`gather_task_views().partition(|v| self.pinned_robot(v).is_some())` 로 **핀된 작업을 일반
스케줄러에서 떼어** `allocate_pinned` 에만 준다([`fleet_core.rs:1232`](../../../servers/fleet/src/fleet_core.rs)).
그동안 그 맵은 `confirm_dispatch` 에서만 채워져 **첫 배차 후에만** 존재했다 — 그래서
「주문이 지목한 로봇」을 미리 묶을 자리가 없었다. **인테이크에서 채우자 배정 코드는 한 줄도
안 바뀌고** 핀이 선다.

**한 것 (레이어별)**

| 레이어 | 무엇 |
| --- | --- |
| fleet 코어 | `RobotInput += serial_number: Option<String>` — 주문은 로봇을 **시리얼**(마스터데이터 조인키)로 지목하고 세션 `Uuid` 는 모른다. `resolve_robot(serial, inputs)` 가 둘을 잇는다 |
| fleet intake | 주문이 로봇을 지목했으면(`intent.pinned_robot()`) 해소해 두었다가 **`submit_order` 가 미션을 세운 직후** `mission_robot.entry(id).or_insert(uuid)` — 선-바인딩. `confirm_dispatch` 의 `or_insert` 는 이미 찬 칸을 존중(핀은 배차가 옮기지 않는다) |
| fleet admit | `Move { robot: Some(serial) }` 이 함대에 없는 로봇이면 **거부** — 조용히 다른 로봇에 배정하면 원장이 거짓을 말한다(#125 침묵 계약) |
| 거부 사유 | `RejectionReason::UnknownRobot` 신설 · 5곳 미러(order.rs enum/name/From · 포트 · proto `REJECTION_UNKNOWN_ROBOT=10` · serve 매핑 · order-sim=도달불가 None) |

**검증** — fleet lib **156**(+3) + serve **196**(+3) · order-sim **55** · 신규 **3**(지목 로봇만
배차 · busy 면 대기·무분산 · 유령 로봇 거부). clippy 0(base+serve, `--all-targets`) · fmt 0.

**의도적 경계 (「선언 ≠ 효과」 재발 방지)** — **소비처는 세우고 테스트했다**(intake 경로 +
`allocate_pinned`). 다만 **operator gRPC 전선은 `Move.robot` 을 아직 안 싣는다**(현재 `robot: None`
고정) — 상위가 로봇을 지목하지 않는다는 ADR-021 원칙 때문. 첫 실생산 생산자는 **②b 의
SoftwareUpdate**(로봇을 정당하게 지목)다. 전선 노출은 별도 결정으로 남긴다.

**②b 로 넘어가는 것** — `service_point` 월드 플래그 · SoftwareUpdate 의 `robots: Vec` 해소
(복수) · 최근접 `service_point` 선택 + `NoServicePoint` 거부.

### 6-5. ②b 실행 기록 (#155) — service_point + SoftwareUpdate → 주차·hold

> Master #155 결정 3건이 모양을 굳혔다: **① 도착 후 = 주차 후 계속 점유(hold)** · **② 전선
> 노출** · **③ `service_point` 는 RouteNode 만**(Zone 은 후속).

**한 것 (레이어별)**

| 레이어 | 무엇 |
| --- | --- |
| probe-world | `RouteNode += service_point: bool`(serde 기본 false·`skip_serializing_if` 로 기존 IR 무변). `RouteGraph::nearest_service_point(from)` — service_point 노드 중 그래프 거리 최소, **동점은 id 로**(결정성 게이트 TASK-139). 자기 자신이 service_point 면 비용 0 |
| fleet admit | `SoftwareUpdate { robots }` arm — intake 와 **같은 해소기**(`resolve_sw_update_targets`)로 판정: 미지목 로봇 `UnknownRobot`·닿는 service_point 없음 `NoServicePoint`. 판정과 구성이 어긋나지 않는다(#153 「선언 ≠ 효과」 차단) |
| fleet intake | `intake_software_update` — SW 업데이트는 **전용 경로**(일반 스텝 펼침이 못 만드는 모양). 로봇마다 최근접 service_point 로 **핀된 주차·hold 미션 1개**(Order:Mission 1:N), 각 미션을 제출 직전 `mission_robot.insert` 로 **선-바인딩**(배차 전 핀, ②a 기계) |
| 미션 모양 | `software_update_mission` = `navigate`(→park) → `software-update`(hold, park 에서·`release_id` param·nav 의존). **hold 는 자기완결 안 함** — 배차되면 `current_task` 를 점유해 도착 후에도 배차 풀 밖. 충전의 `charge` task 와 동형이되 **별도 맵 없이** `mission_robot` 핀 + `allocate_pinned` 로만 (Master 정정 ⓑ) |
| 전선 | proto `OrderKind += SOFTWARE_UPDATE(3)` · `SubmitOrderRequest += release_id(12), robots(13)`. serve 매핑 + **release_id 필수·robots 비면 `INVALID_ARGUMENT`**(빈 목록=조건 선택은 미구현이라 전선에서 막음). order-sim 은 운반만 내 무변(빈 필드) · **#215 에서 gRPC 는 `PERMISSION_DENIED` 로 바뀜(아래 E5)** |
| 거부 사유 | `RejectionReason::NoServicePoint` 신설 5곳 미러(order.rs enum/name/From · 포트 · proto `=11` · serve 매핑 · order-sim=도달불가 None) — ②a `UnknownRobot` 과 동형 |

**결정 (Master #155 + AI)**

| # | 결정 | 근거 |
|---|---|---|
| **E1** | **도착 후 hold** (drive-only 기각) | 정비 베이로 보낸 로봇이 딴 일 받으러 안 감(현장 직관·Master ⓑ). hold task 가 도착 후에도 점유. ②b 엔 ④-c 가 없어 **미션이 안 닫히고 계속 주차**(tracer 로 정상) |
| **E2** | **hold = 미션 후행 task** (별도 보류 맵 기각) | Master ⓑ *"미션 자체가 붙든다"*. 새 맵 없이 `mission_robot` 핀 + `allocate_pinned` 이 nav·hold 를 그 로봇에만 준다 |
| **E3** | **N미션 (Order:Mission 1:N)** | 로봇마다 독립 주차. 각기 다른 최근접 service_point·독립 핀이라 1미션 N다리로 안 묶인다 |
| **E4** | **service_point = RouteNode 불리언** (Zone 후속) | 라우팅은 노드-노드라 최근접 대상이 노드. Zone(영역→포함 노드 확장)은 필요 시 후속 (Master #155 ③) |
| **E5** | **전선 노출** (§6-4 「별도 결정」 해소) | §6-4 예고 *"첫 실생산 생산자 = ②b SoftwareUpdate"*. 관제 화면(④-d, 시안 대기) 전이라도 gRPC 로 관통 검증. robots 빈 목록은 전선 거절 · **#215 Master 결정으로 거둠(리뷰 004 R2)**: 콘솔 `POST /orders`(Administrator 게이트)가 선 뒤로 gRPC 입구는 서비스 인증서만 증명하므로 소프트웨어 업데이트 주문을 `PERMISSION_DENIED` 로 거절한다. 업데이트는 사람의 결정이고 입구는 콘솔 하나다. enum 값 · 필드 번호는 wire 호환을 위해 남긴다 |

**검증** — probe-world **57**(+2 최근접) · fleet lib **160**(+4) + serve **202**(+6, 신규 6 = 코어 4·전선 2) ·
order-sim **55** · clippy 0(base+serve `--all-targets`) · fmt 0.

**의도적 경계 (「선언 ≠ 효과」 재발 방지)** — **핀·주차·hold·거부·전선은 세우고 테스트했다.**
다만 **④-c 미탑재**: (a) `software-update` hold task 의 **차량측 의미**(로봇 어댑터가 이 타입을
어떻게 다루나)와 (b) **실제 설치 + hold task 완료 → 미션 닫힘**은 ④-c 몫이다. ②b 에선 hold 가
안 닫혀 로봇이 **무기한 주차**(sim 관통 시 정상 — ④-c 가 닫을 때까지 대기). **다중프로세스
실기동 미실시**(②a·#153 과 같은 부류, 인프라 가용 시).

**④-c 로 넘어가는 것** — Fleet→Solution 신호(FleetSignalService, ADR-048 §B-2) + 설치 관통
(주문 하나로 실제 업데이트) + hold task 완료 배선. `muster_point`(비상 대피)·Zone.service_point 는
별도 트리거.

---

## 7. ④-c 착수 설계 (#155 실사 — 다음 슬라이스)

> ADR-048 §B-2 채택안: **Solution 단독**(관제는 안전을 만들고 **신호만 넘긴다**). ⚠ **Fleet →
> Solution 이라는 새 방향의 형태는 미정** — ADR-048 §Consequences 가 *"형태는 미정(TASK-064
> 착수 시)"* 로 남겼다. 이 절이 그 형태를 정하고 착수 지점을 고정한다.

### 7-1. 실사 — 집이 이미 든 것과 없는 것

| | 있나 | 근거 |
| --- | --- | --- |
| 안전한 곳 주차 + hold (채널 1 「보내고 붙잡는다」) | ✅ **②b** | hold task 가 로봇을 붙든다 |
| agent 설치 파이프라인(`Stage`→`Install`→`Alive`) | ✅ **③ (#144)** | `agent.proto` 4 RPC · agent 측 `install`/`stage` · Solution `ReleaseDelivery`(바이트 당김). 실기동 관통(4프로세스) |
| Solution 인바운드 gRPC(47420, mTLS) | ✅ **②-b·③-a** | `AgentReportingService` + `ReleaseDeliveryService`. **agent 를 위한 표면**이다 |
| 설치본 ↔ 그 호스트 agent 잇는 줄 | ✅ **TASK-065/160** | `sw_instances.agent_id`·`agent_instance_id`. `sw_operations` 가 이 줄로 Control 을 건다 |
| **Fleet → Solution 방향** | ⛔ **없다** | 지금은 `Solution → Fleet`(`fleet_client`, InitFleet)만. Fleet 은 Solution 의 gRPC **클라이언트가 아니다** |
| **신호 → 설치 트리거** | ⛔ **없다** | 설치를 실제로 **거는**(agent.Install 을 호출하는) 생산 코디네이터가 없다 — #144 실기동은 example 바이너리였다 |
| **설치 완료 → hold 닫힘** | ⛔ **없다** | hold task 를 완료시키는 주체가 없다(②b 경계) |

### 7-2. 구조 — 한 주문이 실제 업데이트가 되기까지

```mermaid
sequenceDiagram
    participant U as Upstream/관제
    participant F as Fleet
    participant S as Solution
    participant A as agent (그 로봇 호스트)
    U->>F: SoftwareUpdate{release, robots}
    Note over F: ②b — 로봇마다 최근접 service_point 로 핀·주차·hold
    F->>F: hold task 배차(로봇 도착·안전 확보)
    rect rgb(255,243,224)
    F->>S: ① Signal{robot serial, release, parked}  ⚠새 방향
    end
    Note over S: 설치본·agent 조회(sw_instances.agent_id)
    S->>A: ② Stage(release)  (③ 파이프라인)
    S->>A: ② Install(manifest)  (안전 AND — 아래 축 QuerySafety)
    A-->>S: InstallProgress … Alive
    rect rgb(232,245,233)
    S->>F: ③ Done{robot, release}  ⚠되돌아오는 방향
    end
    F->>F: hold task 완료 → 미션 닫힘 → 로봇 배차 풀 복귀
```

**주황·초록 = 이 리포에 없는 두 방향.** 나머지는 ③ 파이프라인에 얹는다.

### 7-3. 하위 슬라이싱 (AI 제안 — ④-c 가 한 세션 크기가 아니다)

| | 무엇 | 관통 판정 |
| --- | --- | --- |
| **④-c-①** | **Fleet→Solution 신호**(새 방향 tracer) — Fleet 이 hold 시작 시 Solution 에 신호, Solution 이 **받아 원장에 세운다**(「업데이트 준비됨」). 설치는 아직 | 신호가 도착해 Solution 원장에 선다. 음성 대조 = 미등록 로봇 신호는 거절 |
| **④-c-②** | **설치 관통** — Solution 이 신호를 받아 그 로봇 호스트 agent 에 `Stage`+`Install`(③ 파이프라인 + 안전 AND). 실제 설치 | 신호 하나로 agent 가 뜨고 `Alive` |
| **④-c-③** | **완료 loopback** — 설치 완료 → Solution→Fleet `Done` → hold task 완료 → 미션 닫힘 → 로봇 복귀 | 주문 하나로 로봇이 나갔다 **돌아온다** |

**AI 의견 = 이번 세션 ④-c-①.** 새 방향(Fleet→Solution)이 ②·③의 입력이라, 방향을 먼저 tracer 로
세워야 되돌릴 것이 안 생긴다(②b 가 ②a 핀 기계를 먼저 세운 것과 같은 규율).

### 7-4. 결정 (Master #155 + AI)

| # | 결정 | 근거 |
| --- | --- | --- |
| **G1** | ✅ **신호 = gRPC 신규 서비스 `FleetSignalService`**(Solution 호스트, Fleet 이 클라) | ADR-047 §Decision 4 *"새 신뢰 체계를 만들지 않는다"* + ②-b mTLS 인바운드와 형제. REST(B)·이벤트축(C) 기각 |
| **G2** | ✅ **Fleet 전용 신규 포트** (Master #155) | 47420 은 *"agent 를 위한"* 표면 — Fleet(다른 피어)을 섞으면 청중이 갈린다. 청중 분리 > 포트 절약 |
| **G3** | ✅ **신호 = robot serial + release_id** | Fleet 은 serial 만 안다(로봇 세션). serial→sw_instance→agent 조회는 **Solution 몫**(그 줄을 Solution 이 소유) |
| **G4** | ✅ **④-c-① = 신호 tracer 만** (Master #155) | ②b 규율(방향 먼저). 설치 ②·완료 loopback ③ 이월 |

### 7-5. 범위 밖 (④-c-①)

- **실제 설치**(②)·**완료 loopback**(③) — 다음 슬라이스.
- **`software-update` hold task 의 차량측 의미** — ④-c-② 에서 agent 가 이 타입을 어떻게 다루나와 함께.
- **④-d 화면**([+ 주문 추가] SW 업데이트 다이얼로그) — 시안 대기.

### 7-6. ④-c-① 실행 기록 (#155) — 방향이 실물이 됐다

**한 것 (레이어별)**

| 레이어 | 무엇 |
| --- | --- |
| proto | `fleet_signal.proto` 신설(`probe.fleetsignal`) — `FleetSignalService.RobotReadyForUpdate{robot_serial, release_id} → {accepted, reason}`. build.rs + probe-proto 모듈 등록 |
| Solution 인바운드 | `serve_fleet_grpc` — **agent 표면(47420)과 다른 포트**(`SOLUTION_FLEET_GRPC_ADDR`, 기본 47421). TLS/CA 는 agent 표면과 같은 규칙(ADR-047 §4 신뢰 재사용) |
| Solution 핸들러 | `FleetSignal` — serial→`robot_instances` 해소(없으면 `accepted=false, reason="unknown_robot"`), `sw_update_signals` 에 기록. 마이그레이션 **0035**(감사 표 · FK CASCADE) + `MIGRATION_COUNT` 34→35 |
| Fleet 코어 | `TickDecision += signals: Vec<UpdateReadySignal>` · `software-update` hold task 가 **배차되는 순간**(도착·주차) 신호 방출, `signaled_holds` 로 **한 번만**. 코어는 순수(신호는 데이터) |
| Fleet 런타임 | `signal_tx: Option<mpsc::UnboundedSender>` — 코어가 낸 신호를 채널로 흘린다. **fire-and-forget**(틱을 안 막는다). tonic 은 코어·런타임 밖 |
| Fleet serve | `spawn_signal_forwarder` — 채널을 비우며 각 신호를 Solution `FleetSignalService` 로 gRPC(`FLEET_SOLUTION_SIGNAL_ADDR` 설정 시만). 연결은 호출당(로봇 주차는 스트림이 아니다) |

**결정 (실행 중)**

| # | 결정 | 근거 |
|---|---|---|
| **H1** | **신호 방출 = 코어, 전송 = 런타임/serve** | 코어는 순수해야 테스트된다(`TickDecision.signals` 단위 검증). I/O 는 어댑터. 「hold 배차 = 도착·주차」가 도메인 트리거라 코어가 안다 |
| **H2** | **채널(mpsc) fire-and-forget** (port trait 기각) | async-trait 이 base dep 아니고, 신호는 **보고**지 게이트가 아니다 — 실패는 로그, 틱은 안 막는다. ④-c-③ 완료 loopback 이 원장에서 화해한다 |
| **H3** | **연결 호출당** (풀·재사용 기각) | 로봇 주차는 저빈도 이벤트. 스트림·풀은 과설계 |
| **H4** | **평문(http://)** (④-c-① tracer) | TLS/mTLS(agent 표면과 동형)는 ④-c-② 경화. tracer 는 방향·판정을 본다 |

**검증** — probe-proto 빌드 · fleet lib **161**(+1, 통과) + serve **203**(+1) · solution **107**(마이그레이션
가드 34→35) · clippy 0(fleet base+serve·solution·proto `--all-targets`) · fmt 0.

**의도적 경계 (「선언 ≠ 효과」)** — 코어 신호 방출은 **단위 테스트로 통과**(`a_parked_robot_signals_solution_once`).
Solution 서비스·핸들러·통합 테스트(`fleet_signal.rs` — 아는 로봇 기록 + 유령 거절)는 **컴파일되고
DB 게이트**다 — **이번 세션 미실행**(Docker 데몬 미기동, `TEST_DATABASE_URL` 없음). CI/DB 가용 시 실행
(②a·②b·#153 과 같은 인프라 게이트 부류). **다중프로세스 실기동**(Fleet→Solution 실전송)도 그때.

**④-c-② 로 넘어가는 것** — 신호를 받아 그 로봇 호스트 agent 에 `Stage`+`Install`(③ 파이프라인 +
안전 AND) · `software-update` hold task 의 차량측 의미 · 전송 mTLS 경화.

---

## 8. ④-c-②-a 착수 설계 + 실행 기록 (#156) — 신호가 설치를 건다

> Master #156: ④-c-② 를 **②-a(설치 트리거) / ②-b(mTLS 경화) / ③(완료 loopback)** 으로 나눠
> **②-a 선착수**. tracer 규율(방향/트리거를 먼저 세운다).

### 8-1. ⚠ 실사가 §7-1 을 갱신했다 — 설치 기계는 **이미 있다**

§7-1 은 *"설치를 실제로 거는 생산 코디네이터가 없다 — #144 실기동은 example 바이너리였다"* 로
적었다. **그 사이 `sw_operations.rs`(TASK-160 슬라이스 1, 8/9 커밋)가 그 자리를 세웠다** — 사람이
화면에서 누르면 `install_one` 이 `resolve`(설치본→호스트 agent) → `resolve_artifact`(OS 하나가
빌드를 집는다) → `connect` → `Stage`+`Install` 을 **REST 로** 건다. 즉 없는 것은 「설치 구동」이
아니라 **신호로 그것을 자동으로 거는 트리거**뿐이다.

〔같은 교훈 네 번째〕 메모리 `master-data-and-capability-are-the-machine` — 신설 전에 있는 것부터
센다. ②-a 는 새 설치 기계를 짓지 않고 **그 기계를 재사용**한다.

### 8-2. 무엇이 새로 서나 (표)

| 조각 | 무엇 | 재사용/신규 |
| --- | --- | --- |
| **추출** | `sw_operations` 의 Stage+Install 코어를 `stage_and_install(client, artifact, basis, cfg)` 로 뽑음 | REST(`HumanAtSite`)와 코디네이터(`FleetPrepared`)가 **같은 문장**을 쓴다(#146 「원장 쓰는 문장 두 벌」 방지) |
| **트리거** | `sw_update_installer` 워커 — `pending` 신호를 집어(`FOR UPDATE SKIP LOCKED`) 민다 | 신규. janitor(`staging_janitor`·`fail_orphaned_jobs`) 형제 |
| **해소** | (로봇 시리얼 + 릴리즈) → 그 로봇이 **이미 돌리는 같은 계열의 설치본** → `resolve`(호스트 agent·OS) → `release_id`+OS 로 아티팩트 | `sw_operations::resolve` 재사용 + 4단 조인 신규 |
| **안전 근거** | `SAFETY_BASIS_FLEET_PREPARED` | proto·agent(`install::admit`) 이미 완성(#144) — 침묵=미도달 판정이 이미 선다 |
| **상태 기계** | `sw_update_signals` 에 상태 축(마이그레이션 0036): `pending`→`installing`→`installed`/`failed` + 사유 | 0035 감사 로그를 상태 기계로 |

### 8-3. 결정 (Master #156 + AI)

| # | 결정 | 근거 |
| --- | --- | --- |
| **I1** 〔Master〕 | **②-a 만** (mTLS·loopback 이월) | tracer 규율 — 트리거를 먼저 세운다 |
| **I2** | **워커(폴링) — 핸들러 인라인 아님** | Fleet 은 fire-and-forget(④-c-① H2) — 신호 ack 를 256 MB 설치로 막으면 안 된다. 원장의 pending 은 **재시작에도 산다**(도중 끊긴 설치를 프로세스 죽음이 안 잊는다) |
| **I3** | **설치 기계 추출·재사용** | 두 벌이면 프로토콜 필드 변경 시 갈라진다(#146). 다른 것은 안전 근거 하나뿐 |
| **I4** | **해소 = 로봇이 이미 돌리는 그 계열의 설치본** | 첫 설치(그 계열을 처음 까는 것)는 사람이 현장에서 판정한다(TASK-065). 신호는 **갱신**만 건다 |
| **I5** | **release_id = `sw_releases.id`(UUID)** | 관제가 넘긴 릴리즈를 카탈로그의 릴리즈로 해소. 파싱·존재 실패는 사유로 기록 |
| **I6** | **재시작 고아(`installing`) = 실패로 닫음(재시도 아님)** | 부분 설치가 어디까지 갔는지 모르는 채 다시 걸지 않는다 — 사람이 보고 다시 신호(`fail_orphaned_jobs` 판정) |

### 8-4. 실행 기록 (레이어별)

| 레이어 | 무엇 |
| --- | --- |
| 마이그레이션 | **0036** — `sw_update_signals += status·failure_reason·attempted_at·completed_at` + CHECK(4값) + pending 부분 인덱스. `MIGRATION_COUNT` 35→36 |
| sw_operations | `stage_and_install` 추출(pub(crate)) · `Target`/`resolve`/`connect`/`ControlClient` pub(crate) 노출 · `install_one` 이 그것을 `HumanAtSite` 로 호출 |
| sw_update_installer(신설) | 워커 `run`(시작 시 `reclaim_orphaned` → 틱마다 pending 바닥까지) · `claim_next`(oldest)·`claim_by_id`(테스트/재시도 손잡이) · `drive`(4단 해소 → `FleetPrepared` 설치) · `process`/`mark`(결과 확정) |
| serve | 워커 spawn(`installer_pool`) — janitor 옆 |
| lib | 모듈 등록 |

### 8-5. 검증 — **실제 DB 로 돌렸다** (스킵 아님)

Master 가 도커를 켜서(#156) DB 게이트를 열었다. probe-solution-server **lib 107** + **통합 109**
전부 그린 — 신규 `sw_update_install` **2**(해소 4단 관통→agent 붙기 실패로 증명 · 양성 대조 2:
계열 미보유·릴리즈 아님 · 고아 회수) · `fleet_signal` **1**·`sw_instances` **14** 유지(추출이 REST
경로를 안 깼다). clippy 0(base+`test-support` `--all-targets`) · fmt 0.

**리졸루션 SQL 4단 조인이 실제 스키마에서 증명됐다** — ②b·④-c-① 이 DB 게이트로 못 돌린 것을
이번엔 돌렸다. `resolution_reaches_the_agent_and_records_each_outcome` 이 (릴리즈→계열→설치본→
호스트 agent→OS 빌드)를 다 풀고 죽은 주소에서 *"agent 가 안 답했다"* 로 실패 — 그 실패가 곧
「해소가 agent 붙기까지 갔다」의 증거다.

### 8-6. 의도적 경계 (「선언 ≠ 효과」 재발 방지)

**핀·해소·트리거·상태 기계는 세우고 실제 DB 로 테스트했다.** 다만:

- **다중프로세스 실설치 미실시** — *"신호 하나로 agent 가 뜨고 `Alive`"* 는 로봇 호스트 agent
  프로세스가 필요하다. 이번엔 그 앞(죽은 주소=붙기 실패)까지 봤다. 관통 판정은 3서버+agent
  실기동 시.
- **mTLS 경화 이월(②-b)** — agent 에 붙는 채널은 `sw_operations::connect` 를 그대로 써서 평문
  (④-c-① 신호 전송도 평문 tracer). 경화는 ②-b.
- **완료 loopback 이월(③)** — 설치가 `installed` 로 서도 **관제 hold 는 안 풀린다**. Fleet 으로
  되돌아가는 방향(`Done` → hold task 완료 → 로봇 복귀)은 ④-c-③.
- **`software-update` hold task 차량측 의미** — agent 가 이 타입을 어떻게 다루나는 ③ 과 함께.

**④-c-②-b/③ 으로 넘어가는 것** — mTLS 경화(신호+설치 채널) · 완료 loopback · hold 차량측 의미 ·
로봇 첫 설치(현재는 「계열 미보유」로 거절, 사람이 현장에서 판정 TASK-065).

---

## 9. ④-c-③ 착수 설계 + 실행 기록 (#156) — 완료 loopback (로봇이 돌아온다)

> Master #156: ④-c-③ 을 **한 슬라이스**로. §7-2 시퀀스의 **초록 화살표**(Solution→Fleet `Done`) —
> ④-c-①(Fleet→Solution 신호)의 **역방향**. 설치가 끝나면 관제의 hold 를 풀어 로봇을 배차 풀로 돌린다.

### 9-1. ⚠ 실사가 계획을 정정했다 — 「전용 포트」가 아니라 **있는 채널**

착수 계획은 ④-c-① 대칭으로 **Solution→Fleet 전용 신규 포트**를 제안했다(Master #155 청중 분리).
**실사하니 그 대칭이 틀렸다** — Fleet 의 gRPC 표면 주석(`serve.rs`)이 *"server-to-server: Solution and
order-sim submit missions and orders over it"* 라고 적혀 있고, **Solution 은 이미 그 포트를 부른다**
(`fleet_client::commission_robots` → `FleetService::InitFleet`). ④-c-① 이 Solution 쪽에 전용 포트를 둔 건
거기 청중이 **agent(47420) vs Fleet** 로 갈렸기 때문인데, **Fleet 쪽은 Solution 이 이미 청중**이다.
전용 포트는 오히려 *"Solution 이 관련된 두 목적으로 Fleet 을 두 포트에서 부른다"* 로 **덜 일관**된다.

→ loopback 은 **기존 `FleetService` 에 RPC 하나**(`SoftwareUpdateInstalled`)로 얹고, Solution 의 기존
`fleet_client` 가 함수 하나를 얻는다. 새 포트·새 서비스·새 클라이언트 **0**. 〔메모리
`master-data-and-capability-are-the-machine` — 있는 채널부터 센다. 계획의 선언을 실사가 정정한 자리.〕

### 9-2. 구조 — 한 주문이 왕복을 닫기까지

| 조각 | 무엇 |
| --- | --- |
| **Solution 발신** | `sw_update_installer` 가 설치를 `installed` 로 확정한 뒤 `fleet_client::report_software_update_installed(serial, release)` 호출. **best-effort**(설치는 이미 원장에 섰다 — 못 닿으면 로봇은 hold 된 채 재시도 대기, done 을 되돌릴 이유 아님) |
| **전선(기존 FleetService)** | proto `FleetService += SoftwareUpdateInstalled{robot_serial, release_id} → {released, reason}`. Solution 이 이미 부르는 포트 |
| **Fleet 수신** | `FleetGrpc::software_update_installed` → `ServerCommand::SoftwareUpdateInstalled` → `apply_command` → `runtime.complete_software_update` → 코어 |
| **Fleet 코어** | `complete_software_update(serial, release)` — 미션 source 의 `(kind=software_update, robot=serial, release_id)` 로 그 로봇의 **dispatched `software-update` hold task** 를 찾아, `apply_robot_event(TaskCompleted)` 와 **같은 문장**으로 완료(Dispatched 면 start 먼저) → `finish_tick` 이 미션 완료·`release_mission` 이 핀 해제 → **로봇 복귀** |

### 9-3. 결정

| # | 결정 | 근거 |
| --- | --- | --- |
| **J1** 〔Master〕 | ③ **한 슬라이스** | 방향(Solution→Fleet) + 코어 완료 + 양측 배선을 함께 세워야 왕복이 닫힌다 |
| **J2** 〔실사 정정〕 | **기존 FleetService 재사용**(전용 포트 기각) | Solution 은 이미 Fleet gRPC 의 청중(InitFleet). §9-1 |
| **J3** | 완료 = `apply_robot_event(TaskCompleted)` 코어 기계 재사용 | 두 벌이면 갈라진다(#146). hold 는 Dispatched|InProgress 만 닫는다(아직 주차 전이면 「닫을 것 없음」) |
| **J4** | (serial, release) 로 매칭, `Ok(false)`=닫을 것 없음 | 신호가 실은 그 쌍. 낡은/중복 loopback 은 엉뚱한 task 를 안 닫고 조용히 무시 |
| **J5** | Solution 발신 **best-effort** | 설치는 done, 원장에 섰다. 못 닿으면 hold 유지(재시도)지 done 을 되돌리지 않는다(④-c-① H2 fire-and-forget 과 같은 철학) |

### 9-4. 실행 기록 (레이어별)

| 레이어 | 무엇 |
| --- | --- |
| proto | `fleet.proto` `FleetService += SoftwareUpdateInstalled` + 두 메시지 |
| Fleet 코어 | `complete_software_update`(미션 source 매칭 → hold 완료 → 로봇 복귀) |
| Fleet runtime | `complete_software_update` 위임 |
| Fleet serve | `ServerCommand::SoftwareUpdateInstalled` + `apply_command` arm + `FleetGrpc::software_update_installed` 핸들러 |
| Solution | `fleet_client::report_software_update_installed`(FLEET_GRPC_URL, best-effort) · `sw_update_installer::process` 가 `installed` 뒤 호출 |

### 9-5. 검증 — 실제 DB + Fleet 코어 단위

- **Fleet lib 162**(+1 코어 테스트 `an_installed_update_releases_the_hold_and_returns_the_robot`: 주차·hold →
  loopback → hold 완료 → 미션 Completed → 핀 해제. 음성 대조 2: 낡은 release·유령 로봇은 `Ok(false)`,
  hold 그대로) + serve 테스트 그린. clippy 0(lib+serve `--all-targets`)·fmt 0.
- **Solution lib 107 + 통합 109**(실제 DB) — fleet_client 확장이 기존 스위트 무변. clippy·fmt 0.
- 워크스페이스 빌드 클린(order-sim·agent 등 proto 소비자 전부).

### 9-6. 의도적 경계 (「선언 ≠ 효과」)

**코어 완료·전선·발신은 세우고 실제로(코어 단위 + 실 DB) 테스트했다.** 다만:

- **다중프로세스 실기동 미실시** — Solution 발신이 실제 Fleet 에 닿아 hold 가 닫히는 **한 프로세스 왕복**은
  Fleet+Solution(+로봇 어댑터) 실기동이 필요하다(②-a·④-c-① 부류). 코어 완료는 단위로 관통 증명, 발신은
  컴파일+FLEET_GRPC_URL 미설정 시 skip 경로까지.
- **mTLS 이월(②-b)** — loopback 도 평문(기존 FleetService 채널 규칙 그대로).
- **hold task 차량측 의미** — 로봇 어댑터가 `software-update` task 를 어떻게 다루나(홀드만)는 실로봇
  어댑터(#150) 도래 시. 코어는 Dispatched/InProgress 둘 다 닫아 그 미정에 안전.
- **발신 실패 재시도** — best-effort 라 못 닿으면 hold 유지. 자동 재시도(주기 워커)는 후속.

**남은 ④-c** — ②-b(mTLS 경화, 신호+설치+loopback 채널) · `muster_point` · 로봇 첫 설치 자동화(현재 사람 판정).

---

## 10. ④-c-②-b 착수 설계 + 실행 기록 (#156) — 전송 mTLS (스킴을 한 곳에서)

> Master "이어가자" → **④-c-②-b**. ④-c 의 세 채널이 평문 tracer 로 서 있었다: 설치 붙기(installer→agent) ·
> 신호(Fleet→Solution) · loopback(Solution→Fleet). 이것들을 agent 표면과 같은 mTLS 규칙(ADR-041·047)에 태운다.

### 10-1. ⚠ 실사가 범위를 다시 그렸다 — "세 채널 평문"이 아니었다

`probe_tls::grpc::endpoint(url)` 은 **환경에 TLS 재료(CA)가 있으면 클라이언트 TLS(있으면 mTLS)를 자동으로
붙인다** — 단 url 이 `https://` 여야 하고, `http://` 인데 재료가 있으면 **에러로 막는다**(인증서를 갖춰 놓고
평문으로 나가는 것을 차단). 그래서 채널마다 상태가 달랐다:

| 채널 | 클라이언트 | 상태 |
| --- | --- | --- |
| **loopback**(Solution→Fleet) | `fleet_client::connect(FLEET_GRPC_URL)` | ✅ **이미 TLS-aware** — 운영자가 URL 스킴을 정하고 `endpoint` 가 재료를 붙인다. ④-c-③ 이 이 채널을 재사용해 **공짜로 경화**됐다 |
| **agent 붙기**(Solution→agent) | `sw_operations::connect` | ⛔ `http://{addr}` **하드코딩** — mTLS 켜면 `endpoint` 가 막아 **조용히 죽는다** |
| **agent 발견**(Solution→agent) | `agent_discovery`(observe_state·pull_host_info) | ⛔ **같은 하드코딩** — 제어 표면과 같은 자리인데 mTLS 면 발견이 죽는다 |
| **신호**(Fleet→Solution) | `report_ready` | ⛔ `FleetSignalServiceClient::connect(http://{addr})` — `endpoint` 도 안 쓰고 직결 |

**서버 쪽은 이미 다 준비됐다** — agent 제어 표면(agent `serve`)·Solution 신호 표면(`serve_fleet_grpc`)·Fleet gRPC
(`serve_all`) 전부 재료 있으면 client-cert 요구하며 서빙한다. **없던 것은 클라이언트가 스킴을 손으로 박아
서버와 어긋난 것**뿐이다. 이게 `grpc.rs` 첫 주석의 *"복제하면 한쪽만 mTLS 를 켜고 조용히 죽는다"* 그대로다.

### 10-2. 결정 — 스킴 결정을 한 곳에 모은다

| # | 결정 | 근거 |
| --- | --- | --- |
| **K1** | **`probe_tls::grpc::endpoint_for(addr)` 신설** — 스킴을 환경 TLS 재료로 정한다(있으면 `https`, 없으면 `http`) → `endpoint` 에 넘긴다 | 스킴을 호출부마다 손으로 적으면 언젠가 한 곳만 어긋난다. **바 호스트·포트만 든 자리**(원장에서 `ip:port` 읽어 오는 설치·발견·신호)의 공용 진입점 |
| **K2** | **하드코딩 4곳 전부 교체** | agent 붙기(1) + 발견(2)은 **같은 제어 표면**이라 함께 안 고치면 mTLS 가 반만 선다. 신호(1). loopback 은 이미 됨 |
| **K3** | 클라이언트·서버가 **같은 재료 존재**에 키를 맞춘다 | 재료 있으면 클라 `https`+서버 TLS, 없으면 둘 다 평문 — 채널 안에서 반쪽 상태가 안 생긴다 |

### 10-3. 실행 기록 (레이어별)

| 레이어 | 무엇 |
| --- | --- |
| probe-tls | `grpc::endpoint_for(addr)`(스킴 선택 + `endpoint`) · 순수 `scheme(bool)` 시머 + 단위 테스트 |
| solution | `sw_operations::connect` · `agent_discovery::{observe_state, pull_host_info}` → `endpoint_for` |
| fleet | `bin/serve.rs::report_ready` → `endpoint_for`(직결 제거) · `Cargo.toml` probe-tls `features=["grpc"]`(server transport 만 쓰던 크레이트가 클라 헬퍼도 얻는다) |

### 10-4. 검증

- **probe-tls 9**(신규 `scheme_follows_material_presence` — 순수, env-race 없음: 재료 있으면 `https`(그래야
  `endpoint` 가 안 막힘), 없으면 `http`).
- **Solution lib 107 + 통합 109**(실 DB) — `agent_discovery` 6 포함 전부 그린. **평문 경로 보존 증명**(재료 없는
  테스트 환경 → `http`, 이전과 동일).
- **Fleet serve 그린** · 워크스페이스 빌드 클린 · clippy 0(probe-tls `--all-features`·solution·fleet serve)·fmt 0.

### 10-5. 의도적 경계

**스킴 결정은 순수 테스트로, 평문 경로는 전 스위트로 증명했다.** 다만 **실제 mTLS 핸드셰이크**(재료를 걸고
https 로 서버와 왕복)는 인증서 + 다중프로세스가 필요해 미실시 — `endpoint` 의 https+TLS 경로는 `probe-tls`
`handshake` 스위트가 이미 덮고, `endpoint_for` 는 그 앞의 스킴만 고른다. 실 핸드셰이크는 다중프로세스 실기동과
같은 게이트.

**이것으로 TASK-064 ④ 백엔드 축이 관통했다** — 주문(④-a) → 작업양식/주차·hold(④-b) → 신호·설치·복귀·전송
경화(④-c). **남은 것은 ④-d**([+ 주문 추가] SW 업데이트 다이얼로그, 이월 B11, 💬 시안 대기) + `muster_point` ·
로봇 첫 설치 자동화(현재 사람 판정) · 실제 mTLS/다중프로세스 실기동.

---

## 11. ④-d 착수 설계 + 실행 기록 (#157) — 사람이 주문을 낸다 (콘솔 다이얼로그)

> Master #157: 시안 완료 → ④-d. **브리지 = Fleet HTTP 직결 · 범위 = 브리지+다이얼로그 한 슬라이스**(결정 2건).

### 11-1. ⚠ 실사가 「다이얼로그만 없다」를 정정했다 — 주문 제출 경로가 없다

시안 배경은 *"전선(gRPC `SubmitOrder`)까지 서 있어 없는 것은 다이얼로그뿐"* 이라 적었다. **실측은 다르다** —
`submit_order` 는 **Fleet gRPC 전용**이고, 브라우저가 닿는 표면(Fleet HTTP `/ws`·`/rewind`, Solution `/api/v1`)
어디에도 주문 제출이 없다. `OperationsPanel` 이 이미 *"명령은 전부 gRPC 라 브라우저가 닿지 못한다(#122)"* 로
[+ 주문 추가]를 비활성으로 뒀다. **이미 예고된 부채** — **B33**(라이브 오더 수동 발행 = 관제 화면 · **ADR
후보**) · **B27**(`OrderSource` 관제/사람 계층 없음) · **B11**. 〔메모리 `declared-is-not-effective`·
`master-data-and-capability-are-the-machine` 의 재적용 — 있는 채널부터 세고, 설계 서사의 약속을 실사로 확인.〕

**⇒ ④-d = 다이얼로그(프론트) + 주문 제출 REST 브리지(백엔드) + `OrderSource::Console`(B27).**

### 11-2. HTTPS/WSS — 브리지는 공짜로 경화된다 (Master 질의)

Master: *"Fleet HTTP 직결인데 HTTPS/WSS 는?"* → Fleet 의 브라우저 표면(`ws_router`)은 **하나의 TLS 결정으로
gRPC 와 함께** 서빙된다(`serve.rs`, ADR-041 *"한쪽만 암호화 = 이름뿐"*). 재료 있으면 WSS/HTTPS, 없으면
평문+*"must not ship"* 경고. 브라우저 표면은 client-cert 안 받고(ADR-029) 토큰으로 인증. `POST /orders` 를
같은 `ws_router` 에 얹으면 `/ws` 가 WSS 일 때 **자동 HTTPS** — 클라도 rewind 처럼 `FLEET_WS_URL` 에서 스킴을
파생해 한 env 가 ws·rewind·orders 셋을 함께 몬다. **별도로 지을 HTTPS 없음.**

### 11-3. 결정 (Master #157 + AI)

| # | 결정 | 근거 |
| --- | --- | --- |
| **L1** 〔Master〕 | **브리지 = Fleet HTTP 직결** (Solution 프록시 기각) | 콘솔이 이미 Fleet 직결(WS)·admit 거부가 동기로 돌아와야 다이얼로그가 제자리 표시 |
| **L2** 〔Master〕 | **브리지+다이얼로그 한 슬라이스** | ④-d 목적이 사람이 낼 화면이라 반쪽이면 못 씀 |
| **L3** | **`ServerCommand::SubmitOrder` 직접 명령** (멀티-host 기각) | 단일 host 모델이 drain·취소·상태까지 관통 — 멀티 host 는 슬라이스 초과. 콘솔은 upstream 어댑터가 아니라 직접 명령이라 `HostSystem::Console` 불요, `OrderSource::Console` 만 |
| **L4** | **`process_order` 로 admit 본문 추출** | host-drain 과 콘솔이 같은 admit 을 써야 판정이 안 갈린다(#146). host 보고만 `report_outcome` 로 분리 — 콘솔은 제출자가 동기로 읽어 upstream 보고 대상이 없다 |
| **L5** | **거부 = 200 + `accepted:false`** (4xx 기각) | 거부는 잘못된 요청이 아니라 세계의 판정(ADR-034). 누락(wire: release/robots)만 400 |
| **L6** | **admit granularity = 주문 단위 사유** (per-robot 후속) | `resolve_sw_update_targets` 가 첫 실패 로봇에서 단일 사유. 화면이 아는 unknown-serial 은 클라가 per-robot 로 잡아 시안에 근접 |

### 11-4. 실행 기록 (레이어별)

**백엔드**(`a19c541`): `order.rs`(`OrderSource::Console`) · `fleet_core.rs`(`process_order` 추출 ·
`reject_order`/`report_outcome` 분리 · `submit_console_order` · +코어 테스트 3) · `runtime.rs`
(`submit_console_order` + `robot_states` 추출) · `serve.rs`(`ServerCommand::SubmitOrder` + `POST /orders`).
**프론트**(`21ca09e`): `orderApi.ts`(신설+test) · `OrderDialog.tsx`(신설) · `OperationsPanel.tsx`([+ 주문 추가]
활성화) · `FleetView.tsx`(상태+알림) · locales ko/en/zh. **E2E**(`09f6aff`): `order-dialog.spec.ts`.

### 11-5. 검증 — 실 브라우저까지

- **백엔드**: fleet lib **165**(+3) + serve **207** · clippy 0 · fmt 0 · 워크스페이스 체크.
- **프론트**: tsc -b · eslint · vitest **211**(+5) · vite build.
- **실 브라우저 E2E — Chromium 6/6**(메모리 `verify-by-running`): 열림 → 계열+버전 → 대상 체크 → 제출 →
  **수용 알림+닫힘** · 서버 거부(NoServicePoint) **폼에 돌아옴** · 누락은 **왕복 없이** 화면이 잡음.
  ⚠ 테스트 첫 판이 다이얼로그 제목을 `getByRole('heading')` 로 찾아 실패(제목이 `Typography`) → `role="dialog"`
  로 교정. **실 브라우저가 「어서션이 틀렸나 vs 다이얼로그가 안 열리나」를 갈랐다.**

### 11-6. 의도적 경계 (「선언 ≠ 효과」)

**브리지·다이얼로그·거부·전선은 세우고 실 브라우저로 관통 검증.** 다만 **실 3서버 왕복**(주문 하나로 로봇이
실제로 나갔다 돌아옴 + 실 mTLS 핸드셰이크 + 인증서)은 **④-c 와 같은 다중프로세스 게이트**로 이월 — E2E 는
Fleet(WS·`/orders`)·releases 를 mock 한다. **per-robot 거부 상세**(어느 로봇이 정비지점 없나)는 서버가 단일
사유만 줘 주문 단위로 축약, 후속. **나머지 3탭**(운반·이동·작업양식) 주문 폼은 이 슬라이스 밖(같은
`process_order` 로 흐르게 계약만 서 있다).

**⇒ TASK-064 ④ 전부 완성**(a·b·c·d). 주문 하나가 사람 손에서 나 로봇을 업데이트하고 되돌린다 —
남은 건 실 다중프로세스 실증뿐.
