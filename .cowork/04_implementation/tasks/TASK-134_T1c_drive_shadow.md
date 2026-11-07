# TASK-134 T1c — 주행 그림자 (`drive_shadow`) 구현 설계

| 항목 | 내용 |
|---|---|
| 상위 | [TASK-134_design.md](TASK-134_design.md) §8 · [ADR-103](../../03_design_artifacts/adrs/ADR-103_Traffic_Holds_Nodes_And_Links_Released_In_A_Window.md) D4 · [MS-015](../milestones/MS-015_Traffic_Policy.md) T1c · 이월 B146 |
| 상태 | **설계 (#414)** — ADR-103 D4 의 범위 안 구현 설계(새 결정 없음 · 판단 = 메인) |
| 다음 | S4 내준 base 위 닿음(브랜치 `shadow/t1c`) — S2b `ed835a44` · S3 `af2f881a` Done #416 · 드릴 측정 중에는 `.rs` 없음 |

## 1. 그림자가 실제로 막아야 하는 것

T1b 자원 규칙이 이미 막는 것과 겹치지 않게 범위를 좁힌다.

| 상황 | 지금 누가 막나 | 그림자 몫 |
|---|---|---|
| 같은 링크 위 따라감 · 마주 봄 | T1b 노드 배타(달리는 링크 · 받고 안 지난 release 를 잡음) — 같은 링크를 두 로봇에 내주지 않는다 | 없음(자원 규칙이 깨졌으면 = 결함 알람만) |
| 서는 노드 × 이웃 노드 · 달리는 링크 × 노드 | ADR-105 노드 쌍 · 링크 × 노드 쌍(`NodePairs`) | 없음 |
| **나란한 · 엇갈리는 링크 사이의 몸체 간섭** | **없음** — 링크 × 링크 구간 표가 없다 | **① 주 대상**. 사례 ⑱-23: 2.5 m 간격 노드 n00235 · n00244 의 나란한 통로에 폭 2.0 m roll_lift 두 대 · 몸체 간격 0.54 m |
| **링크 중간에 선 로봇의 몸체**(취소 뒤 멈춤 · 필드 정지 · 작업 없이 선 로봇) | `take_links_under` 가 그 링크 · 양 끝 노드만 잡는다 — 이웃 링크를 달리는 로봇과의 몸체 간격은 안 본다 | **② B146**. 사례 ⑱-22 겹침 셋 |
| **그래프 밖 로봇**(수동 · 경로 모름 · 회피 중) | 없음 | **③** 몸체를 가장 가까운 링크 구간으로 투영 · 회피 중 로컬 경로는 T3c 뒤 |
| 따라감의 속도 조절(정지 · 재출발 줄이기) | — | **T8**(속도 상한 계약 칸 · Pulse) — 이번 범위 밖 |

교통 조율이지 안전 장치가 아니다(ADR-103 D4 · 안전 = 로봇 스캐너). 목적 = 둘째 겹으로 보호 정지 · 근접을 줄인다.

## 2. 이미 있는 것 (연결 대상 · 재고 = #414 세션 로그)

- 외곽선 · 색인 체계 — `node_pairs.rs` `NodePairs::refresh` · `RobotOutline`(= `Footprint` + 제자리 회전 + 곡선 추종) · `Partner::between` · 외곽선은 늘기만 한다.
- 링크를 달리는 몸체의 기하 — `probe-world` `interference.rs` `link_covers`(직선 = 사각형 · 곡선 · 옆걸음 = 0.1 m 자세) · 균일 격자 후보.
- 창 늘리기 판정의 자리 — `fleet_core.rs` `grow_release` 의 `holds.first_held` 뒤 · 막힘 기록 `node_waits` → 정체 알람(`robot_drive_stalled` variant) · 고리 탐지(`find_wait_rings`).
- 정지 거리 — `stopping_way(speed)` = v²/2a + v·지연(창 길이와 같은 식).
- 몸체 맞댐의 선례 — `FieldAhead`(필드 정지 로봇 앞 띠 × 다른 몸체 원).
- 틱 측정 — `tick_times.rs` `Phase` · `Lap`.
- 폭 여유 = 모델의 `field_side_margin_m`(ADR-105 표와 같은 값 · 현장이 스캐너 그림에서 넣는다). **현장 통로 간격을 따로 묻지 않는다** — 로봇끼리 필드를 건드리는 거리가 이미 모델 값으로 들어와 있다.

## 3. 설계

### 3.1 링크 × 링크 구간 표 (월드 · 외곽선이 바뀔 때만)

- `probe-world` 에 `interfering_link_spans(world, outlines) -> Vec<LinkSpanPair>` — 링크 a 의 구간 [s0, s1] 을 외곽선 i 로 달리는 몸체(+ 옆 여유)와 링크 b 의 구간 [t0, t1] 을 외곽선 j 로 달리는 몸체가 닿는 쌍. 조각 = 0.25 m(곡선 0.1 m 자세는 `link_covers` 와 같은 표본) · 이어지는 조각은 구간으로 합친다.
- 같은 링크끼리만 빼고, 끝 노드를 공유하는 두 링크는 넣는다(#414 S1 구현 때 정정) — 노드를 막 지나 떠나는 로봇과 그 노드로 다가오는 로봇의 몸체 간격은 노드 배타가 보지 않는다(노드를 지나면 놓아 준다). 표본 = 직선 0.25 m · 곡선 0.1 m · 이어지는 표본은 한 구간 · 구간을 표본 한 칸씩 넓힌다(표본 사이 로봇을 놓치지 않게) · 구간 = 로봇 **중심**의 링크 위 거리.
- ~~링크 × 노드 쌍에 링크 위 구간~~ 하지 않는다(#414 S1) — 노드에 선 몸체 × 링크는 기존 링크 × 노드 쌍이 링크 통째로 막는다(`across_link`). 링크 위에 선 몸체 × 다른 링크는 위 링크 × 링크 표가 맡는다.
- **실측(#414 · 50 대 시드 · release · 모델 4 · 노드 977 · 링크 1,281)**: 노드 쌍 표 4.4 ms · 링크 × 링크 구간 표 = 표본 0.25 m **570 ms** · 0.5 m **226 ms**(구간 수 같음 39,686 · 모든 링크에 걸침). → 표본 0.5 m 로 정함(구간을 한 칸씩 넓히므로 보수적).
- **관제 보관 = 틱 밖에서 계산(#414 실측으로 정함)**: 노드 쌍 표처럼 틱 안 `refresh` 에 얹으면 로봇이 접속할 때마다 틱 200 ms 를 넘긴다(#410 에 없앤 틱 넘침의 재발). 외곽선이 늘면 백그라운드 스레드(`spawn_blocking`)가 표를 계산하고 다 되면 `Arc` 를 바꿔 끼운다 · 계산 중에는 앞 표를 쓴다(외곽선은 늘기만 하므로 앞 표는 맞되 덜 촘촘할 뿐) · 처음 표가 오기 전에는 그림자가 판정하지 않는다(지금 거동) · 외곽선 색인은 `NodePairs` 와 같은 체계(그 외곽선이 표에 없으면 가장 넓은 외곽선의 구간으로 본다).

### 3.2 로봇의 점유 (틱마다)

로봇마다 「(링크, s0, s1, 외곽선) 열」 두 가지:

- **몸체** — 모든 보고 중인 로봇. 지금 포즈를 (링크, s) 로 투영(`LinkShape::locate` 공개 · 경로 위 로봇은 `route_next` 의 링크 · 그 밖은 격자로 가까운 링크) · 몸체 길이의 반 + 앞 여유만큼 앞뒤 구간. 노드 위(`node_at`)면 노드 점유로 둔다(노드 쌍이 맡음) — 링크 투영 안 함.
- **그림자** — 달리는 로봇만. 몸체 앞 끝부터 **내준 base 를 따라** 길이 L 까지(base 끝을 넘지 않는다 — 로봇은 거기서 선다). L = `stopping_way(v_eff)` · `v_eff` = min(보고 속도 + 가속 × 지연, 링크 속도 상한) · 감속 = 보고된 `drive_limits` 감속(없으면 `RELEASE_DECEL_MPS2`).
- `RobotInput` 에 `velocity` · 보고 감속 칸을 더한다(`robot_states` 가 스냅샷에서 옮김).

### 3.3 판정 (`grow_release` 안 · `first_held` 뒤) — #416 구체화

코드 대조 = `shadow/t1c` `30a1e500` 의 `grow_release`(구역 → `first_held` → `clear_of_lane` → `release_end` 순) · `NodeWait` · `find_wait_rings` · `reroute_blocked` · `standing_in_the_way` · `drive_shadow.rs` 의 `shadow` · `meets`.

**판정에 쓰는 점유(#416 정정)** — 처음 안은 「몸체 · 그림자」였으나 **몸체 + 내준 base(몸체부터 `release.until` 까지)** 로 바꾼다.

- 그림자는 base 끝을 넘지 않으므로(§3.2) 늘 base 안에 든다. 그림자로 판정하면 A 가 먼저 받은 base 의 앞쪽(아직 그림자가 닿지 않은 몫)과 나란한 링크를 B 가 다음 틱에 받을 수 있고, A 가 그 자리에 오면 B 와 만나 §3.4 일시정지로 간다. 먼저 받은 로봇이 뒤에 받은 로봇 때문에 서는 앞지르기다.
- 노드 점유의 원칙(「내준 것은 그 로봇의 것 · release 는 되돌리지 않는다」)과 같은 규칙이 되어, 틱이 바뀌어도 판정이 뒤집히지 않는다.
- 비용 = 그림자보다 보수적인 몫은 「base 길이 − 정지 거리」뿐이다. 창 길이가 정지 거리와 같은 식(`stopping_way`)이라 순항 중에는 거의 같고, 느릴 때만 조금 더 잡는다.
- base = `shadow(graph, route, (next, until), at_m, f64::INFINITY)` 로 얻는다(새 함수 없음).
- 그림자(속도 도달)는 §3.4(내준 base 위 닿음)와 release 없이 달리는 로봇(`drives_by_release` 거짓 · 점유 = 몸체 + 경로 끝까지의 그림자)에만 쓴다.

**요청 구간** — 새로 내줄 링크 `(route[i-1], route[i])`, i = `until + 1 ..= end` 각각의 **전체** `[0, length]`. 처음 안의 「+ 끝에서의 정지 거리」는 뺀다: 로봇은 `route[end]` 에 서고, 몸체가 노드 너머로 나오는 몫은 링크 × 노드 쌍(`across_link`)이 맡는다.

**자르기**

- 자리 = `first_held` 로 자른 뒤 · `clear_of_lane` 앞. i 를 앞에서부터 보며 링크 i 가 다른 로봇의 점유와 `meets` 이면 `end = i - 1` · 그 링크에서 닿은 로봇 전부를 holders 로 둔다.
- 노드 점유가 더 앞에서 잘랐으면 그쪽 기록 하나만 남긴다(지금 `short_of.get_or_insert` 와 같은 규칙 — 먼저 걸린 이유).
- `release.until` 아래로는 자르지 않는다 · `end <= until` 이면 내주지 않고 대기만 기록한다(지금 코드 그대로).
- 표가 아직 안 왔으면(`ShadowTable::ready` 거짓) 판정하지 않는다 = 지금 거동. 외곽선을 표가 모르는 로봇은 누구와도 닿는다(`meets` 그대로 · 보수적).

**차례** — 지금 `take_turns` 순서(오래 기다린 순) 그대로. 내준 직후 그 로봇의 점유에 새 base 를 더한다(`holds.take_route` 와 같은 자리) — 같은 틱에 뒤에 판정받는 로봇이 나란한 구간을 함께 받지 못한다. 엇갈림의 「한쪽만 기다림」이 이것으로 된다.

**대기 기록 · 소비처** — 따로 `shadow_waits` 를 두지 않고 `NodeWait` 를 넓힌다: `lane: bool` → `kind: WaitKind { Node, Lane, Shadow { link } }` · `node` = `route[i]`(들어가지 못한 링크의 끝 노드 = 노드 대기와 같은 뜻 「그 노드 앞에서 섰다」). 소비처마다:

| 소비처 | 그림자 대기에서 |
|---|---|
| `find_wait_rings` | 그대로(holders 를 고리 입력으로) |
| 정체 알람 단독 갈래 | variant `traffic_shadow` · params `link`(`from→to`) · `holders` · 문구 = 「옆 링크를 지나는 로봇과 몸체가 너무 가까워 앞 노드에서 기다린다 — 그 로봇을 확인」 |
| `ring_stall_text` | kind `shadow` |
| `held_by_unmovable` | `Node` 와 같게(holders 가 전부 못 비키는 로봇이면 참) |
| `push_idle_blockers`(`HeldInTheWay` 사슬) | 그대로 — 일 없이 링크 위에 선 로봇을 비켜 세운다(사람 조치는 마지막) |
| `standing_in_the_way` · `reroute_blocked` | 지금은 holder 가 노드 위(`node_at`)에 서 있어야 돌아간다 → **그림자 대기에서는 링크 위에 선 holder(속도 0 · 갈 길 없음 · 필드 정지)도 서 있는 로봇으로 본다** · `off` = `node`(= `route[i]`) · 달리는 holder 는 지금처럼 「앞 로봇 뒤에서 기다림」 |
| `gate_traffic` 의 `held_short` | 그대로 |

**시험(S3 끝 조건에 더함)** — 결정론(`ShadowTable::inline`): ① 나란한 통로 두 로봇이 같은 틱에 나란한 구간을 요청 → 앞 차례만 받고 뒤는 `traffic_shadow` 대기 ② 표 준비 전 = 지금과 같은 release ③ 외곽선 모르는 로봇 = 닿음 ④ 앞지르기 없음: A 의 base 앞쪽과 나란한 링크를 B 가 다음 틱에도 못 받음 ⑤ 서로의 base 를 기다리는 둘 = `traffic_ring` ⑥ 링크 위에 일 없이 선 로봇에 막힘 → 비켜 세움, 못 비키면 돌아가기(`off` = 그 노드) ⑦ 노드 대기가 앞서면 노드 기록만.

### 3.4 이미 내준 base 위의 닿음

- 내준 base 위에서 내 **그림자**가 다른 로봇의 **몸체**와 닿고(서 있는 로봇이 거기 섰거나 그래프 밖 로봇이 들어옴) 내가 그 전에 설 base 끝이 없다 → **일시정지 인터럽트**(ADR-103 D4 「급하면」) · 사유를 `shadow_paused` 로 따로 든다 — `resume_release_drivers` 가 풀지 않게 · 닿음이 풀리면 Resume.
- 두 로봇이 서로의 그림자에 마주 들어감(자원 규칙이 막았어야 함) → 둘 다 위처럼 + **Warning 알람** `traffic_shadow_head_on`(무언정지 금지 · 자동 해제).
- 따라감(내 그림자 × 앞 로봇 그림자 · 같은 방향) → 이번 범위에서는 창을 더 늘리지 않음만(§3.3) · 속도 상한은 T8.

**S4 구현 방안(#416 · 코드 대조 = `shadow/t1c` `af2f881a` 의 `paused` · `resume_release_drivers` · `release_ended_pauses` · `clear_route`)**

- **멈춤 조건** = release 로 달리는 로봇의 **그림자**(정지 거리)가 다른 로봇의 **몸체**와 `meets`. 그림자가 정지 거리이므로 닿는다 = 그 전에 설 수 없다 → 따로 「설 base 끝」을 찾지 않는다.
- **풀림 조건** = 그 로봇의 **내준 구간 전체**(`let_on`)가 아무 몸체와도 닿지 않음. 멈춘 로봇의 그림자는 속도 0 이라 거의 없어져서, 그림자로 풀면 출발 → 그림자 자람 → 다시 멈춤으로 떨린다 → 멈춤(그림자)과 풀림(내준 구간)을 달리 둔다(이력 · hysteresis).
- **기록** = 새 칸 `shadow_paused: HashMap<Uuid, Vec<Uuid>>`(로봇 → 닿은 로봇). 기존 `paused`(구역 멈춤)와 따로 둔다 — `resume_release_drivers` 는 release 가 자란 로봇의 `paused` 만 풀기 때문에, 같은 칸이면 다음 틱에 그림자 멈춤이 풀린다.
- **대기 기록** = `node_waits[로봇] = NodeWait { node: route[next], holders, kind: Shadow(지금 링크) }` → 고리 탐지 · 정체 알람 · 비켜 세우기가 그대로 받는다.
- **경로가 끝나면**(`clear_route`) `shadow_paused` 에서 빼고 `released` 에 넣는다 → `release_ended_pauses` 가 Resume(지금 `paused` 와 같은 길).
- **마주 들어감** = 같은 틱에 A 가 B 때문에 · B 가 A 때문에 멈춤 → 둘 다 **Warning** `traffic_shadow_head_on`(자동 해제 · 둘 중 하나가 풀리면 내림).
- **시험(엇갈림 장면 재사용)**: B 가 교차점 앞 1.5 m 를 1 m/s 로 달리고 A 가 교차점의 링크 위에 경로 없이 섬 → B 에 Pause · `shadow_paused` · `traffic_shadow` 대기 / 같은 입력으로 한 틱 더 → Resume 없음 / A 가 링크 끝 쪽으로 비킴 → Resume / 경로가 끝나면 Resume / 마주 들어감 → 둘 다 멈춤 + Warning.

### 3.6 기존 장치와의 관계 · 중복 점검 (#416 · Master 「기존 장애물감지 처리 및 중복되는 연산이나 로직」)

코드 대조 = `shadow/t1c` `af2f881a`. 로봇 쪽 장애물 감지(스캐너 · 필드 세트)는 안전 장치이고 그림자는 교통 조율이라 겹치지 않는다(ADR-103 D4). 관제 안에서 겹치는 것:

| # | 기존 장치 | 그림자와의 관계 | 판정 · 할 일 |
|---|---|---|---|
| ① | `node_holds` 의 로봇 자리 읽기 — `node_at` + 노드 밖이면 `take_links_under`(**링크 전부**를 돌며 로봇이 선 링크를 찾음) | `place_robots` 가 같은 틱에 `node_at` 을 다시 · 경로 밖 로봇은 `standing_off_route`(**링크 전부**)를 다시 돈다 | **연산 중복** — 로봇마다 링크 전체 훑기가 두 번(300 대 × 링크 1,000 = 틱당 60 만 번 거리 계산이 두 벌). 틱마다 한 번 「로봇 자리(노드 · 선 링크)」를 읽어 둘이 함께 쓴다 · S4 에서 합친다 |
| ② | `take_links_under` — 노드 밖에 선 로봇이 그 링크의 **양 끝 노드**를 잡음 | 그림자 ②(링크 위 선 로봇의 몸체)와 같은 장면 | **로직 보완 관계**(중복 아님) — 끝 노드 근처는 노드 점유가 먼저 잡고(`first_held` 가 먼저), 링크 가운데 몸체 × 다른 링크는 그림자만 본다(⑱-52 1 m 근접 = 이 몫). 순서 그대로 둔다 |
| ③ | `FieldAhead` — 보호 필드가 침범돼 선 로봇 앞의 **직선 띠**(다음 노드 쪽 · 폭 = 몸체 + 옆 여유 · `FIELD_REACH_M`)로 앞을 막은 로봇을 찾아 비켜 세우기 · 고리 입력(`field_waits`) | S4(내 그림자가 남의 몸체에 닿으면 멈춤)와 같은 질문(「내 앞에 누가 있나」)을 다른 기하로 답한다 | **로직 중복** — 때가 다를 뿐(그림자 = 스캐너 전 예방 · FieldAhead = 스캐너가 세운 뒤 복구) 기하가 둘이다. 직선 띠는 굽은 길에서 엉뚱한 쪽을 가리킨다. S4 뒤 `field_ahead` 를 그림자 자리(`let_on` · 몸체)로 바꾸고, 자리가 없는 로봇(표 전 · 경로 없음)만 직선 띠로 둔다 |
| ④ | `first_shadowed` — 창을 늘릴 때마다 다른 모든 로봇의 몸체 + 내준 구간을 새 `Vec` 으로 모음 | 그림자 자신 | **연산 낭비** — 틱당 로봇 수 × 로봇 수 할당. §3.5 의 「링크 → 점유 색인」을 틱마다 한 번 만들고 늘린 구간만 덧붙인다 · S4 에서 |
| ⑤ | 링크 × 노드 표(`interfering_link_nodes`)와 링크 × 링크 표(`interfering_link_spans`) | 둘 다 링크 자세를 따로 읽는다(`link_covers` · `read_links`) | 틱 밖 · 외곽선이 늘 때만이라 비용 작음 — **그대로**. 노드 쌍 표는 틱 안에서 계산(그림자 표는 틱 밖) — 300 대 시드에서 시간을 S5 에 함께 잰다 |
| ⑥ | `body_reach`(반대각 원)로 잰 몸체 간격(`field_waits` 의 가장 가까운 로봇) | 그림자는 외곽선(직사각형 + 여유) | 쓰임이 다름(고리 입력의 대략값) — 그대로 |

**정리**: 구조상 겹침은 ③(같은 질문 · 다른 기하) 하나, 연산 겹침은 ①(링크 전체 훑기 두 벌) · ④(틱 안 반복 할당). 셋 다 S4 에서 정리한다 — ①은 틱마다 로봇 자리 한 번 읽기, ④는 링크 색인, ③은 S4 의 멈춤 판정이 선 뒤 `field_ahead` 를 그림자 자리로.

### 3.5 측정 · 예산

- `Phase::Shadow` = `core.shadow`(`core.traffic` 안에 중첩 — 보고에 중첩을 적는다) · 틱 200 ms 중 ≤ 5 ms(300 대).
- 틱마다 비교 = 같은 링크 · 표에서 이웃한 링크에 몸체 · 그림자가 걸친 로봇 쌍만(링크 → 점유 색인).

## 4. 조각

| 조각 | 내용 | 끝났다고 말할 조건 |
|---|---|---|
| S1 | probe-world — `interfering_link_spans` · `LinkSpanPair` — **Done #414** | 단위 시험: 나란한 두 직선(1.5 m 닿음 · 1.7 m 안 닿음) · 직각 교차(교차점 둘레만) · 홀로 · 안 달리는 링크 · 노드를 공유하는 두 링크 — 시드 계산 시간은 S2(관제 `refresh` 에 얹을 때 잰다) |
| S2a | 관제 그림자 모듈 `drive_shadow.rs` — 표(틱 밖 스레드 · `inline` = 시험) · `Place` · `standing_on` · `standing_off_route` · `shadow` · `reach_m` · `meets` · `LinkShape::place` — **Done #414(브랜치 `shadow/t1c`)** | 단위 시험 넷: 나란한 통로 1.5 / 1.7 m · 양 끝은 안 만남 · 모르는 외곽선 · 그림자가 base 끝에서 잘림 · 링크 위 / 그래프 밖 투영 · 스레드 표 도착 |
| S2b | **Done #416 `ed835a44`** — 관제 코어 배선 — `WorldContext.shadow`(`node_pairs` 옆 · 월드를 새로 지으면 새 표) · `refresh_node_pairs` 가 같은 외곽선으로 `shadow.refresh`(틱마다 `poll`) · `RobotInput` 에 속도(`robot_states` 가 스냅샷 `velocity` · `drive_limits` 감속에서) · 틱마다 점유 열 · `Phase::Shadow` · 시험대 · 결정론 시험은 `ShadowTable::inline` | 판정 없이 점유만 계산 · `core.shadow` 실측 |
| S3 | **Done #416 `af2f881a`** — 창 늘리기 판정(점유 = 몸체 + 내준 base) · `WaitKind::Shadow` · `traffic_shadow` variant · 고리 입력 · 링크 위 holder 돌아가기 — 상세 = §3.3(#416) | 시험대(TASK-237) 장면: ⑱-23 나란한 통로 · ⑱-22 링크 위 선 로봇 — 끄면 겹침 · 켜면 간격 ≥ 여유 · §3.3 결정론 시험 ① – ⑦ |
| S4 | 내준 base 위 닿음 · `shadow_paused` · `traffic_shadow_head_on` · **중복 정리 §3.6 ①③④**(틱마다 로봇 자리 한 번 읽기 · 링크 → 점유 색인 · `field_ahead` 를 그림자 자리로) | 결정론 시험: 그래프 밖 로봇이 base 앞에 들어옴 → 일시정지 → 비키면 Resume · Pause 가 다음 틱에 풀리지 않음 |
| S5 | ⑱ 드릴 · 300 대 예산 | 같은 조건 ⑱ 대비 최소 몸체 간격 · 보호 정지 · 1 m 안 근접 · p50 · p90 · `core.shadow` ≤ 5 ms |

로봇 쪽(Pulse) 일 없음 — 계약 칸은 T8(속도 상한) · T3c(회피 중 로컬 경로) 때.

**구현 메모(#416)** — S2b: 점유 계산 = `place_robots`(`gate_traffic` 의 `progress_and_holds` 바로 뒤 · `Phase::Shadow` = `core.traffic.shadow`) · `RobotInput.drive`(`DriveNow` = 보고 속도 + `drive_limits` 감속 · 가속 · 최고) · 표 = 단위 시험 빌드에서 `inline`(틱 사이 표 도착이 판정을 바꾸지 않게). S3: `first_shadowed`(요청 링크 전체 × 남의 몸체 + 내준 구간) · 내준 직후 `let_on` 에 더함 · `WaitKind { Node, Lane, Shadow(link) }` · 알람 `traffic_shadow` + `link` · 세 언어 문구 · `standing_in_the_way` 가 링크 위 경로 없는 holder 를 서 있는 로봇으로. **발견** = 다른 로봇의 링크가 내 끝 노드 옆을 지나면 기존 링크 × 노드 쌍이 먼저 잡는다 → 그림자의 순수 몫은 노드에서 먼 링크 구간(엇갈림 · 긴 나란한 구간의 가운데). 시험 장면 = 노드 없이 가운데서 엇갈리는 두 링크.

## 5. 남는 것 · 범위 밖

- T8 관제 속도 상한(따라감 감속 · 계약 칸 · Pulse) — 이 설계의 그림자가 근거.
- 짐 여유(B137) — 관제에 선언 칸이 없다 · 칸이 생기면 외곽선 폭에 더한다(외곽선 색인 체계 그대로).
- 회피 중 로봇의 로컬 경로(T3c) — 그 전에는 몸체 투영만.
- 콘솔 그림자 표시 — 디자인 요청 감(MS-015 「콘솔」 행).
