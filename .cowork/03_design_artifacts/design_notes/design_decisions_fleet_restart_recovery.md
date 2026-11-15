# 설계 노트 — Fleet 재시작 영속·복구 + 재커미션 (TASK-170)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-051. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> ADR 후보. 핵심 질문 = **"Fleet 은 오더/미션을 어디까지 기억(persist)하고, 로봇에게 어디부터 되묻나(re-ask)?"**
> TASK-066 ④ 는 *관측 tracer*(`fleet-epoch` 신호 + order-sim 고아 정리)만 냈다. 이 노트는 그 위에서 **실제 복구**를 설계한다.

---

## 1. 문제 — Fleet 은 전부 인메모리다

Fleet 프로세스가 죽으면 아래가 **전부** 사라진다 (실측 앵커, Explore #160):

| 잃는 것 | 소유 | 채워지는 경로 |
|---|---|---|
| `FleetCore.missions: Vec<Mission>` (미션 + Task DAG) | FleetCore `fleet_core.rs:387` | 런타임 이벤트(`submit_order`) |
| `FleetCore.orders: OrderManager` (오더 원장, `deadline_ms` 포함) | `fleet_core.rs:427` · `order_manager.rs:231` | host 폴링 + 콘솔 |
| **`mission_robot` / `task_robot` 바인딩** (어느 로봇이 뭘 하는지) | `fleet_core.rs:413,421` | 첫 배차 |
| 교통 상태 `routes`/`paused`/`last_grant`, `charge_assignments`, `signaled_holds` | `fleet_core.rs:393~425` | 런타임 |
| `SimClock` (0 으로 리셋) · `event_log` | `fleet_core.rs:389,399` | 런타임 |
| `rosters` / `declared_capabilities` (선언 로스터 + 해시) | FleetRuntime `runtime.rs:280,285` | InitFleet / SyncFleet |
| 로봇 핸들 `handles` + 각 `RobotSnapshot`(위치·배터리·`current_task`) | `runtime.rs`, `session.rs` | 로봇 어댑터 push |

디스크·DB SSOT 는 **없다** — fleet crate 에 sqlx/sqlite 의존이 0 이고, 유일한 디스크 I/O 는
관측용 MCAP recorder(`recorder.rs:189`, SSOT 아님)다.

## 2. 이미 풀린 절반 — 기준정보는 공짜로 돌아온다

세 선례가 복구의 **절반을 이미 설계**해 두었다:

- **`fleet-epoch`** (TASK-066 ④) — 프로세스당 UUID(`serve.rs:782`)가 `stream_order_status` **응답 헤더**로
  흐른다(`serve.rs:1042`). = **재시작을 감지하는 신호.** 오더 0건이어도 구독 시 전달된다.
- **`InitFleet` 는 멱등**(`serve.rs:1427` — "a fresh process that remembers nothing") — 로스터·템플릿·기한을
  해시 없이 통째로 적용한다. = **재커미션의 기반.**
- **ADR-039 해시 불일치 = 공짜 재동기화**(`ADR-039:155` — *"Fleet 이 재기동해 아무것도 몰라도 다음 Sync 가
  전량을 싣는다. 별도 복구 모드가 불필요"*). = **기준정보 복구는 이미 SyncFleet 이 한다.**

즉 **기준정보(로스터·월드·템플릿·기한)는 새 작업이 없다.** 선언이 truth 이고(ADR-038), 상위가 다시 밀면 돌아온다.

## 3. 이음새 — 잃는 상태를 세 부류로 가른다

```mermaid
flowchart TB
    subgraph L["재시작 시 잃는 상태"]
        A["① 기준정보<br/>로스터·월드·템플릿·기한"]
        B["② 로봇 실행 상태<br/>위치·배터리·current_task"]
        C["③ Fleet 소유 작업<br/>오더 원장·미션 DAG·mission_robot 바인딩·큐"]
    end
    A -->|"선언이 truth (ADR-038)"| RA["Solution 이 재푸시<br/>InitFleet/SyncFleet 해시 (ADR-039)"]
    B -->|"로봇이 truth"| RB["로봇이 재등록 후 다시 push<br/>RobotSnapshot 재적재 (session.rs)"]
    C -->|"?? 누가 truth ??"| RC["여기가 TASK-170 의 진짜 질문"]
    RA -.->|"이미 됨"| DONE["복구 완료"]
    RB -.->|"아키텍처는 이미 push-drain<br/>단 오늘은 StubAdapter"| DONE
    RC -.->|"미결"| OPEN["설계 결정 필요"]
```

- **① 기준정보** → 이미 됨(§2).
- **② 로봇 실행 상태** → 아키텍처가 이미 **robot-push/drain**(`session.rs:101`)이다. 로봇이 재등록하고 다시
  밀면 `RobotSnapshot` 이 재적재된다. vda5050 "로봇이 truth" 모델과 정확히 맞는 자리 — **단 오늘 어댑터는
  실로봇을 안 문다**(StubAdapter, #150 실측). 그래서 이 경로는 **설계상 옳고 배선은 시뮬**이다.
- **③ Fleet 소유 작업** → **진짜 갭.** 로봇은 *자기* task 를 다시 밀지만, Fleet 은 그 task 가 **어느 오더/미션
  이었는지**(바인딩)와, **아직 배차 안 된 큐 오더**를 잊는다. 로봇에게 물어도 답이 없는 상태다.

## 4. 핵심 갈림 (③을 어떻게 되찾나)

```mermaid
sequenceDiagram
    participant U as 상위(order-sim/MES)
    participant F as Fleet (재기동, 빈 상태)
    participant R as 로봇 어댑터

    Note over F: 죽었다 다시 뜸 — epoch 바뀜, 원장 0
    U->>F: SyncFleet (해시 불일치)
    F-->>U: 로스터·기준정보 재적재 ①
    R->>F: 재등록 + 상태 push
    F-->>F: RobotSnapshot 재적재 ②<br/>(위치·배터리·current_task)
    Note over F,R: ③ — Fleet 이 current_task 를<br/>오더/미션으로 되-바인딩할 수 있나?
    alt Path R — 되묻기(reconstruct)
        Note over F: 오더/미션 id 가 로봇 보고에<br/>실려 오면 재-바인딩 가능
        U->>F: 배차 전 큐 오더는 상위가 재발행<br/>(order-sim: 고아→republish)
    else Path P — 기억하기(persist)
        Note over F: 재기동 전 원장+바인딩을<br/>디스크/DB 에 기록 → 재적재
    end
```

- **Path R — 되묻기(reconstruct-first).** 영속 없음. `current_task` 에 오더/미션 정체성이 실려 오면(vda5050
  orderId 왕복) Fleet 이 재-바인딩한다. 배차 전 큐 오더는 되물을 로봇이 없으니 **상위가 재발행**(order-sim 은
  이미 고아 표기 → republish 가능, 실 MES 는 재전송). ADR-039 철학(*"상위가 죽어도 로봇은 굴러야"*)과 결이 같고,
  Fleet 에 새 영속 부담이 없다. **비용** = 오더/미션 id 를 로봇 왕복 계약에 실어야 하고, 실어댑터가 없으면(오늘) 실증 불가.
- **Path P — 기억하기(persist).** Fleet 이 재기동 전 오더 원장 + 바인딩을 durable 하게 쓰고 재적재한다. 상위·로봇에
  독립. **비용** = fleet 에 **오늘 없는 영속 표면**을 신설(운영·크래시 일관성·마이그레이션). ADR-039 가 "복구 모드 불요"로
  피한 바로 그 부담을 다시 들인다.

### 4b. 정정 — 복원 단위는 미션이고, 갈림은 표현력이 정한다 (Master #160)

위 §4 는 ③을 "오더/바인딩"으로 놓았는데, 층을 잘못 잡았다. **복원 단위는 오더가 아니라 미션**이다:

- **오더 → 미션 → 로봇 태스크.** 로봇은 **애초에 오더를 모른다** — 로봇의 세계는 미션/태스크다. *"오더 복원 =
  미션 복원"*이고, 미션의 실행 구조·**진행도**(어디까지 갔나)는 **로봇이 진실을 든다**(VDA5050 `nodeStates`·`actionStates`).
- **그래서 Path R 은 바인딩만이 아니라 미션(실행 코어)까지 복구할 수 있다** — 내가 §4 에서 "id 만 되살린다"고 한
  것은 과소평가였다.
- **단 표현력이 비대칭이다: (미션+태스크) ⊃ VDA5050.** 하나의 vda5050 Order 는 미션+태스크 조합으로 쪼개져
  표현되지만, 역으로 Probe 미션+태스크를 VDA5050 이 **다 담지는 못한다**. dispatch 때 Probe → VDA5050 투영에서
  **Probe 고유 정보가 이미 손실**되고, 로봇은 그 손실된 투영만 든다.
- **결론**: Path R(로봇 보고) = **실행 코어(경로·액션·진행도)는 미션 단위로 복구** → 진행 중 물리 작업 완주.
  **완전 충실도**(VDA5050 밖 Probe 고유 정보 + 오더 래퍼) = Path P(FleetPersist) 또는 상위. 두 경로는 **배타가
  아니라 표현력 경계로 갈린 상보 관계**다 — FleetPersist 가 필요한 이유는 *"로봇이 미션을 몰라서"가 아니라 VDA5050
  표현력 부족* 때문이다. `UpstreamResubmit` 에서도 미션 실행 코어는 로봇에서 복구되고, 잃는 것은 표현력 밖 정보와
  오더 래퍼(상위 재발행 몫)다.

## 5. Master 결정 지점 (ADR)

| | 질문 | 후보 | 비고 |
|---|---|---|---|
| **D1** | 배차 전 **큐 오더**(수용됐으나 미배차)는? | 상위 재발행 / Fleet 최소 영속 | order-sim 은 이미 고아→republish 가능. 실 MES 는 재전송이 자연스러움 |
| **D2** | **바인딩 복구** — 오더/미션 id 를 로봇 보고에 실어 재-바인딩할까(되묻기 계약)? | id 왕복(reconstruct) / 바인딩 영속 | vda5050 orderId 가 자연 왕복 지점. 단 실어댑터 미배선(#150) |
| **D3** | 이 슬라이스 **범위** | ADR + tracer(이음새 확정 + 한 부류 복구) / 전면 영속 계층 | tracer-bullet 관례(`depth-first…breadth-guard`) |
| **D4** | 영속을 쓴다면 **기반** | 없음(순수 reconstruct) / append-only WAL / SQLite / Redis 재사용 | fleet 는 오늘 DB 의존 0 — 신설은 새 운영 표면 |

## 6. 잠정 권고 (Master 확정 전)

**하이브리드 = Path R 우선.** ① 이미 됨 · ② push-drain 그대로(실어댑터 도래 시 실효, B2) · ③ 은 **되묻기**로
가되 배차 전 큐 오더만 **상위 재발행**에 맡긴다. 이유 = Fleet 무영속을 지키면 ADR-039 의 "복구 공짜" 규율이
연장되고, 새 크래시-일관성 표면을 안 만든다. **이 세션 산출 = 이 노트 + Master 의 D1~D4 확정** → 확정 후 ADR
초안 + TASK-170 슬라이스 분해. **구현은 착수하지 않는다**(이음새·계약을 먼저 굳힌다).

## 7. 선례·참조

- **ADR-039** 플릿 정합은 계속 — SyncFleet 해시 no-op = 재동기화 공짜(§2) · push 유지(pull 기각) · 회수는 어댑터 보고로 되돌아감
- **ADR-038** 능력 관통 — *"선언이 어댑터 보고를 이긴다"*(기준정보는 선언이 truth · 실행 상태는 보고가 truth 의 경계 근거)
- **TASK-066 ④** — `fleet-epoch` 신호 + order-sim 고아 정리(관측 tracer) · [design_decisions_order_deadline.md] 인접
- **#150** — vda5050 어댑터를 어느 서버도 안 문다(②의 실효 = B2 실어댑터 도래)
- 코드 앵커: `fleet_core.rs:384-442` · `order_manager.rs:231` · `runtime.rs:280-312,591-628` · `session.rs:101-151` · `serve.rs:782,1042,1414-1499`
