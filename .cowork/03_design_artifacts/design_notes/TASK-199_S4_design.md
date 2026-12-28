# TASK-199 S4 설계 — 원장 장애 알람 (H12)

> #238 · 근거 = [TASK-199.md](../../04_implementation/tasks/TASK-199.md) §2 S4 · 감사 H12 · ADR-077 ③ ⑦ · Amendment 2(#232 명령 관문)
> Master 결정 필요 없음(#236 분류). 화면은 기존 관용구(연결 칩 · 주문 추가 막힘 사유 · `Alert` 띠)에 얹는다.

## 1. 지금의 구멍 (실사 #238 · Explore)

| 자리 | 지금 | 결과 |
|---|---|---|
| 기록기 막힘 | `run_writer` 의 지역 변수 `stalled` · `warn` 로그 한 줄 | 밖에서 읽을 곳이 없다 — 알람 · `/status` · 화면 모두 모른다 |
| 쓸 것이 없을 때 | 기록기는 `rx.recv()` 에서 쉰다 | 조용한 관제에서 DB 가 죽어도 아무도 모른다 |
| 연결 중 | 기록기 자체가 없다 | 기동 때 닿지 않은 DB 도 신호가 없다 |
| 관제 알람 | `raise_fleet_alarm` = 사건만(`AlarmRaised`) · `AlarmManager` 에 안 섬 | 활성 목록 · `/status.active_alarms` 에 안 서고 「내려감」이 없다 |
| 접수 | 한 번 닿으면 `Intake::Ledger` 고정 · DB 가 죽으면 주문마다 `record_order` 가 최대 5 s(acquire timeout) 기다린 뒤 gRPC `UNAVAILABLE` · REST `503` | 사유 코드가 아니다 · 거절마다 5 s |
| #232 관문 | `dispatch_held` 전환은 로그뿐 | 명령이 보류돼도 운영자는 모른다 |
| `/status` | `phase` · `handover_overdue` · `active_alarms` 수 | 원장 상태 칸이 없다 · 콘솔은 `phase` 만 읽는다 |

## 2. 구조

```mermaid
flowchart LR
  subgraph Ledger["Ledger (클론이 같은 상태를 공유)"]
    health["LedgerHealth<br/>writer_stalled · probe_failed"]
  end
  writer["기록기 run_writer<br/>쓰기 실패 ↔ 다시 씀"] --> health
  probe["점검 SELECT 1<br/>5 s 마다 (조용할 때도)"] --> health
  gate["#232 관문<br/>dispatch_held"]
  outbox["OutboxHandle.ledger_down()<br/>연결 전 = 막힘"]
  health --> outbox
  outbox --> tick["틱: stalled = ledger_down ∨ dispatch_held"]
  gate --> tick
  tick -- "올림 / 내림 (상태 알람)" --> alarm["AlarmManager<br/>fleet_ledger_stalled · source fleet"]
  tick --> run["RunState.ledger_stalled"] --> status["GET /status<br/>ledger_stalled"]
  alarm --> ws["FleetUpdate.alarms (활성 목록)"]
  health --> intake["접수 gRPC · REST<br/>막힘이면 곧바로 FleetNotReady"]
  status --> console["콘솔: Alert 띠 · 주문 추가 막힘 사유"]
```

```mermaid
sequenceDiagram
  participant D as 관제 DB
  participant W as 기록기 · 점검
  participant T as 틱
  participant I as 접수
  participant C as 콘솔
  D--xW: 쓰기 · SELECT 1 실패
  W->>W: health 막힘
  T->>T: ledger_down → fleet_ledger_stalled 올림 · ledger_stalled = true
  I-->>C: 새 주문 = FleetNotReady (기다리지 않음)
  C->>C: /status → 띠 「주문 원장에 기록하지 못하고 있습니다」 · 주문 추가 막힘
  Note over D: DB 되살아남
  W->>D: 다시 씀 · SELECT 1 성공
  W->>W: health 풀림
  T->>T: 알람 내림 · ledger_stalled = false
```

## 3. 결정

1. **원장 상태는 `Ledger` 가 든다**(`LedgerHealth` · 클론끼리 공유). 막힘 = 기록기 쓰기 실패 ∨ 점검 실패. 접수 · 기록기 · 틱이 모두 이미 `Ledger` 를 든다.
2. **점검은 기록기 곁에서 5 s 마다 `SELECT 1`.** 쓸 것이 없는 관제도 DB 가 죽은 것을 안다. 기동 때의 실행 박동(`spawn_beat`)은 늦게 닿은 원장에서는 돌지 않아 쓰지 않는다.
3. **알람 하나 · 주인 하나 = 틱.** `stalled = ledger_down ∨ dispatch_held` 를 매 틱 계산해 상태 알람 `fleet_ledger_stalled`(source `fleet` · `AlarmManager` · Warning · Auto · Control)를 올리고 내린다. 연결 전(원장 미도달)도 막힘이다. 두 경로가 따로 올리고 내리며 다투지 않는다.
4. **`/status` 에 `ledger_stalled: bool`**(활성 · 대기 라우터 둘 다). `RunState` 는 bool 로만 늘어 인계 기록 감시의 동등 비교를 흔들지 않는다.
5. **접수 거절 = 사유 코드 `FleetNotReady`.** gRPC `SubmitOrder` = `success:false` + `REJECTION_FLEET_NOT_READY`, REST `POST /orders` = `200` + `{accepted:false, rejection:"FleetNotReady"}`. 원장 미도달 · 막힘(곧바로 · 5 s 기다리지 않음) · 쓰기 오류 셋 모두. **취소 · 상태 조회는 `UNAVAILABLE` 그대로** — 응답에 사유 칸이 없고, 재시도할 전송 오류로 읽히는 것이 맞다.
6. **콘솔**: `/status` 의 `ledger_stalled` 로 `Alert` 띠(글자 + 아이콘 · 색만으로 뜻 금지) · 주문 추가 막힘 사유. 알람은 활성 목록에 선다(로케일 `alarm.message.fleet_ledger_stalled`). 주문 다이얼로그의 `FleetNotReady` 를 사용자 언어로.

## 4. 검증

- 단위: `LedgerHealth` · 틱이 `ledger_down` / `dispatch_held` 에서 알람을 올리고 내림 · `RunState.ledger_stalled`.
- 통합(`ledger_intake.rs` · Proxy `cut` / `restore`): DB 를 끊으면 알람 · `/status` · 접수 `FleetNotReady`(곧바로) → 되살리면 내려감. 기존 `UNAVAILABLE` 단언은 사유 코드로 바꾼다.
- e2e: `/status` 가로채기로 띠 · 주문 추가 막힘.
