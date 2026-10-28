# TASK-134 T1a — 경로 창 갱신 계약 (ADR-103 D2)

| 항목 | 값 |
|---|---|
| 상태 | **진행 (#367)** — 1단계 계약 배선 `768a7327` · 2단계 관제 창 계산 · 로봇 쪽 = Pulse ⑳ · 남음 = VDA5050 매퍼 · `ACCEPTED_CONTRACTS` 4..=4 로 닫고 Pause 경로 걷기 · 실제 스택 확인 |
| 근거 | [ADR-103](../../03_design_artifacts/adrs/ADR-103_Traffic_Holds_Nodes_And_Links_Released_In_A_Window.md) D2 · D3 ① · [MS-015](../milestones/MS-015_Traffic_Policy.md) T1a |

## 1. 지금 있는 것 (실사)

- conduit `DispatchRequest.route` = 경로 노드 id 열 전체 · 로봇은 `RobotState.route_next`(다음에 갈 노드의 `route` 안 번호)로 진행을 알린다.
- 관제 교통 = 경로상 다음 구역을 거리와 상관없이 요청(`next_hop_zones`) · 거절되면 Pause.
- 계약 버전 = `DOORS_CONTRACT` 3 · `ACCEPTED_CONTRACTS` = 2..=3(`handover.rs`).
- VDA5050 매퍼 `task_spec_to_order` = **경로를 싣지 않는다** — 「ORIGIN → 목적지」 노드 둘 · 엣지 하나 · 모두 `released: true` · `orderUpdateId` 0.

## 2. 규칙 (conduit · VDA5050 공통)

1. **base 는 늘리기만 한다.** 이미 내준 노드 · 엣지는 줄이거나 바꾸지 않는다(VDA5050 규칙). 개정 번호는 늘기만 하고, 로봇은 받은 것보다 낮은 개정은 버린다.
2. **로봇은 base 의 끝 노드에서 선다** — 그 노드에 정확히 서도록 미리 감속한다. base 가 늘면 서지 않고 이어 달린다. 끝 노드가 경로의 마지막이면 지금처럼 도착이다.
3. **관제가 base 끝을 정한다** = 다음 중 가장 앞(가까운) 자리:
   - 교통이 허가하지 않은 첫 구역(폴리곤)의 **진입 직전 노드**(ADR-103 D3 ①) — 구역 요청은 그 구역의 진입점이 「앞 N 노드 · 정지 거리」 창 안에 들어올 때 한다(지금처럼 거리와 상관없이 하지 않는다).
   - 그 밖에는 「앞 N 노드」와 「링크 속도의 정지 거리 + 갱신 지연 동안 달리는 거리」 중 긴 쪽까지(N = 현장 옵션 · 기본 = 최소 3).
4. **끊으면 안 되는 자리**: 문 통과(`DoorPass` 의 `before` – `after`) · 도크 진입(진입 노드 – 도크 노드)의 가운데서 base 를 끝내지 않는다 — 그 구간은 통째로 내주거나 앞에서 끊는다.
5. **교통 집행에 Pause 를 쓰지 않는다.** 운영자 일시정지 · 취소 · 비상정지 인터럽트는 그대로.

## 3. conduit 계약 (버전 4 = `ROUTE_WINDOW_CONTRACT`)

**release 는 새 RPC 가 아니라 인터럽트 종류 하나로 싣는다**(#367 — 설계 자료 §4.1 「작업 도중 경로를 바꾸는 명령은 인터럽트 통로에 함께 싣는다」 · gRPC · MQTT 토픽 · 포트 `Interrupt` · 런타임 배선을 그대로 쓴다).

| 자리 | 추가 | 뜻 |
|---|---|---|
| `DispatchRequest` | `optional uint32 released_until` | 처음 내주는 base 의 끝 = `route` 안 번호(그 노드까지 가도 됨). 버전 4 로봇에게 관제는 늘 채운다 |
| `InterruptKind` | `RELEASE = 5` | base 를 늘린다 |
| `InterruptRequest` | `task_id`(기존) · `uint32 attempt` · `uint32 revision` · `uint32 released_until` | RELEASE 일 때만 채움 · `revision` = 그 시도 안에서 1 부터 늘어남 |
| 포트 `Interrupt` | `Release { task_id, attempt, revision, released_until }` | VDA5050 어댑터는 이것을 order update 로 옮긴다 |
| `RobotState` | `optional uint32 released_until` | 로봇이 지금 쥔 base 끝 — **확인이자 관제 재시작 회복 기준**(Pulse ④) |

로봇 규칙(Pulse 의견 #367 반영):
- `task_id` + `attempt` 가 지금 실행 중인 것과 다르면 무시한다 — 앞 시도의 늦은 release 가 새 시도의 base 를 늘리지 않게(①).
- 같거나 낮은 `released_until`(또는 `revision`)은 무시한다 = 멱등(②).
- `released_until` = 0 허용(출발 노드에서 대기) · `starts_on_link` 이면 최소 1(⑤).
- base 끝이 `DoorPass.before` 이면 거기서 서되 문 단계(열림 요청)는 시작하지 않고, base 가 `after` 까지 덮을 때 시작한다. 도크도 진입 노드의 핸드셰이크는 base 가 도크(접촉) 노드까지 덮을 때 시작한다 — 교통 대기 동안 PIO 단계 시한(TASK-222)이 서지 않게(③). 로봇 쪽 방어: base 끝이 문 구간 한가운데인 release 는 받지 않고 앞 base 를 유지 · 그런 dispatch 는 거절 사유.
- base 끝에서 기다리는 동안 `run_state` 는 `Navigating` 그대로(새 상태 없음) — 관제가 「교통 대기」(섰고 `route_next` > `released_until`)와 「막힘」(base 끝 전에 섬)을 `route_next` · `released_until` 로 가른다(⑥).

관제 규칙:
- **RELEASE 는 응답을 기다리지 않는다**(MQTT = 비보존 · QoS 1 · 유실 · 중복 가능) — 확인은 상태 프레임의 `released_until`. 그것이 관제가 내준 값보다 낮으면 최신 release 를 다시 보낸다(②) · gRPC 는 RPC 응답 그대로.
- 관제가 다시 시작하면 로봇이 알린 `released_until` 까지의 자원을 그 로봇이 쥔 것으로 다시 잡는다(④).

- `ACCEPTED_CONTRACTS` = 4..=4 — 관제와 로봇이 한 저장소라 함께 들어간다(메인 관제 쪽 + Pulse 로봇 쪽을 같은 merge 순서로). 「경로 통째」 경로는 남기지 않는다(ADR-103 D2).
- `TaskFailed` 에 새 사유 없음 — base 끝에서 오래 서는 것은 관제 정체 알람(`robot_drive_stalled` · holders)이 알린다.

## 4. VDA5050 매퍼

- 경로를 노드 · 엣지 열로 싣는다(노드 = 월드 좌표 `nodePosition` · 엣지 = 링크 · `maxSpeed` = 링크 속도 상한) · `released` = base 안이면 true.
- base 가 늘면 order update(`orderUpdateId` + 1) — 마지막 base 노드에서 이어 붙이고(같은 `nodeId` · `sequenceId`), 새로 내준 노드 · 엣지 + horizon.
- 목적지 노드에 작업 동작(지금 `actions`)을 단다.
- **주의**: `interrupt_to_instant_actions` 의 와일드카드는 모르는 인터럽트를 `startPause` 로 바꾼다(안전 쪽 기본값) — `Interrupt::Release` 가 여기 닿으면 로봇은 서고 관제는 달리는 줄 안다(무언정지). 지금은 VDA 어댑터가 인터럽트를 보내는 런타임 경로가 없고 VDA 로봇은 계약 4 를 알리지 않아 닿지 않지만, 이 단계에서 Release 를 order update 로 따로 처리한다(#367 2단계 검토).

## 5. 관제 쪽 (메인)

- 로봇별 base 상태(`released_until` · `revision`) · 틱마다 base 끝 계산(§2-3 · 2-4) → 늘었으면 RELEASE · 상태 프레임이 낮으면 다시 보냄 · 재시작 회복.
- 구역 요청을 창 안으로 제한 · 버전 4 로봇은 Pause 대신 base 를 멈춤.
- `FleetInterfacePort` 에 release 를 보내는 길(conduit · VDA5050 · stub).
- 시험: 결정론(창 끝 = 진입 직전 노드 · 문 · 도크 구간을 끊지 않음 · 늘기만 · 개정 증가) + 실제 스택(Pulse 쪽 merge 뒤).

## 6. 로봇 쪽 (Pulse)

- `released_until` 을 읽어 그 노드에서 선다(감속 포함) · RELEASE 인터럽트로 늘린다 · §3 로봇 규칙 · `RobotState.released_until` 을 알린다 · 계약 버전 4 알림.
- robot-sim(가상) · robot-serve(실물 서버) 모두.
- 시험: base 끝 정지 위치 · 이어 달리기에서 멈추지 않음 · 문 · 도크 구간.
