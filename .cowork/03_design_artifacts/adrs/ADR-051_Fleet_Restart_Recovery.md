# ADR-051 — Fleet 재시작 복구: 기준정보는 재푸시, 실행은 로봇 보고로 되묻고, 큐 오더는 관제가 정책을 고른다

## ADR ID
`ADR-051`

## 제목
Fleet 프로세스가 죽었다 다시 뜰 때 잃는 상태를 **세 부류로 가르고 각각 다른 truth-소유자에게 복구를 맡긴다**:
① 기준정보 = 선언(Solution 재푸시, 이미 됨) · ② 로봇 실행 상태·바인딩 = **로봇 보고로 되묻기**(무영속) ·
③ 배차 전 큐 오더 = **관제가 고르는 복구 정책**(상위 재발행 ↔ Fleet 최소 영속). Fleet 은 실행 상태를 **기억하지
않고 되묻는 것**을 기본으로 하되, 되물을 로봇이 없는 큐 오더만 영속을 선택지로 둔다.

## 상태
**Accepted (#165 · Amendment 1 — 되찾지 않은 작업 2026-09-25 #216 · Amendment 2 — 재접속 대조의 「다를 때」 가지 2026-09-29 #232 · Amendment 3 — 교통 상태 재구성 2026-10-03 #242 · Amendment 4 — 경로 진행은 로봇이 말한다 2026-10-20 #330)** — S0~S5 실증 완료: S3b durable 어댑터(SQLite+WAL) + S3 미션 재구성(로봇 보고 명시 진행도,
conduit 실 gRPC 왕복) + S5 **실 프로세스 재시작이 인플라이트 오더 12건을 복구**(order-sim→실 gRPC→Fleet admit→
kill mid-flight→재시작 "restored 12 orders, 12 missions"). **전 mTLS+도커 3서버 드릴도 실증(#175)** — `run-local-stack.ps1`
3프로세스(mTLS mutual=true)에서 Fleet 만 mid-flight kill→동일 store 재시작 "restored 136 orders, 140 missions", 상위
mTLS 재연결·복구 후 처리 지속(`-RestartFleet` 로 재현 배선). 잔여는 선택적 확장(live 로봇 이어받기 루프, B2 게이트)이지
이 결정의 검증이 아니다. 〔이력〕**Proposed (#160)** — Master 결정 3건 반영: D1 = 큐 오더
**둘 다 관제 옵션** · D2 = 바인딩 **로봇 보고로 재-바인딩** · D3 = ADR + tracer. **S0·S1·S2 착지(#160)**: `reconcile_binding` primitive → 보고 계약
(`RobotStateUpdated.executing_task`, **파급은 예상한 16곳이 아니라 1곳** — 모든 사이트가 `new()` 경유) →
배선(`RobotInput.reported_task` 두 틱 경로 + `begin_tick` 재구성) → **vda5050 매퍼가 `orderId`→task uuid 를
실매핑**(왕복 성립: 배차가 `order_id=task_id.to_string()`). **S3+S4 착지(#160)**: `RecoveryPolicy` +
`PersistPort` seam + `InMemoryPersist` 스텁 + `restore`/`save_now` 배선. ⚠ **Master 가 D2 범위를 정정**(아래 D2)
— 복원 단위는 **미션**이고 로봇이 미션(과 진행도)을 든다. 단 **표현력 비대칭**((미션+태스크) ⊃ VDA5050)이라
로봇 보고는 **실행 코어만** 되살리고 **완전 충실도는 FleetPersist(D1)**가 든다. **S3b 착지(#165)**: durable 어댑터 =
`SqlitePersist`(Master 결정 = SQLite · `persist-sqlite` feature · WAL · 단일-행 JSON blob) 를 `PersistPort` 뒤에
drop-in + `wire_persistence` 로 serve-bin startup(`FLEET_PERSIST_PATH`) 에 `restore()` 배선. fleet lib 순수성 유지
(rusqlite optional·기본 빌드 DB 의존 0). 실 바이너리 store 왕복 실행 검증. **Accepted 승격 잔여** = 미션 재구성(S3·B2
게이트) + 실 3프로세스에서 실 오더 왕복 복구 실증(TASK-067 게이트).
**D1 기본값 확정 (2026-09-25 #217, Master)** — 기본 = 영속(「오더를 잃지 않는다」). 매체는 SQLite 한 덩어리가 아니라 관제 TimescaleDB `ledger` → [ADR-077](ADR-077_Fleet_Order_Ledger_Never_Loses_An_Order.md). 무영속(`UpstreamResubmit`)은 상위 재전송 계약이 있는 현장의 선택지로만.

## 날짜
2026-08-21

---

## ADR 필요성 판단

- [x] **제약**: Fleet 은 **전부 인메모리**다 — 디스크·DB SSOT 가 없고(fleet crate 에 sqlx 의존 0), 재시작 시
  오더 원장·미션 DAG·`mission_robot`/`task_robot` 바인딩·로스터·로봇 스냅샷이 **전부 소실**된다
  (`fleet_core.rs:384-442` · `runtime.rs:280-312`). TASK-066 ④ 는 재시작 *신호*(`fleet-epoch`)와 order-sim
  고아 정리만 냈다 — 실제 복구는 없다.
- [x] **번복 방지**: *"왜 그냥 전부 디스크에 영속하지 않나"* 를 반드시 묻는다. 답 = **truth 가 셋으로 갈린다.**
  기준정보는 **선언이 truth**라 Solution 재푸시로 공짜 복구되고(ADR-039 해시 no-op), 실행 상태는 **로봇이
  truth**라(ADR-038 *"실행은 어댑터 보고가 truth"*) 영속하면 이중 기록에 불일치 위험만 는다. Fleet 이 통째로
  영속하면 ADR-039 가 "복구 모드 불요"로 피한 크래시-일관성 부담을 되들인다. 되물을 로봇이 없는 **큐 오더만**
  예외라, 그것만 정책 옵션으로 남긴다.
- [x] **경계**: 실 vda5050 어댑터 배선(로봇 보고가 실효하는 자리 = **B2**)·실 3프로세스 도커 실기동
  (**TASK-067**)·교통 상태(`routes`/`paused`/`grants`)와 `charge_assignments` 의 런타임 재구축·`SimClock`
  리셋 의미는 이 ADR 밖(런타임이 다시 세운다). 정책 토글·최소 영속의 **전면 구현**은 TASK-170 후속 슬라이스.
- [x] **계약**: 신규 = ⓐ `RobotStateUpdated` 에 **실행 중 task 식별자**를 싣는 필드(in-process adapter→core,
  serde default 확장 — proto 무변경) ⓑ 재등록 시 스냅샷으로 `task_robot` 를 재구성하는 **재-바인딩 패스**
  ⓒ 큐 오더 **복구 정책 enum**(관제 노출). tracer 는 ⓐ+ⓑ 만.

---

## Context (맥락)

TASK-066 ④ 착수 실사가 ④="스트림 재연결"이 아니라 **"플릿 재시작 생존"**임을 드러냈다. Fleet 이 죽으면 오더·미션·
바인딩·로스터·로봇 스냅샷이 전부 사라지고, 재구독 스냅샷이 비어 order-sim 의 pending 이 영영 고아가 된다. ④ 는
가장 작은 것(epoch 신호 + 고아 정리)만 냈고, **"Fleet 은 어디까지 기억하고 로봇에게 되묻나"** 를 TASK-170 으로
넘겼다. 이 ADR 이 그 질문에 답한다.

세 선례가 복구의 골격을 이미 정해 두었다:
- **ADR-039** — 플릿 정합은 계속. `InitFleet` 멱등 + `SyncFleet` 해시 불일치 = *"Fleet 이 재기동해 아무것도 몰라도
  다음 Sync 가 전량을 싣는다 — 별도 복구 모드 불요"*(`ADR-039:155`). push 유지(pull 은 Fleet 에 Solution 의존
  신설이라 기각 — *"상위가 죽어도 로봇은 굴러야"*).
- **ADR-038** — *"선언이 어댑터 보고를 이긴다"*(기준정보). 대우 = **실행 상태는 어댑터 보고가 truth**. 회수된
  로봇의 능력이 *"어댑터 보고로 되돌아간다"*(`ADR-039:236`)는 이미 이 규율의 실례다.
- **TASK-066 ④** — `fleet-epoch`(프로세스당 UUID, `serve.rs:782`→응답 헤더 `serve.rs:1042`) = 재시작 감지 신호.

## Decision (결정)

### D-Seam — 잃는 상태를 truth-소유자로 가른다

```mermaid
flowchart LR
    A["① 기준정보"] -->|"선언 truth"| RA["Solution 재푸시<br/>ADR-039 (됨)"]
    B["② 로봇 실행 상태·바인딩"] -->|"로봇 truth"| RB["로봇 보고로 되묻기<br/>무영속 (이 ADR)"]
    C["③ 배차 전 큐 오더"] -->|"되물을 로봇 없음"| RC["관제 복구 정책<br/>재발행 ↔ 최소영속 (이 ADR)"]
```

### D1 — 큐 오더 복구 정책은 관제가 고른다 (Master #160)

배차 전 큐 오더(수용됐으나 미배차)는 되물을 로봇이 없다. **두 복구 경로를 계약에 두고 관제가 고른다**:
- `UpstreamResubmit` — Fleet 은 큐 오더를 버린다. 상위가 재발행한다(order-sim 은 고아→republish, 실 MES 는
  재전송). **기본값 제안** — 무영속을 지켜 ADR-039 규율을 연장한다.
- `FleetPersist` — Fleet 이 수용 시점에 큐 오더를 durable 하게 기록하고 재기동 시 재적재. 상위·로봇에 독립.
  상위 재발행을 못 믿는 현장(재전송 계약 없는 MES)을 위한 선택지.

두 경로는 배타적이지 않다 — 정책은 관제 설정이고, 현장이 상위 재전송 계약을 갖는지에 따라 갈린다. **기본값 확정은
tracer 이후**(무영속 우선을 권고하되 Master 확정).

### D2 — 로봇 실행 바인딩은 로봇 보고로 재구성한다 (Master #160)

`mission_robot`/`task_robot`("어느 로봇이 뭘 하는지")는 **영속하지 않는다**. 재시작 후 로봇이 재등록하고 상태를
다시 밀 때, 그 보고에 실린 **실행 중 task 식별자**로 Fleet 이 바인딩을 재구성한다.

관건 = 오늘 `current_task` 는 로봇의 **`TaskStarted` 이벤트**로만 set 된다(`session.rs:110`). 재시작 전에 이미
시작한 로봇은 `TaskStarted` 를 다시 내지 않으므로, **보고 state(`RobotStateUpdated`)가 실행 중 id 를 담아야**
재접속 스냅샷만으로 재-바인딩된다(vda5050 `state.orderId`/`actionState` 가 자연 왕복 지점). 이것이 이 ADR 의
계약 확장이고, tracer 가 증명한다.

⚠ **범위 정정 (Master #160)**: 복원 단위는 오더가 아니라 **미션**이다. 오더는 상위 래퍼이고 **로봇은 애초에
오더를 모른다** — 로봇의 세계는 미션/태스크다(오더 → 미션 → 로봇 태스크). *"오더 복원 = 미션 복원"*이고, 미션의
실행 구조와 **어디까지 진행됐는가**는 **로봇이 진실을 든다**(VDA5050 State 의 `nodeStates`·`actionStates`·`lastNodeId`).

단 **표현력이 비대칭**이다: **(미션+태스크) ⊃ VDA5050**. 하나의 vda5050 Order 는 미션+태스크 조합으로 쪼개져
표현되지만, 그 역 — Probe 미션+태스크를 VDA5050 이 **다 담지는 못한다**(표현력 부족). 그래서 dispatch 때
Probe 미션 → VDA5050 투영에서 **Probe 고유 정보가 이미 손실**되고, 로봇은 그 **손실된 투영만** 든다.

귀결: 로봇 보고로 재구성 = VDA5050 → Probe 방향(정보 보존)이라 **실행 코어(경로·액션·진행도)는 미션 단위로
복구**되어 진행 중 물리 작업을 끝낼 수 있다. 그러나 **완전 충실도**(VDA5050 이 못 실은 Probe 고유 미션/태스크
+ 오더 래퍼)는 **FleetPersist(D1) 또는 상위**가 든다 — FleetPersist 가 필요한 이유는 *"로봇이 미션을 몰라서"가
아니라 VDA5050 표현력 부족* 때문이다. 따라서 **S3(미션 재구성)** = 로봇 보고에 미션 진행도를 실어 실행 코어를
되살리고, 그 나머지를 FleetPersist 가 채운다. `UpstreamResubmit` 아래서도 **미션의 실행 코어는 로봇에서 복구
가능**하고, 잃는 것은 표현력 밖 정보와 오더 래퍼(상위 재발행이 맡는 부분)다.

**표현력 비대칭 — 구조 실측 (#160).** 실제 구조체가 **(미션+태스크) ⊃ VDA5050** 을 확인한다:

| Probe 개념 (`mission.rs`·`task.rs`) | VDA5050 (`types.rs`) | 담기나 |
|---|---|---|
| `Task.required_capabilities` (능력 기반 배정) | 개념 없음 (이미 특정 AGV 로 갔다) | ✗ |
| `Task.depends_on` / `TaskDag` (**임의 의존 그래프**) | `Vda5050Node.sequence_id` **선형만** — fan-in/out 불가 | ✗ |
| Order → Mission → Task **3계층** | `Vda5050Order` = nodes+edges **flat** | ✗ |
| `MissionSpec.source` (원본 미션 JSON verbatim) | 자리 없음 | ✗ |
| 오더 래퍼 (external_id·상위 정체) | `order_id` = task_id | ✗ |
| `Task` 재할당 (`Failed→Assigned` 타 로봇) | fleet 결정, 프로토콜 밖 | ✗ |
| 목적지·액션·진행도 | Node position · Action · `lastNodeId`/`actionStates` | ✔ |

역방향(VDA5050 → Probe)은 정보 보존이다(노드→target · 액션→task_type/params · sequence→순서). 그리고 현재
매퍼는 더 좁게 투영한다 — `task_spec_to_order`(`mapper.rs:22-87`)가 **태스크 1개 = vda5050 Order 1개**
(`order_id=task_id`, 노드는 ORIGIN+목적지 2개)라 **태스크 간 DAG 의존·미션 그룹핑이 전선에서 이미 소실**된다.
그러므로 로봇이 든 투영으로는 **실행 코어만** 복구되고, 위 표의 ✗ 항목은 FleetPersist/상위가 든다.

### D3 — 이 세션 범위 = ADR + tracer (Master #160)

이 세션은 이음새를 ADR 로 굳히고, **한 경로만 tracer 로 관통**한다: `RobotStateUpdated` += 실행 id → `apply_state`
fold → 재등록 시 `task_robot` 재구성 → StubAdapter 로 구동하는 단위 테스트. 정책 토글 전면 구현·최소 영속·실
3프로세스는 TASK-170 후속 슬라이스로 라우팅. **구현은 tracer 한 벌에서 멈춘다.**

## Consequences (귀결)

- **Fleet 무영속 원칙이 유지된다** — 기준정보는 재푸시, 실행은 되묻기. 새 크래시-일관성 표면은 큐 오더 정책이
  `FleetPersist` 로 켜질 때만 생긴다(그것도 오더 원장 한 축).
- **로봇 보고 계약이 실행 id 를 실어야 실효** — 오늘 StubAdapter 로 tracer 는 되지만, 실효는 실 vda5050 어댑터
  도래(B2)에 달렸다. 그 전까지 재-바인딩은 시뮬로만 검증된다.
- **정책이 관제 표면을 넓힌다** — D1 토글이 관제 설정에 노출된다(어느 화면·기본값은 후속).
- **트레이드오프** — `RobotStateUpdated` 필드 추가(serde default 라 하위호환)·재-바인딩 패스가 재등록 경로에
  얹힌다. 교통 상태·charge 복구는 이 ADR 이 안 다뤄 런타임 재구축에 남는다(별도 이월).

### 범위 밖 (후속 — TASK-170 슬라이스)
- ~~큐 오더 최소 영속(`FleetPersist`)의 durable 기반(WAL/SQLite/Redis)과 크래시 일관성.~~ **S3b 착지(#165)** — SQLite+WAL.
- 정책 토글의 관제 화면·기본값 확정.
- 실 vda5050 어댑터에서 실행 id 왕복 실효(B2) · 실 3프로세스 재시작 실기동(TASK-067).
- 교통 상태/`charge_assignments`/`SimClock` 재시작 의미.

## Amendment 1 — 로봇이 되찾지 않은 작업 (2026-09-25 #216, PROP-003 D2 실측)

**발견**: D2 C2(예약 교체) 실측에서 교체를 막는 「시작한 미션」 26건 가운데 23건이 **지금 없는 로봇**에 결속되어 있었다. D2 는 「로봇이 돌아와 실행 중인 작업을 보고하면 결속을 재구성한다」만 정했고, **로봇이 돌아오지 않거나, 돌아왔지만 그 작업을 모르는 경우**를 정리하는 경로가 없었다. 그 미션 · 주문은 끝나지 않고 월드 교체도 영원히 막는다.

**Master 결정(#216) = 실패 처리.**

| 항목 | 결정 |
|---|---|
| 감시 대상 | 복원 시점에 **시작한**(작업 하나라도 `Pending` 을 벗어난) 끝나지 않은 미션. 결속이 없는 것도 포함한다 — full-fidelity 로봇의 결속은 「스스로 되찾는다」는 이유로 저장하지 않으므로, 그 로봇이 돌아오지 않으면 결속 없는 진행 중 미션이 남는다(실측 2건). **시작하지 않은 미션은 제외**한다 — 로봇을 지정한 주문은 접수 때 미리 결속되고, 그 로봇을 기다리는 것이 맞다 |
| 되찾음 | 로봇이 그 미션을(`executing_mission`), 그 미션의 작업을 실행 중으로(`executing_task`) 또는 끝냈다고(`completed_tasks`) 보고한다. 결속된 미션은 그 로봇의 보고만, 결속 없는 미션은 어느 로봇의 보고든 센다. 미션이 다른 경로로 끝나도 감시에서 빠진다 |
| 유예 | sim time **60초**(`FLEET_RECOVERY_CLAIM_S`) |
| 유예 뒤 | 진행 중 작업 = `Failed`(결속이 있으면 `TaskFailed`) → 미션 `Failed` → 주문이 상위에 실패를 알린다(주문 실패 알람). **다른 로봇에 재할당하지 않는다** — 옛 로봇이 짐을 든 채이거나 경로 위에 서 있을 수 있다. circuit breaker 가 결속 작업을 정리하는 것과 같은 방향이다 |

## Amendment 2 — 재접속 대조의 「다를 때」 가지 (2026-09-29 #232, Master)

D2 는 로봇이 다시 접속해 「나 이 작업 들고 있었어」를 보고하면 그 보고로 결속을 다시 세운다고 했고, 구현은 **관제가 아는 같은 작업**만 이어받았다. 모르는 작업은 알람도 로그도 없이 무시되어, 그 로봇은 할당에서 빠진 채 아무도 모르게 남았다(ADR 빈 가지 감사 H1 · `.cowork/06_evolution/adr_gap_audit_2026-09-29.md`). Master: 「상위-관제든 관제-로봇이든 처음 접속할 때 — 나 작업 들고 있었어를 알리고, 맞아 그거 계속해가 되는 거고, 다르면 자동 처리 가능하면 자동 처리하고 사람 개입이 필요하면 알람이야. 이건 현장에서도 일반적인 흐름이야.」

| 로봇이 보고한 것 | 관제가 아는 것 | 처리 |
|---|---|---|
| 작업 T 수행 중 | T 진행 중 · 결속 없음 또는 이 로봇 | 계속(D2 그대로) |
| T 를 끝냈다 | T 진행 중 · 이 로봇 또는 결속 없음 | 완료로 받아들임 |
| T 를 끝냈다 | T 가 **다른 로봇**에 결속 | 받아들이지 않음 |
| 아무것도 안 함 | T 진행 중 | 유예 뒤 보류 또는 실패(Amendment 1) |
| T 수행 중 | T 는 **끝남**(메모리 · 은퇴 · 재시작 전 하루 안에 끝난 주문 = 원장에서 읽음) | **자동: `CancelTask` 한 번** · 유예(5 s · `ENDED_TASK_GRACE_MS`) 뒤에도 보고하면 알람 `robot_task_mismatch`(`ended_kept`) |
| T 수행 중 | T 가 **다른 로봇**에 결속 | **사람: 알람**(`taken`) · 결속을 옮기지 않고 작업을 시작 · 완료 처리하지 않음 |
| T 수행 중 | T 를 **모름** | **사람: 알람**(`unknown`) · 그 로봇은 T 를 보고하는 동안 할당에서 빠진다 |

- 알람 = 로봇마다 하나(출처 = 로봇 · 코드 = `robot_task_mismatch` · 변형 = `unknown` / `taken` / `ended_kept` · 파라미터 `task`). 로봇이 그 작업을 더 이상 보고하지 않으면 내린다.
- 자동 취소는 conduit 로봇에도 닿는다(ADR-052 Amendment 2 · #236). 로봇이 받지 못하거나 거절하면 유예 뒤 `ended_kept` 알람이 사람에게 넘긴다.
- ADR-077 Amendment 2(로봇 명령은 원장이 가진 뒤)와 짝이다 — 그것이 들어가 「모르는 작업」은 드물어지고, 이 표는 남은 경우(다른 관제의 로봇 · 망가진 기록 · 오래 끊겼던 로봇)의 안전망이다.
- 구현 = `6f762c21`.

## Amendment 3 — 재시작 뒤 교통 상태 재구성 (2026-10-03 #242, TASK-199 S6 · 감사 H15)

「범위 밖 — 교통 상태 재시작 의미」를 닫는다. 교통 상태(`routes` · `paused`)는 메모리에만 있었고 경로는 dispatch 계획 때만 섰다. 재시작 뒤 되찾은 주행 로봇은 경로가 없어 구역을 요청하지도 Pause 대상이 되지도 않았고(다른 로봇이 같은 구역을 허가받는다), 재시작 직전에 멈춰 있던 로봇은 Grant 를 받아도 Resume 이 나가지 않았다. 설계 = [TASK-199_S6_design.md](../../04_implementation/tasks/TASK-199_S6_design.md).

| 항목 | 결정 |
|---|---|
| 보낸 경로 | `confirm_dispatch` 가 로봇이 받아들인 경로를 `Task.route` 에 적는다 → 미션 DAG 와 함께 원장 `missions jsonb` 에 실린다(마이그레이션 없음 · 빈 경로는 쓰지 않음 · 옛 행은 빈 경로로 읽힌다) |
| 재구성 | 틱이 `reconcile_reports` 뒤 · 교통 판정 앞에서, 로봇이 보고한 실행 태스크가 살아 있고 그 로봇에 결속되고 목표가 있는데 경로가 없으면 다시 세운다. 재시작 플래그 없이 매 틱 지키는 불변식이다 |
| 경로 출처 | 태스크에 적힌 경로(로봇이 실제로 따르는 길 — 같은 길이의 다른 최단 경로는 다른 구역을 지날 수 있다) → 없으면 현재 위치에서 재계획 |
| 멈춤 | 로봇이 `paused` 를 보고하면 교통이 멈춘 것으로 다시 든다(Grant → Resume). 남은 구간에 요청할 구역이 없으면 곧바로 풀어 준다. 보고는 누가 멈췄는지 말하지 않는다 — 차량에서 사람이 멈춘 VDA5050 로봇도 같이 풀리며, 재시작 없이 한 번 기다린 뒤의 Grant 와 같은 거동이다 |
| 세우지 못함 | 재계획 실패 · 위치 없음 = 그 로봇을 Pause · 알람 `fleet_route_unavailable` · 다음 틱 재시도(구역 판정 없이 달리게 두지 않는다) |
| 남김 | 충전 · 주차 이동(`charge_assignments` · `park_moves`)의 재시작 의미 — 미션 밖이라 재시작 뒤 `robot_task_mismatch`(`unknown`)로 읽힌다 |

- 드릴 = `servers/fleet/tests/conduit_interrupts.rs` `robots_driving_through_a_fleet_restart_are_not_let_into_one_zone`(구역을 다투던 conduit 로봇 둘 · 관제 재기동 · 셋째 로봇 → 구역에 풀린 로봇 하나. 옛 코드 = 둘).

## Amendment 4 — 경로 진행은 로봇이 말한다 (2026-10-20 #330, Master 「권고대로」 · 리뷰 2026-10-20 001 R1)

D2 의 「어디까지 진행됐는가는 로봇이 진실을 든다(`lastNodeId`)」가 경로 안에서는 이어져 있지 않았다. 관제는 작업 경로를 통째로 들고 줄이지 않으며, 로봇은 경로의 첫 노드로 **어디에 서 있든 먼저 간다**. 위치만으로는 첫 노드 앞의 로봇과 이미 링크를 탄 로봇을 가를 수 없어(첫 노드를 지나쳐 선 로봇은 되돌아가고, 같은 자리의 링크 위 로봇은 앞으로 간다), 교통 검사가 첫 노드로 가는 길의 구역을 요청하지 않았다.

| 항목 | 결정 |
|---|---|
| 계약 | conduit `RobotState.route_next`(24) = 실행 중인 작업의 `DispatchRequest.route` 에서 **다음에 갈** 노드 순번(0 = 첫 노드로 가는 중 · 경로 길이 = 마지막 노드 도달 · 없음 = 말하지 않음). 「지난 노드」가 아니라 「다음 노드」 = 「아직 아무 노드에도 닿지 않음」과 「말하지 않음」을 칸 하나로 가른다. 같은 개정에 `velocity`(25 · 로봇 좌표계 실측 · VDA5050 `velocity` 모양 — 이월 B129 ①). 추가 칸이라 계약 버전은 그대로 |
| 관제 판정 | 로봇이 경로의 작업에 대해 말하면 그 순번으로 앞길을 그린다(다른 작업에 대한 늦은 프레임은 세지 않는다) |
| 말하지 않는 로봇 | 경로를 받을 때 선 자리를 기억해, 첫 노드에 닿거나 그 자리 → 첫 노드 직선에서 0.25 m 넘게 벗어나면 「지났음」으로 고정한다. 그전에는 두 길(첫 노드로 가는 길 · 가장 가까운 링크)의 구역을 **모두** 요청한다 — 하나 더 요청은 멈춤 쪽, 놓침은 진입 쪽이다. VDA5050 어댑터는 주문에 경로를 싣지 않아 이 길로 읽힌다 |

- 구현 = `2c9b2db0`(계약) · `59577e8a`(관제) · 로봇 쪽 `570b5e6b`(merge `cded749c`).
- 로봇이 싣는 값(Pulse): 작업을 받은 직후 첫 틱 전 프레임은 0 · 첫 노드가 도착 반경 안이면 첫 틱에 1 · 도크 접점에서 나가는 경로는 처음부터 1(접점으로 가지 않는다) · 도크로 들어가는 경로는 입구 노드까지 달리면 길이 − 1, 도킹이 접점에 닿으면 길이 · 보류 중 유지 · 작업이 끝나거나 취소되면 없음. 속도 = 오도메트리가 그 틱에 적분한 바퀴 속도의 순기구학(바퀴가 돌지 않은 틱은 0).

## 참조
- **ADR-039** 플릿 데이터 정합(해시 no-op = 재동기화 공짜 · push 유지) · **ADR-038** 능력 관통(선언 vs 보고 truth 경계)
- **TASK-066 ④** `fleet-epoch` 신호 + order-sim 고아 정리 · [design_decisions_fleet_restart_recovery.md](../design_notes/design_decisions_fleet_restart_recovery.md)(이 결정의 설계 노트)
- 코드 앵커: `fleet_core.rs:384-442,413,421` · `runtime.rs:280-312,591-628` · `session.rs:101-143` · `serve.rs:782,1042` · `ports/probe-fleet-interface/src/state.rs:145`
