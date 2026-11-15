# TASK-199 S1 설계 — conduit 인터럽트 · 태스크 끝 신호 (H3 + B79)

> #236 · 근거 = [TASK-199.md](../../04_implementation/tasks/TASK-199.md) §2 S1 · 감사 H3 · 이월 B79 · ADR-052 · ADR-053 Am.1 · ADR-051 Am.2

## 1. 지금의 구멍 (실사 #236)

| 자리 | 지금 | 결과 |
|---|---|---|
| `conduit.proto` | rpc 둘(`Dispatch` · `StreamState`)뿐 · 인터럽트 메시지 없음 · 태스크 실패 · 취소 신호 없음 · `paused` 칸 없음 | 계약에 실을 자리가 없다 |
| 세 어댑터의 `interrupt`(gRPC · MQTT · 허브) | 아무것도 보내지 않고 `Accepted` | 비상정지 · 교통 Pause/Resume · 취소가 conduit 로봇에 닿지 않는데 Fleet 는 닿은 줄 안다 |
| 세 어댑터의 `event_rx` | 빈 채널 | 취소 · 실패한 태스크가 세션 `current_task` 를 영영 못 푼다 → `is_available()` 거짓 → 할당에서 영구히 빠짐 · 재접속 대조가 5 초 뒤 `ended_kept` 알람 |
| Fleet 호출 자리(액터 · 안전 방송 · `Lagged` · 교통 · 취소 · 동기 서버) | 결과를 `let _ =` 로 버림 | 전달 실패를 아무도 모른다. 교통은 `paused` 를 보내기 **전에** 세워 실패해도 다시 보내지 않는다 |
| 최소 로봇(`MqttConduitRobot` · `ConduitRobotServer` · `conduit-robot`) | 인터럽트를 받을 길이 없음 | — |

## 2. 구조

```mermaid
flowchart LR
  subgraph Fleet
    core[FleetCore<br/>gate_traffic · cancel · energy]
    actor[Robot Session Actor]
    sess[RobotSession<br/>current_task · 실패 카운트]
    adp[conduit 어댑터<br/>gRPC · MQTT · Hub]
  end
  subgraph Robot[conduit 로봇]
    rb[MqttConduitRobot / ConduitRobotServer]
  end
  core -- InterruptIntent --> actor
  actor -- interrupt --> sess --> adp
  adp -- "InterruptRequest(request_id)" --> rb
  rb -- "InterruptAck(request_id)" --> adp
  rb -- "RobotState(paused · alarms · executing)" --> adp
  rb -- "TaskFailed(task_id · error)" --> adp
  adp -- RobotTaskEvent::TaskFailed --> sess
  actor -. "전달 못 함(Rejected · 오류)" .-> core
```

```mermaid
sequenceDiagram
  participant C as FleetCore
  participant A as Actor
  participant D as 어댑터
  participant R as 로봇
  C->>A: Pause (교통 Wait)
  A->>D: interrupt(Pause)
  D->>R: InterruptRequest{id, PAUSE}
  R->>R: paused = true
  R-->>D: RobotState{paused: true}
  R-->>D: InterruptAck{id, accepted}
  D-->>A: Accepted
  Note over A,C: 2 s 안에 답이 없거나 거절이면 Actor 가 「전달 못 함」을 돌려보내고<br/>코어는 그 로봇의 Pause 가장자리를 다시 세운다 → 다음 틱에 다시 보냄
  C->>A: CancelTask{T}
  A->>D: interrupt(CancelTask T)
  D->>R: InterruptRequest{id, CANCEL_TASK, T}
  R-->>D: RobotState{executing: ∅}
  R-->>D: TaskFailed{T, "cancelled"}
  R-->>D: InterruptAck{id, accepted}
  D-->>A: RobotTaskEvent::TaskFailed → current_task 풀림
```

## 3. 계약 (공개 스펙 `conduit.proto` 에 더하는 것)

| 더하는 것 | 방향 | gRPC | MQTT 토픽 |
|---|---|---|---|
| `InterruptRequest{request_id, kind, task_id}` · `kind` = CANCEL_TASK · EMERGENCY_STOP · PAUSE · RESUME | 관제 → 로봇 | `rpc Interrupt` (단항) | `/tenants/{t}/conduit/interrupt` |
| `InterruptAck{request_id, accepted, reason}` | 로봇 → 관제 | `Interrupt` 의 응답 | `/tenants/{t}/conduit/interrupt_ack` |
| `TaskFailed{task_id, error}` — 완료가 아닌 끝(취소 · 비상정지 · 실패). `error` 관례값 = `cancelled` · `emergency_stop` | 로봇 → 관제 | `rpc StreamTaskEvents` (서버 스트림) | `/tenants/{t}/conduit/event` |
| `RobotState.paused` | 로봇 → 관제 | 기존 스트림 | 기존 `state` |

