# TASK-199 S5 설계 — 작업 대상 판정 (H8)

> #241 · 근거 = [TASK-199.md](../../04_implementation/tasks/TASK-199.md) §2 S5 · 감사 H8 · ADR-034 ③(거절 어휘 7종 · 4 `DestinationUnavailable` · 5 `NoRoute`) · ADR-037 ①③(스텝 = 노드에서 이동 + 행위)
> 실사 = #241 Explore + 직접 확인. **Master 결정 둘**(§4 D1 · D2) — 나머지는 계약대로.

## 1. 지금의 구멍 (HEAD `6528813d`)

| # | 자리 | 지금 | 결과 |
|---|---|---|---|
| H8-a | Fleet `admit`(`fleet_core.rs:2687`) | Transport · Move 의 intent 끝점만 판정. `steps` 는 능력 판정에만 쓴다 | `steps` 가 있으면 계획은 intent 를 무시하고 `steps` 를 쓴다(`order.rs:443`) → 오타 대상으로 수락 · 계획 |
| H8-b | 작업양식을 펼친 대상 | `admit` 의 `_ => {}` 주석은 「펼칠 때 판정한다」인데 `template.rs` `expand` 는 미보유 · 바인딩 누락만 본다 | H8-a 와 같은 구멍 |
| H8-c | dispatch 때 경로 계획 실패(`plan_and_attach_route` `:4364`) | 실패 이유를 버리고 spec 을 그대로 보낸다 · 로그도 없다 | route 없이 출발 |
| H8-d | Solution `skeleton_steps`(`fleet_client.rs:694`) · `ordersim_client.rs` `wire_steps` | 모르는 action → `Move` · 없는 target → `""` | 조용히 바뀐다. 빈 target 은 Fleet 가 양식을 빼서 막지만 주문은 `UnknownJobTemplate` 으로 거절된다 |
| 곁 | 포트 별칭 | Solution 게이트(`gate_checks.rs` `names`)는 노드 id · 포트 id · **포트 별칭**을 받는다. Fleet `PortMap` 은 id 만 안다(월드 IR 에는 `label` 이 실려 온다) | 별칭 대상 양식이 게이트를 통과한 뒤 Fleet 에서 길을 잃는다. 판정을 넣으면 `DestinationUnavailable` 로 바뀐다 |
| 곁 | 존 대상 | `OrderStep.target` 문서는 「노드 또는 존」인데 `plan_missions` 는 존을 노드로 바꾸지 않는다. ADR-037 은 노드만 말한다 | 존 대상은 계약 밖 — 문서를 고치고 판정에서 거절 |

## 2. 구조

```mermaid
flowchart TD
  sub["SubmitOrder / 콘솔 주문 / 복원"] --> exp["작업양식 펼침<br/>(미보유 · 바인딩 누락 = 기존 거절)"]
  exp --> admit["admit — 판정 순서 = ADR-034 ③"]
  admit --> steps{"effective_steps<br/>(steps 가 있으면 steps, 없으면 intent 끝점)"}
  steps --> resolve["대상마다 resolve<br/>노드 id → 그대로<br/>포트 id → 접점 노드<br/>포트 별칭(D1) → 포트 id → 접점 노드<br/>그 밖(존 · 오타 · 꺼진 것) → 없음"]
  resolve -- "하나라도 없음" --> rej4["거절 DestinationUnavailable"]
  resolve --> path["이어진 대상 사이 shortest_path<br/>(같은 노드면 건너뜀)"]
  path -- "하나라도 실패" --> rej5["거절 NoRoute"]
  path --> plan["수락 · plan_missions<br/>(별칭은 포트 id 로 바꿔 둔 steps)"]
  plan --> tick["틱: 할당 → plan_and_attach_route"]
  tick -- "navigate 인데 경로 없음 (D2)" --> hold["보내지 않음 — 태스크는 Pending 으로 남아<br/>다음 틱에 다시 할당 · 계획<br/>전환 때 경고 한 줄 + 관제 알람"]
  tick -- "경로 있음 / 행위 태스크" --> send["dispatch"]
```

## 3. 조각

