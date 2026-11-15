# TASK-199 S6 설계 — 재시작 뒤 교통 경로 재구성 (H15)

> #242 · 근거 = [TASK-199.md](../../04_implementation/tasks/TASK-199.md) §2 S6 · 감사 H15 · ADR-051 「범위 밖 — 교통 상태 재시작 의미」 · ADR-015(구간별 교통)
> Master 결정 필요 없음(#236 분류). 원장 표 · 화면 변경 없음.

## 1. 지금의 구멍 (실사 #242)

| 자리 | 지금 | 결과 |
|---|---|---|
| `FleetCore.routes` | dispatch 계획(`try_plan_route`)에서만 채운다 · 메모리뿐 | 재시작 뒤 비어 있다 |
| `gate_traffic` | `routes` 에 있는 로봇만 다음 구역을 요청한다 | 되찾은 주행 로봇은 구역 요청도 Pause 대상도 아니다 → 다른 로봇이 같은 구역을 허가받는다 |
| 원장 | 미션 DAG(`missions jsonb`)는 남지만 보낸 경로는 dispatch 사본에만 실린다 | 재시작한 관제는 로봇이 받은 경로를 모른다 |
| 재계획 | 가능하지만 격자형 배치에서는 같은 길이의 최단 경로가 흔하다 | 로봇이 실제로 따르는 경로와 다른 구역을 요청할 수 있다 |
| `paused` 집합 | 메모리뿐 · `RobotInput` 에 로봇이 보고한 `paused` 가 없다 | 재시작 직전에 멈춰 있던 로봇은 Grant 를 받아도 `paused.remove` 가 거짓이라 Resume 이 나가지 않는다 → 그 로봇이 구역을 계속 허가받은 채 서 있어 다른 로봇도 막힌다 |

## 2. 구조

```mermaid
flowchart LR
  confirm["confirm_dispatch<br/>로봇이 받은 경로"] -->|Task.route 에 적음| dag["미션 DAG<br/>missions jsonb"]
  dag -->|재시작 restore| core["새 FleetCore"]
  report["로봇 보고<br/>executing_task · position · paused"] --> rebuild
  core --> rebuild["restore_routes<br/>(reconcile 뒤 · gate 앞)"]
  rebuild -->|적힌 경로 · 없으면 현재 위치에서 재계획| routes["routes"]
  rebuild -->|보고가 paused| paused["paused"]
  rebuild -->|경로를 못 세움| closed["Pause + fleet_route_unavailable<br/>다음 틱 다시"]
  routes --> gate["gate_traffic<br/>Grant → Resume · Wait → Pause"]
  paused --> gate
```

## 3. 결정

1. **보낸 경로를 태스크에 적는다.** `confirm_dispatch` 가 로봇이 받아들인 그 경로를 `Task.route` 에 적는다. 미션 DAG 와 함께 `missions jsonb` 로 원장에 실리므로 마이그레이션이 없다(`serde(default)` · 빈 경로는 쓰지 않음 · 한 판 뒤 관제는 모르는 키를 무시한다 — ADR-077 「한 판 뒤까지 읽힌다」 유지). 결속을 원장에 두지 않는 conduit 로봇도 DAG 는 남으므로 같은 길로 돌아온다.
2. **틱이 되찾은 주행 로봇의 경로를 다시 세운다**(`restore_routes` · `reconcile_reports` 뒤 · `gate_traffic` 앞). 대상 = 로봇이 보고한 실행 태스크가 살아 있고 · 그 로봇에 결속되고 · `target` 이 있고 · `Dispatched`/`InProgress` 이며 · `routes` 에 그 로봇이 없을 때. 재시작 플래그를 두지 않는다 — 「결속된 주행 태스크에는 경로가 있다」는 불변식을 매 틱 지키는 것이라, 다른 경로로 경로를 잃어도 같은 자리에서 고친다.
3. **경로의 출처 순서** = 태스크에 적힌 경로 → (옛 원장 행처럼 없으면) 로봇의 현재 위치에서 목표까지 재계획. 적힌 경로가 로봇이 실제로 따르는 길이고, `next_hop_zone` 이 로봇 위치에서 가장 가까운 경로 노드부터 읽으므로 이미 지난 구간은 요청하지 않는다.
4. **로봇이 멈춰 있다고 보고하면 `paused` 에 넣는다.** `RobotInput.paused`(conduit `paused` · VDA5050 `paused`)를 싣고, 경로를 되세울 때 로봇이 멈춰 있으면 관제가 멈춘 것으로 다시 든다 → 그 뒤 Grant 면 Resume · Wait 면 Pause 를 다시 보내지 않는다. 남은 구간에 요청할 구역이 없으면(이미 마지막 구역) 곧바로 풀어 준다(`released`).
5. **경로를 세우지 못하면 닫힌 쪽으로.** 재계획 실패 · 위치 없음이면 그 로봇을 Pause 하고 S5 의 `fleet_route_unavailable` 알람에 함께 세운다. 다음 틱에 다시 세우고, 세워지면 보통의 판정(Grant → Resume)으로 돌아간다. 구역 판정 없이 달리게 두지 않는다(`gate_traffic` 의 fail-closed 바닥과 같은 원칙).

## 4. 알려진 한계 · 범위 밖

- **사람이 차량에서 멈춘 VDA5050 로봇**: VDA5050 `paused` 는 차량 버튼으로도 선다. 재시작 직전에 사람이 멈춘 로봇도 관제가 멈춘 것으로 들고, Grant 가 나면 Resume 한다. 재시작 없이도 Wait → Grant 한 번이면 같은 일이 생기므로 새 위험 등급은 아니다. 출처를 가르는 일은 첫 실어댑터(B2) 때.
- **충전 · 주차 이동**: `charge_assignments` · `park_moves` 는 미션 밖이라 재시작 뒤 그 태스크는 「모르는 태스크」(`robot_task_mismatch`)로 읽힌다. 교통 경로도 함께 없다. ADR-051 의 「`charge_assignments` 재시작 의미」로 남는다(별도).

## 5. 검증

- 단위(`fleet_core`): ① 원장을 거쳐 되살린 주행 로봇이 다음 구역을 요청해 다른 로봇과 같은 구역을 허가받지 않는다 ② 되세운 경로 = 보낸 경로(재계획이 아님) ③ 경로가 적히지 않은 옛 행은 현재 위치에서 재계획 ④ 멈춰 있던 로봇은 Grant 에 Resume 을 받는다 ⑤ 경로를 못 세우면 Pause + 알람 · 세워지면 내려감.
- 드릴(`servers/fleet/tests/conduit_interrupts.rs`): conduit 로봇 둘이 구역을 다투는 중 관제를 새로 띄우고 원장 상태를 되살린 뒤 셋째 로봇이 같은 구역을 요청 → 구역을 향해 풀려 있는 로봇이 둘이 되지 않는다.
- 변이: `restore_routes` 호출 빼기 · `paused` 다시 들기 빼기 · `Task.route` 기록 빼기 — 각각 위 테스트 하나 이상이 잡아야 한다.