- 토픽은 모두 `/tenants/{로봇}/conduit/` 아래(ADR-053 Am.1 — 브로커 집행을 통과한다). 보고의 주인은 토픽이 정한다(허브 `deliver`).
- `request_id` = 인터럽트마다 새 uuid. MQTT 응답을 대응시키는 키다(취소가 아닌 인터럽트는 `task_id` 가 없다).
- 응답 순서: 로봇은 **상태 → 태스크 끝 → 응답** 순으로 낸다. 관제가 응답을 받을 때 그 결과는 이미 도착해 있다.
- 모르는 `kind` 는 로봇이 거절한다(이유 문자열).
- 인터럽트 답 기다림 = **2 s**(`INTERRUPT_ACK_TIMEOUT`). 지나면 `NotConnected`. dispatch(10 s)보다 짧다 — 비상정지 · 교통은 늦은 성공보다 빠른 실패가 쓸모 있고, 그동안 그 로봇의 Actor 가 멈춰 있다.

## 4. 결정 (AI 범위 · 기록)

1. **태스크 끝은 사건이지 상태가 아니다.** `RobotState` 는 retained 스냅숏이라 재접속 때 다시 실린다. 실패를 거기 두면 다시 읽힐 때마다 중복이 된다. 그래서 따로 보내는 사건으로 둔다. 관제가 내려가 있던 동안 생긴 끝은 잃는다. 그 경우는 재접속 대조(ADR-051 Am.2)가 맡는다.
2. **포트 어휘를 그대로 따른다.** 포트에는 `RobotTaskEvent::TaskFailed{error}` 하나뿐이고 stub 은 `cancelled` · `emergency_stop` 을 쓴다. conduit 도 같은 낱말을 쓴다(충전 `Releasing` 이 이 사건을 기다린다 — conduit 로봇의 충전 해제가 이것으로 풀린다).
3. **전달 실패의 다른 가지.**
   - 교통 Pause/Resume → 코어의 가장자리를 되돌린다(Pause 실패 = `paused` 에서 뺀다 · Resume 실패 = 다시 넣는다). 다음 틱의 같은 판정이 다시 보낸다.
   - 취소 → 기존 재접속 대조가 안전망이다(끝난 태스크를 계속 보고하면 한 번 더 취소 · 5 초 뒤 `ended_kept` 알람). 이제 그 취소가 실제로 닿는다.
   - 비상정지 → `error` 로그. 닿지 않는 로봇은 S2(연결 끊김 → Offline + `robot_comms_lost`)가 알람으로 올린다.
4. **관제가 끝낸 태스크는 로봇의 실패가 아니다(곁가지 결함).** 세션은 모든 `TaskFailed` 를 연속 실패로 센다. 그래서 주문 철회 · 충전 해제 · 비상정지로 끝난 태스크 셋이 이어지면 차단기가 걸려 멀쩡한 로봇이 일에서 빠진다(stub 도 같다). 세션이 자기가 보낸 취소 · 비상정지로 끝난 태스크를 기억하고 그 실패는 세지 않는다.
5. **최소 로봇의 비상정지** = `estop_activated` Emergency · Manual 알람(차량에서 해제)과 진행 중 태스크의 `TaskFailed{emergency_stop}`. 원격 해제 인터럽트는 포트에 없다.

## 5. 끝났다고 말할 조건

- 어댑터(세 전송 모두): 네 인터럽트 왕복 · 로봇 거절 = `Rejected` · 로봇 없음 = 2 s 안에 오류 · 태스크 끝 → `TaskFailed` 사건 · `paused` 매핑.
- Fleet 통합(허브 + 실 MQTT 로봇 둘): 한 구역을 두고 Wait → Pause 가 로봇에 닿아 `paused` 로 보고 · Grant 뒤 Resume · 미션 취소 → 로봇이 태스크를 놓고 관제 `current_task` 풀림 → 다시 할당 가능 · 비상정지 방송 → 로봇이 비상정지로 보고 · 닿지 않은 Pause 는 다음 틱에 다시 나감.
- 차단기: 관제가 끝낸 태스크 셋으로 차단기가 걸리지 않는다(옛 코드 실패 확인).
- 최소 로봇은 움직이지 않는다 — 「멈춘다」는 `paused` 보고로 확인한다. 움직이는 conduit 시뮬레이터는 TASK-052 몫.
