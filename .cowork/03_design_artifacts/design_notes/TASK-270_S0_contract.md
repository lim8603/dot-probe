# TASK-270 S0 — 짐을 실은 주문의 취소와 목적지 변경의 계약

> #649 에 정함. 규칙 = [TASK-270](../../04_implementation/tasks/TASK-270.md) §1 · [ADR-035](../adrs/ADR-035.md) Amendment 5. 있는 것을 이어 쓴다: 취소의 판정은 틱이 하고 상태 보고로 답함(ADR-034) · 답을 잃은 요청은 `message_id` 로 가림 · 목적지를 바꾸는 요청의 모양은 `ChangeOrderPriority` 를 따름.

## 1. 언제 거절하는가

상위의 취소(`CancelOrder`)가 닿은 틱에 짐의 판정(`payload_hold::judge_reported`)으로 가른다.

| 그때의 상태 | 답 |
|---|---|
| 짐이 로봇에 없음(배정 앞 · 받으러 가는 중 · 받기가 시작되지 않음) | 지금처럼 취소 |
| 짐이 실려 있음, 또는 모름(받는 도중 · 센서 없이 받기가 끊김) | `payload_hold.on_cancel` 이 정함 |
| 받을 자리에 섰고 받기를 아직 보내지 않은 틈(보통 한두 틱) | 「모름」과 같음(`payload_hold.on_cancel` 이 정함 · #654) |
| 놓기가 끝남 | 지금처럼(주문이 끝나는 중) |
| 이미 보류 중 | 보류는 그대로 · 거절하는 설정이면 거절로 답함 |

- **받는 도중에 온 취소**: 거절하는 설정이면 받기를 끊지 않고 거절한다. 이재를 중간에 끊는 것이 짐에 더 위험하다(ADR-085). 그 받기가 실패해 짐이 실리지 않아도 거절한 취소를 되살리지 않는다. 상위가 다시 보내면 그때의 상태로 판정한다.
- 사람이 콘솔에서 하는 취소, 솔루션의 정지, 도면 교체, 노출 시한은 이 설정과 상관없다.

## 2. 설정 `payload_hold.on_cancel`

| 값 | 상위에 | 로봇 |
|---|---|---|
| `refuse_continue`(기본) | 거절 | 하던 일을 그대로 함. 관제가 로봇에 보내는 것이 없음 |
| `refuse_wait` | 거절 | 가까운 대기 노드로 가서 선다. 갈 수 있는 대기 노드가 없으면 멈춘 자리에 선다. `order_held` 알람과 사람의 조치(이어 가기 · 다시 운반 · 정리)는 보류와 같다. 새 목적지가 오면 그리로 간다. 사람이 「정리」로 끝내면 `ORDER_CANCELLED` · 까닭 `UpstreamCancel`(#654) |
| `accept_hold` | 받음(지금 동작) | 멈춘 자리에 서고 보류. 새 목적지나 사람의 조치로 끝나며, 주문은 취소로 끝난다 |

- 관제 하나에 둔다. 짐의 종류마다 덮어쓰는 값은 S4 로 둔다: 운반물의 노출 한도가 이미 같은 길(기준정보 → `FleetConfig` → 관제)로 가므로 칸 하나를 더하면 된다.
- `refuse_wait` 에서 대기 노드로 가는 까닭: 짐을 든 로봇이 통로에 서면 라인을 세운다(P17). `accept_hold` 는 상위가 취소로 알고 있는 주문이라 지금 동작을 바꾸지 않는다.

## 3. 거절을 알리는 모양

`OrderStatus` 에 `CancelRefusal cancel_refusal = 13` 을 더한다.

```proto
// Set on the status that answers a withdrawal the fleet refused. The order goes on:
// `state` is what it is, and `payload_location` says where the payload is.
message CancelRefusal {
  // The `envelope.message_id` of the request it answers; empty when it had none.
  string message_id = 1;
  CancelRefusalReason reason = 2;
}
enum CancelRefusalReason {
  CANCEL_REFUSAL_UNSPECIFIED = 0;
  CANCEL_REFUSAL_PAYLOAD_ABOARD = 1;      // a robot carries the payload
  CANCEL_REFUSAL_PAYLOAD_MAY_BE_ABOARD = 2;  // it is being handed over, or nothing tells
}
```

- `CancelOrderResponse.accepted` 의 뜻은 그대로 「틱에 넘겼다」이다. 접수 때 판정하면 한 틱 낡은 상태로 답하게 된다.
- 거절은 원장에 상태 한 줄로 남아 `seq` 를 받는다. 끊긴 상위도 이어 받고, `GetOrderStatus` 의 답에도 마지막 거절이 실린다.
- **거절한 취소는 처리한 취소다**: 원장이 「남은 취소」를 가리는 물음(`pending_withdrawals` · `record_withdrawal`)이 이 줄을 처리로 읽어야 한다. 그러지 않으면 다시 켤 때 거절한 취소를 또 판정하고, 그때 로봇이 짐을 내렸으면 취소로 끝낸다.
- 같은 `message_id` 로 다시 오면 다시 판정하지 않는다. 새 `message_id` 는 새 요청이고 다시 판정한다.
- 상태의 이름은 늘리지 않는다. 거절한 주문은 취소된 적이 없으므로 `ORDER_PROCESSING` 이다. `refuse_wait` 로 선 주문에는 `exception_report` 가 그대로 듣는다.

## 4. 목적지 변경 `ChangeOrderDestination`

```proto
message ChangeOrderDestinationRequest {
  probe.common.MessageEnvelope envelope = 1;  // a resend keeps its message_id
  string external_id = 2;
  string destination = 3;                     // named as in SubmitOrderRequest
}
message ChangeOrderDestinationResponse {
  probe.common.MessageEnvelope envelope = 1;
  bool accepted = 2;
  DestinationRefusal refusal = 3;             // set iff `accepted` is false
}
```

| `DestinationRefusal` | 뜻 |
|---|---|
| `UNKNOWN_ORDER` · `ENDED` · `NOT_TAKEN_IN` | `PriorityRefusal` 과 같음. `NOT_TAKEN_IN` 은 관제가 다시 켜진 뒤 짐을 가진 로봇을 아직 듣지 못한 때에도 준다(#666) |
| `UNAVAILABLE` | 그 이름의 자리가 없거나 내릴 수 없음(방향 · 규약 · 꺼진 설비 · 받지 않는 짐). 접수에서 목적지를 거절하는 판정과 같은 함수를 쓴다 |
| `NO_ROUTE` | 로봇이 선 자리에서 갈 길이 없음 |
| `HANDOVER_STARTED` | 원래 목적지에서 놓기를 시작함 |
| `NOT_CONFIRMED_ABOARD` | 보류 중이고 짐이 로봇에 있는지 모름. 사람이 확인한 뒤에 다시 보냄 |
| `NOT_ONE_DROP` | 남은 일이 「한 곳에 내리기」 하나가 아님(작업양식 · 여러 단계). 어느 단계를 바꿀지 알 수 없음 |

- **언제든 받는다**: 싣기 앞 · 나르는 중 · 보류 중. 싣기 앞이면 내릴 곳만 바뀐다. 취소를 거절당한 적이 없어도 된다.
- **나르는 중**: 로봇이 이미 받은 길 위에서 있는 경로 변경(ADR-106 · `where_course_changes`)으로 새 길을 받는다. 멈춤을 새로 만들지 않는다.
- **보류 중**: **상위를 기다리던 보류(상위의 취소 · 노출 시한)만 이어 간다**(#666). 고장 · 회로 차단 · 비상정지 · 솔루션 정지 · 사람 때문에 선 주문은 목적지만 바뀌고, 사람이 「이어 가기」를 할 때까지 선다. 상위의 말로 회로 차단기를 풀지 않는다. 마지막에 그 자리의 설비 규약으로 내린다. 「다시 운반」은 이동만 하고 사람이 내린다. 이 둘을 섞지 않는다. 짐을 모르는 보류(`Unknown`)는 받지 않는다(`NOT_CONFIRMED_ABOARD`).
- **끝**: 새 목적지에 내리면 `ORDER_COMPLETED`(끝난 까닭 없음 · 짐의 자리 = 새 목적지). `accept_hold` 로 취소를 이미 받은 주문은 `ORDER_CANCELLED` · 까닭 `UpstreamCancel` · 짐의 자리 = 새 목적지로 끝난다.
- 같은 목적지로 바꾸라는 요청은 받음이고 아무것도 바뀌지 않는다. 상위를 기다리며 서 있는 주문에는 「원래 목적지로 이어 가라」가 된다(여러 단계 주문과 노출 시한의 보류도).
- 받기 전에 원장에 적는다(우선순위 변경과 같음). 원장이 끊겼으면 처음에 거절하고, 달리는 로봇은 원장이 변경을 쥔 뒤에 돌아선다. 재시작 뒤에도 새 목적지로 간다. 주문이 처음 적은 목적지는 지우지 않고 이력에 남긴다.

## 5. 콘솔과 상위 시뮬레이터 (S3)

- 콘솔: 주문에 「취소 거절됨 · 까닭 · 때」와 「목적지가 바뀜 · 앞의 곳」을 보인다. 관제의 주문 조회에 `cancel_refusal { reason, at_ms }` · `destination_changed_from` 을 더한다.
- 상위 시뮬레이터: 취소가 거절되면 정해 둔 곳(없으면 그 주문의 출발지)으로 목적지를 바꾼다. 거절된 수를 따로 센다.

## 6. 묻지 않고 정한 것

| 결정 | 까닭 | 틀리면 드는 비용 |
|---|---|---|
| 받는 도중의 취소는 거절 | 이재를 끊지 않음(ADR-085) | 판정 한 줄 |
| `refuse_wait` 는 대기 노드로 감 | 통로에 서면 라인을 세움(P17) | 가는 이동을 빼면 됨 |
| 목적지 변경은 취소와 상관없이 언제든 받음 | 상위가 바꾸는 까닭을 관제가 알 필요가 없음 | 조건 한 줄 |
| 짐의 종류마다의 값은 나중(S4) | 관제 설정 하나가 Master 의 결정이고, 섞인 현장이 필요로 하면 있는 길에 칸을 더함 | 없음 |