1. **Fleet 판정**(`fleet_core.rs` `admit`): `order.effective_steps()` 를 기준으로 판정한다(계획과 같은 목록). intent 끝점 판정은 `steps` 가 비었을 때의 특수형이 된다(ADR-037 ② — 모드 A 는 시퀀스의 기본값). 주석 `_ => {}` 를 고친다. 기존 시험 `an_unroutable_order_is_refused_with_its_reason` · `an_order_to_nowhere_is_refused` 는 그대로 통과해야 한다.
2. **대상 풀기**(`WorldContext`): `resolve(place) -> Option<&str>`(노드면 그대로 · 켜진 포트면 접점 노드 · 없으면 `None`). 지금의 `node_of` 는 모르는 값을 그대로 돌려줘 오타가 노드 id 처럼 흘러간다 — 판정은 `resolve` 를 쓴다.
3. **dispatch 보류**(`begin_tick`): navigate 태스크에서 `planner.plan` 이 실패하면 `DispatchIntent` 를 만들지 않는다. 행위 태스크(포트 target)는 지금처럼 통과. 전환 때만 경고(태스크 id 로 중복 제거 — `signaled_holds` 와 같은 관용구). **#241 구현 범위 = 주문 태스크 할당 경로만.** `park_spec` · `charge_nav_spec`(주차 · 충전)은 자기 상태 기계가 디스패치를 추적해, 보내지 않으면 그 기계가 「보냈다」고 믿고 기다린다 — 그 경로의 보류는 상태 기계와 함께 다룰 예정된 작업으로 남긴다(지금은 예전처럼 route 없이 보낸다).
4. **Solution 쪽**: `validate_skeleton`(저장 422)에 action 닫힌 목록(`move` · `navigate` · `pick` · `drop` · `work_instruction`)과 Primitive 의 target 필수. `skeleton_steps` · `wire_steps` 는 모르는 action 을 `Move` 로 바꾸지 않고 `STEP_KIND_UNSPECIFIED` 로 보낸다 → Fleet 가 그 양식을 빼고 경고한다(빈 target 과 같은 처리). 게이트 검사에 「모르는 action」 한 줄.
5. **문서**: `OrderStep.target` 문서 「노드 또는 포트」 · ADR-034 ③ 4 · 5 행에 「`steps` 의 대상마다」 한 줄(Amendment 아님 — 원문 「출발지 · 목적지 중 하나라도」의 일반화).

## 4. Master 결정 (#241 확정)

- **D1 확정 = 현장 옵션 `order_targets`**(Master: 「주문에 포트 id 를 보낼지 별칭을 보낼지는 계약이고, 해석하는 쪽은 옵션대로 해석하면 그만 · 자동이면 제안대로」). `SitePolicy`(`InitFleet.policy_json`)에 칸 하나 — `id` = 노드 id · 포트 id 만 / `auto`(기본) = id 를 먼저, 없으면 하나로만 맞는 별칭. 「별칭만」은 두지 않는다(id 를 거절할 까닭이 없다). Solution 승격 게이트도 같은 옵션으로 판정한다. 옵션 설명에 「별칭은 바꿀 수 있는 표시 이름 — 두 포트의 별칭을 맞바꾸면 `auto` 에서는 같은 이름의 주문이 다른 포트로 간다 · MES 를 붙이는 현장은 `id`」.
- **D2 확정 = 권고대로**(보류 + 상태 알람).

아래는 결정 전 권고 원문.

- **D1 포트 별칭을 어디서 푸나.** 권고 = **Fleet 가 푼다** — 월드 IR 에 이미 `label` 이 온다. 상위(MES)가 바인딩 `{x}` 로 넘기는 값과 날 `steps` 까지 한 곳에서 덮인다. 별칭이 둘 이상의 포트에 붙어 있으면 모호하므로 「없음」(`DestinationUnavailable`). 다른 길 = Solution 이 보낼 때 id 로 바꾼다(작업양식 리터럴만 덮이고 상위 바인딩은 못 덮는다) · 게이트가 별칭을 받지 않는다(기존 양식이 깨진다).
- **D2 dispatch 때 경로가 없으면.** 권고 = **보류**(보내지 않고 태스크를 Pending 으로 둔다 · 다음 틱에 다시 계획). 수락 때 이미 길이 있었으니, dispatch 때의 실패는 그 사이 월드가 바뀌었거나(운영 꺼짐) 로봇이 그래프 밖에 있는 경우다 — 일시적일 수 있고 실패로 끝내면 주문이 사라진다(도메인 원칙 「오더 유실 금지」). 보이게 하는 장치 = 상태 알람 `fleet_route_unavailable`(보류 중인 태스크가 있는 동안 · S4 의 `fleet_ledger_stalled` 와 같은 모양). 다른 길 = 태스크 실패(미션 실패 경로로 상위에 보고).

## 5. 시험

| 조각 | 시험 |
|---|---|
| 1 · 2 | `steps` 의 오타 대상 → `DestinationUnavailable` · `OrderReceived` 없음 / 작업양식 리터럴 오타 · 바인딩 값 오타 → 같음 / 끊긴 두 `steps` 대상 → `NoRoute` / 존 대상 → `DestinationUnavailable` / 별칭 → 수락 · 계획된 행위 태스크가 포트 id 를 든다 / 모호한 별칭 → 거절 |
| 3 | 수락 뒤 링크를 끈다 → 그 틱에 dispatch 없음 · 알람 섬 / 링크를 켠다 → 다음 틱 dispatch · 알람 내림 / 행위 태스크는 보류되지 않음 |
| 4 | 저장 422(모르는 action · target 없음) / `skeleton_steps` 가 모르는 action 을 `Move` 로 바꾸지 않음 / 게이트 실패 줄 |
| e2e | 넣지 않았다(#241) — 거절은 런타임을 거쳐도 `process_order` 한 길이고, 그 길은 `async_an_unroutable_order_is_refused_through_the_runtime` 가 이미 지난다 |
