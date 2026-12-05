# TASK-134 T8 — 관제 속도 상한(흐름 제어) 설계 초안

| 항목 | 내용 |
|---|---|
| 상위 | [MS-015](../../04_implementation/milestones/MS-015_Traffic_Policy.md) T8(31행) · 순서 8(43행) · [ADR-103](../adrs/ADR-103_Traffic_Holds_Nodes_And_Links_Released_In_A_Window.md) D4(94 – 106행) · 후속 후보 「흐름」(338행) · Master 선례(328행) · 근거 = [TASK-134_T1c_drive_shadow.md](TASK-134_T1c_drive_shadow.md) |
| 상태 | **승인 (#528 Master 「이대로 승인」)** — §8 Q1 그대로 · ADR-103 **D12** 로 옮김 · 다음 = S0 계약(conduit 칸 · 포트 변이 · Pulse 와 맞춤) · `run_shares` M1 · 기준선 |
| 끝났다고 말할 조건(MS-015) | 같은 주행에서 정지 · 재출발 수가 줄고 처리량이 는다 · 로봇 쪽 = 속도 상한 계약 칸 |

기호: **base** = 로봇이 받은 release 끝까지의 길(ADR-103 D2) · **holder** = 로봇의 창을 막은 로봇(`NodeWait.holders`) · **상한** = 이 문서가 새로 만드는 관제 속도 상한(링크 속도 상한 · 로봇 자신의 한계와 다른 것).

## 1. 무엇을 줄이나 — 지금의 정지 · 재출발

- 뒤 로봇의 창이 앞 로봇(또는 교차하는 로봇)에 막히면 `grow_release` 가 base 를 늘리지 않고(`fleet_core.rs:15658`) 대기를 `node_waits` 에 적는다. 로봇은 링크 속도로 달리다 base 끝에서 스스로 감속해 선다(ADR-103 D2 63행) → 앞 로봇이 노드를 비우면 release 가 늘고 다시 출발한다. **이것이 줄일 「정지 · 재출발」이다.**
- 관제는 지금 이 사이에 속도를 말할 수단이 없다. conduit 의 RELEASE 는 노드 번호만 싣고(`conduit.proto:824 – 842`) 링크 속도는 로봇이 레이아웃 꾸러미에서 읽는다(`servers/robot/src/layout_store.rs:404`). 그림자는 닿으면 일시정지만 한다(`pause_shadowed` `fleet_core.rs:14834`) — MS-015 61행 「그림자는 겹치면 일시정지 · 릴리스 보류로만 푼다(속도 조절 · 우선순위 없음)」.
- Master 선례(ADR-103 328행): 관제는 로봇 **이동 속도에만** 관여했다(0 = 정지 · 낮추거나 높여 멈추지 않고 흐르게) · 그림자가 겹치면 속도 조절 + 우선순위로 풀어 교차 지점마다 구역을 두지 않았다(MS-015 61행 · M-26).

**공통 정책 한 문장**: *창이 막힌 로봇은, 막은 로봇이 그 자리를 비울 예상 시각에 base 끝에 닿도록 속도를 낮춘다.* 따라감 · 노드 교차 · 링크 엇갈림 · 방향 잠금 통로는 이 한 규칙의 사례이고 「막은 자리」의 뜻만 다르다(§3.2). 따라감만 따로 짓지 않는다.

## 2. 도메인 원칙 판정 (먼저)

| 원칙 | 이 설계에서 |
|---|---|
| P19 안전 최우선 · 최종 방어선 = 로봇 | 상한은 흐름 겹이다. 로봇에서 자기 한계와 **최솟값**으로만 합쳐져 더 빠르게 만들 수 없고, base(release) · 그림자 일시정지 · 로봇 스캐너는 그대로다 → 상한이 틀리거나 사라져도 **지금보다 위험해지지 않는다**(지금 = 상한 없음). 상한이 낮으면 속도별 필드 세트도 작아진다(부수 효과 · 측정 대상) |
| P16 무언정지 금지 | 상한 0 · 바닥 속도로 기어 base 끝에 선 로봇 = 지금과 같은 교통 대기 → 정체 알람(`robot_drive_stalled` · holders 이름)이 그대로 선다(§5). 상한을 따르지 않는 로봇 = 알람(§5) |
| P17 한 대가 라인을 세우지 않음 | 상한을 따르지 않는 로봇에게 Pause 를 걸지 않는다(base 가 이미 묶는다) — 그 로봇만 「상한 없는 로봇」으로 다룬다. 전체 방송 · 걸쇠 없음 |
| P18 느려짐이지 실패가 아님 | 상한은 실패 · 시간 초과를 만들지 않는다. 오래 기어가는 일은 바닥 속도로 막아 정지 → 정체 알람으로 드러낸다(조용히 느려지지 않음) |
| P7 무선 | 메시지는 바뀔 때만 · 올림은 1 초에 한 번까지 · 유실은 상태 프레임의 메아리로 다시 보냄(RELEASE 와 같은 꼴) · 끊기면 로봇은 마지막 상한을 쥔다 |
| P10 VDA5050 3.0 | 2.x 경로 없음. 3.0 매핑 = 새로 내주는 엣지의 `maximumSpeed`(§4.4) |
| P6 한 시계 | 관제 쪽 판정 · 빈도 제한은 `self.clock.sim_time_ms()`(시뮬 시계) |
| P8 로봇 RT 경로 | 상한은 Release 와 같은 길(`RobotOrder` → `ControlCommand` → 제어 스레드)로 들어가 새 잠금 · 할당이 없다 |

## 3. 관제 쪽 계산 (메인)

### 3.1 쓰는 값 — 모두 이미 있다

| 값 | 자리 |
|---|---|
| 로봇마다 몸체 · 내준 base · 그림자 자리(`RobotPlaces`) | `place_robots` `fleet_core.rs:14736` → `self.robot_places` |
| 보고 속도 · 감속 · 가속 · 최고(`DriveNow`) | `drive_shadow.rs:369` · `DriveNow::of` |
| 정지 거리(`reach_m` · `stopping_way`) | `drive_shadow.rs:304` · `fleet_core.rs:3513` · 지연 `RELEASE_LATENCY_MS` = 2 틱 + 200 ms(`fleet_core.rs:3768`) |
| base 길(현재 자리 → release 끝) | `shadow(graph, route, (next, until), at_m, f64::INFINITY)`(`drive_shadow.rs:317` · T1c §3.3 과 같은 호출 · 새 함수 없음) |
| 막힘과 holder · 종류(`WaitKind { Node, Lane, Shadow(link) }`) | `grow_release` · `hold_shadowed` 가 이번 틱에 적은 `node_waits` |
| 링크 × 링크 간섭 구간(`LinkSpans`) | `world.shadow.spans()` — 엇갈림에서 「holder 가 비울 자리」 |
| 링크 속도 | `link_speeds`(`fleet_core.rs:543` · 이름 없는 링크 = `UNLIMITED_LINK_SPEED_MPS` 2.0) |
| 계약 판 구분 | `drives_by_release`(`fleet_core.rs:3471`) 와 같은 꼴로 `SPEED_CAP_CONTRACT`(7) |

### 3.2 계산 (틱마다 · `pause_shadowed` 뒤)

```mermaid
flowchart TD
  A[release 로 달리는 계약 7 로봇 r] --> B{이번 틱 node_waits 에 r 이 있나}
  B -- 없음 --> L[상한 풀기 후보]
  B -- 있음 --> C[holder 마다 t_pass 계산]
  C --> D{어느 holder 든 t_pass = 무한}
  D -- 예 --> L
  D -- 아니오 --> E[t_free = 가장 늦은 t_pass + 지연]
  E --> F[v_need = base 길이 / t_free]
  F --> G{v_need >= 0.9 x 지금 최고}
  G -- 예 --> L
  G -- 아니오 --> H[상한 = max 바닥, v_need]
  H --> S[빈도 · 폭 규칙 지나면 보냄]
  L --> T[2 s 연속 필요 없으면 풀기를 보냄]
```

- **t_pass(h)** = holder h 가 막은 자리를 비우는 데 걸릴 시간. 「막은 자리」:
  - `Node` · `Lane` 대기 → 대기 노드 N(`NodeWait.node`). t_pass = h 의 지금 자리에서 **h 의 경로를 따라 N 다음 경로 노드**까지 ÷ h 의 보고 속도. 〔#528 S1 정정〕 처음 식(N 까지 + 몸체 뒤 길이)은 실제 점유 규칙과 어긋났다 — `node_holds` 는 로봇이 떠난 노드를 다음 노드에 닿을 때까지 쥐므로, 따라감에서 막는 노드는 늘 holder 가 이미 떠난 노드이고 처음 식은 거리가 음수가 되어 상한이 거의 서지 않았다. holder 가 N 을 넘겨받을 지점이 자기 release 끝을 넘으면 언제 풀릴지 모르므로 상한을 걸지 않는다.
  - `Shadow(link)` 대기 → r 이 요청한 링크와 간섭하는 h 링크 구간의 끝(`LinkSpans` 짝의 `there_m.1`). t_pass = (h 자리 → 그 구간 끝 + 몸체 뒤 길이) ÷ h 속도.
  - **무한으로 보는 경우**(상한을 걸지 않음 = 지금 거동 · r 은 base 끝에 선다): h 가 침묵 · h 속도 < 0.05 m/s(정체 알람의 선 로봇과 같은 문턱) · N 이 h 의 남은 경로에 없음(곁에 서서 쥔 로봇) · 구역 대기(첫 판 범위 밖 · §7 S6).
- **v_need** = base 길이 ÷ t_free. 로봇은 base 끝에 닿기 전에 스스로 감속하므로, release 가 t_free 무렵 늘면 r 은 서지 않고 이어 달린다.
- **바닥 속도**(초기값 0.2 m/s · S5 에서 조정): v_need 가 바닥보다 작으면 바닥으로 기어가 base 끝에 선다. 기어가는 시간은 base 길이 ÷ 바닥으로 묶인다(base ≈ 정지 거리라 수 초 – 십수 초). 그 뒤는 지금과 같은 교통 대기라 정체 알람 시계가 돈다 — 상한이 정체 알람을 무한정 미루지 못한다(정체 감시는 2 cm 움직임에 다시 시작한다 · `STALL_MOVE_M` `fleet_core.rs:4030`).
- **풀기**: 대기가 사라지거나 v_need ≥ 0.9 × 지금 최고면 풀기 후보 · **2 s 연속**이면 「상한 없음」을 보낸다. release 가 늘자마자 같은 holder 에 다시 막히는 연속 따라감에서 틱마다 걸고 푸는 떨림을 막는다(T1c §3.4 의 멈춤 · 풀림 이력과 같은 생각).
- **보냄 규칙**: 내림 = 바로 · 올림 = 로봇마다 1 초에 한 번까지(`HOLD_RESEND_EVERY_MS` 1 s 선례 `fleet_core.rs:3747`) · 지난번과 차이 < max(0.1 m/s, 10 %) 이면 안 보냄.
- **경우별**:

| 장면 | 막은 자리 | 결과 |
|---|---|---|
| 따라감(같은 길 앞 로봇) | 앞 로봇이 쥔 다음 노드 | 뒤 로봇이 앞 로봇 속도에 가까워짐 — ADR-103 D4 「뒤 로봇 상한을 낮춤」 |
| 노드 교차 · 방향 잠금 통로 | 교차 노드 · 통로 입구 | 진 쪽(창이 막힌 쪽)만 감속 |
| 링크 엇갈림(T1c 그림자 대기) | 간섭 구간 끝 | 진 쪽만 감속 — D4 「한쪽 감속」. **첫 판은 이미 막힌 쪽**이 진 쪽(누가 먼저 base 를 받았나 = `take_turns` 순서). D5 순서로 미리 정하는 예측 지정은 측정 뒤(§7 S6) |
| 마주 봄 | — | **바꾸지 않음** — 자원 규칙(D8)이 막았어야 할 상황 · 지금처럼 그림자 일시정지 + `traffic_shadow_head_on` Warning(`fleet_core.rs:4022`) |

- 상한을 받은 로봇은 `drive_limits` 의 속도 축에 상한을 보고한다(§4.2). 그림자 길이(`DriveNow::reach_m`)는 **잠시 묶인 최고 속도(관제 상한 · 경고 필드)를 근거로 줄이지 않는다** — 관제가 그 틱에 상한을 풀 수 있고 지연 안에 로봇이 다시 가속한다(#531 · 리뷰 2026-12-05 001 R4). 길이는 보고 속도 + 가속도 × 지연으로 잰다.
- release 창 길이 계산(`stopping_way` · 링크 속도)은 **바꾸지 않는다** — 상한이 사라져도 창이 맞도록 보수적인 쪽을 둔다.

### 3.3 틱 예산

- 실측(판 끝 틱 보고): 300b `core.traffic.shadow` p50 0.93 · p99 1.47 ms · `core.traffic.shadow_pause` p50 1.66 · p99 2.30 ms(`storages/bench/fleet-ticks-300b-end.json`) · 200ad 0.54 / 0.83 · 1.02 / 1.41 ms · 100e 0.29 / 0.43 · 0.32 / 0.43 ms. 300f 의 p99 3.46 + 6.66 ms(`fleet-ticks-300f-end.json`)는 **debug 빌드 관제**의 값이라 예산과 견주지 않는다(아래).
- T8 단계 = 새 `Phase::SpeedCap`(`core.traffic.speed_cap`) · **예산 = 300 대 p99 ≤ 1 ms**. 새 기하 · 새 전체 훑기 없음 — `robot_places` · `node_waits` · `LinkSpans` 조회와 holder 의 경로 앞 몇 링크 길이 합만. 대기 중인 로봇만 계산한다.
- T1c 예산 「`core.shadow` ≤ 5 ms(300 대)」(MS-015 19행)는 그림자 두 단계의 합으로 보고 S5 에서 T8 단계와 함께 잰다. 300f 의 초과(S0 에서 확인 · #531): 300f(11/12 17:49)는 관제를 release 로 띄우는 선택(`-ReleaseFleet` `b1d6456b` · 같은 날 20:46)이 생기기 전의 판이다. 같은 지도 · 200 대의 debug 200a ↔ release 200b(고리 고침 `630d5703` 도 다름)에서 그림자 두 단계 p99 는 2.05 + 2.94 → 0.80 + 1.22 ms 였고, release 300 대 판의 p99 합은 300a 2.75 · 300b 3.77 · 300c 3.77 ms 로 5 ms 안이다. S5 의 예산 판정은 release 판으로만 한다.

## 4. 계약 — 어디에 싣나

### 4.1 후보와 고른 것

| 후보 | 판정 |
|---|---|
| ① RELEASE 에 상한 칸을 더함 | 기각 — 로봇은 「지금 쥔 것보다 멀지 않은 release」를 버린다(`fleet_link.rs:1504`). 상한만 바뀌는 메시지가 버려지거나, 그 규칙을 바꿔야 한다 |
| ② 새로 내주는 엣지마다 최고 속도(D4 원안의 수단) | conduit 에서 불가 · 효과 없음 — RELEASE 는 노드 번호만 싣고, 막힌 뒤 감속해야 할 곳은 **이미 내준 base** 다(D2 「이미 내준 것은 바꾸지 않는다」 61행). VDA5050 에서만 쓴다(§4.4) |
| ③ 디스패치 칸 | 기각 — 상한은 주행 중 바뀐다 |
| **④ 새 인터럽트 `SPEED_CAP` + 상태 프레임 메아리** | **고름** — RELEASE 와 같은 꼴(작업 · 시도 · 개정 번호 · 관제는 답을 기다리지 않고 상태 프레임을 읽어 다시 보냄 · `resend_releases` `fleet_core.rs:15779` · 재시작 회복 `recover_releases` 15830) |

### 4.2 conduit 칸 (초안 · 계약 7)

```proto
// InterruptKind
  // Hold the robot's speed at most `speed_cap_mmps` while it drives `task_id`'s
  // route, or lift the cap where it is absent (ADR-103 D4). A flow cap, not a
  // stop: the robot keeps its task and run state, and its release still ends
  // where it stands. Sent to a robot that announces contract 7 or later.
  SPEED_CAP = 6;

// InterruptRequest
  // SPEED_CAP only: mm/s. 0 = stand on the path; absent = no cap.
  optional uint32 speed_cap_mmps = 7;
  // SPEED_CAP uses task_id, attempt and revision as RELEASE does, numbered
  // apart from RELEASE's: from 1 within the try, only ever growing.

// RobotState
  // The cap the robot holds for its executing task, absent when it holds none
  // or does not say.
  SpeedCapHeld speed_cap = 34;

message SpeedCapHeld {
  uint32 revision = 1;
  optional uint32 speed_mmps = 2;  // absent = the fleet lifted it
}

// LimitSourceKind
  LIMIT_SOURCE_KIND_FLEET_TRAFFIC = 11;  // the fleet's flow cap
```

- **단위 = mm/s 정수**: 포트 `Interrupt` 가 `Eq` 를 파생하므로(`ports/probe-fleet-interface/src/types.rs:610`) 실수 칸을 들일 수 없고, NaN · 음수가 계약에 들어올 길이 없다. 선례 = `AnnouncedLimits.speed_mmps`(`conduit.proto:608`).
- **0 과 없음**: `optional` 로 가른다. 0 = 경로 위에서 정상 감속으로 선다 · 없음 = 상한 없음.
- **0 과 Pause 의 차이**: Pause 는 운영 상태(상태 프레임 `paused` · Resume 이 있어야 풂 · 개정 번호 없음 · `conduit.proto:855 – 858`)이고, 상한 0 은 흐름 값(런 상태 그대로 · 더 새 상한이 오면 저절로 풂 · 개정 번호로 순서가 뒤집히지 않음)이다. 멈추는 동작은 같다(정상 감속). **첫 판에서는 그림자 일시정지(T1c S4)를 상한 0 으로 바꾸지 않는다** — 칸은 0 을 받게 두고, 바꿀지는 S5 측정 뒤 판단해 보고한다(교통 수단의 AI 판단 범위).
- **순번 · 신선도**: 작업 + 시도 + 개정 번호로 묶는다. 다른 작업 · 시도의 상한은 로봇이 거절하고, 개정이 낮거나 같으면 말없이 버린다(RELEASE 규칙 `fleet_link.rs:1491 – 1522` 그대로). 새 작업은 상한 없이 시작한다. 관제가 다시 시작하거나 다른 호스트로 넘어가면 메아리(`speed_cap.revision`)에서 번호를 이어 간다(`recover_releases` 와 같은 꼴 · P5).
- **계약 판**: `SPEED_CAP_CONTRACT = 7` · `ACCEPTED_CONTRACTS` 를 `2..=7` 로(지금 `2..=LINK_CONTRACT`(6) · `handover.rs:41 · 46`). 6 이하 로봇에게는 보내지 않는다 — 지금과 같다. 옛 로봇은 모르는 종류를 거절한다(`conduit.proto:846 – 848`).
- 포트: `Interrupt::SpeedCap { task_id, attempt, revision, speed_cap_mmps: Option<u32> }`.

```mermaid
sequenceDiagram
  participant F as 관제
  participant R as 로봇(계약 7)
  F->>R: SPEED_CAP(task, try, rev 3, 600 mm/s)
  Note over R: 자기 한계와 최솟값 · S자 감속
  R-->>F: RobotState.speed_cap = rev 3, 600
  F->>R: SPEED_CAP(rev 4, 없음) [유실]
  R-->>F: RobotState.speed_cap = rev 3, 600
  Note over F: 메아리가 1 s 넘게 낮음
  F->>R: SPEED_CAP(rev 4, 없음) 다시
  R-->>F: RobotState.speed_cap = rev 4, 없음
```

### 4.3 로봇 쪽 (Pulse)

- **받기**: `fleet_link.rs` 에 `take_speed_cap`(`take_release` 꼴) → `RobotOrder::SpeedCap` → `ControlCommand::SpeedCap`(`mqtt.rs:880 – 891` · `control_thread.rs:1198` 의 ReleasePath 와 같은 길) → 런타임이 쥔다.
- **따르기**: 주행 계층에 들어가는 envelope 의 최고 속도와 **최솟값**으로 합친다 — 지금 `brief_follower` 가 `follower.set_speed_cap(envelope.max_speed)`(`runtime.rs:1507` · `path_follower.rs:1120`)로 모든 구간과 앞보기에 걸고, 구간 상한(링크 속도)과는 `top_speed` 에서 최솟값이 된다(`path_follower.rs:1704 – 1708`). 낮아진 목표는 shaper 가 저크 한도로 감속한다(`shape_through_bands` `runtime.rs:1658` · 「A target lowered this tick is eased onto over the tick and the ramp down」) → **S자 가감속은 기존 shaper 가 맡고 새 램프를 짓지 않는다.**
- **보고**: `speed_cap` 메아리(받은 대로 · 묶였든 아니든) · 상한이 속도 축을 묶으면 `drive_limits.speed_mps.source = FLEET_TRAFFIC`.
- **규약이 정하지 않은 동작 — 안전한 쪽으로 정함**:

| 상황 | 로봇 동작 | 왜 |
|---|---|---|
| 무선 끊김 | **마지막 상한을 쥔다**(스스로 풀지 않음) · 지금처럼 base 끝까지만 가고 `FLEET_LINK_LOST`(Caution · 감속 · `alarm.rs:618`) | 풀림은 관제의 말로만. base 가 이미 멈출 자리를 정한다 |
| 상한이 낡음(오래 새 말 없음) | 만료 없음 — 쥔 채 | 상한은 늦추기만 한다. 만료로 풀면 관제가 모르는 사이 빨라진다 |
| 자기가 안정적으로 낼 수 없는 낮은 상한(최저 제어 속도 아래) | 0 으로 읽고 선다 — 문턱 = 모델 프로필의 `min_linear_speed`(모션 계층이 그 아래 명령을 0 으로 붙이는 값 · 차동 0.05 m/s 등) | 「못 지키면 선다」 |
| 다른 작업 · 시도 · 낮은 개정 | 거절 · 버림 · 앞 상한 유지 | RELEASE 와 같음 |
| Pause 중에 상한이 옴 | 쥐어 두고 Resume 뒤 적용 | 둘은 따로 · 최솟값 |
| 작업이 끝남 · 취소 · 재부팅 | 상한 버림 | 작업 범위 칸 |
| 상한 0 으로 오래 선 뒤 풀림 | 로봇의 출발 경고 규칙을 그대로 따른다(`start_warning` `runtime.rs:1900 · 1983`) | 사람 안전 규칙은 로봇 것 — **S2 확인(#529)**: 고치기 전에는 세어지지 않았다. 출발 경고는 「달리려 하지 않는」 틱에만 정지 단계로 돌아가서, 주행 중에 선 로봇(상한 0 · release 끝 대기 — 뒤의 것은 원래 있던 결함)은 오래 선 뒤에도 경고 없이 떠났다. 움직이기 시작하는 틱에서 앞선 정지 길이로 판정하도록 고침(`StartWarning::sets_off`). **리뷰 REQ-165 R1(#529)**: 경고 중 상한 0 · release 끝으로 다시 서면 경고를 버리고(`held_back`) 정지 시간을 이어 세어, 실제로 움직이는 틱에서 다시 경고한다 — 경고가 끝날 때 정지 시간을 지우지 않고 움직이려는 첫 틱에서 지운다 |
| 상한 0 에서 회전 · 브레이크 | 서 있는 로봇은 상한 0 에서 아무 동작도 시작하지 않는다(제자리 회전 포함 · `follower_command`) · 이미 도는 회전은 마친다(취소 때 ADR-106 과 같은 이유: 대각선으로 서지 않게) · 지령이 0 이고 서 있으면 브레이크 해제를 거둔다 | **리뷰 REQ-165 R3(#529)** · ADR-079 D22 「서 있으면 체결」. release 끝 대기도 같은 경우라 함께 체결한다 |

- robot-sim 은 로봇 서버를 그대로 쓰므로(`servers/robot-sim/Cargo.toml:26`) 한 번 고치면 둘 다 따른다.

### 4.4 VDA5050

- 매핑 = **새로 내주는 엣지의 `maximumSpeed` 를 상한으로 낮춤**(ADR-103 D4 원안 수단 · 칸 = `types.rs:100` · 3.0 이름). 이미 내준 base 는 바꾸지 못한다(D2) → 막힌 뒤의 감속은 conduit 만큼 듣지 않는다.
- 지금 VDA5050 매퍼는 경로를 싣지 않고 엣지 하나 · `maximum_speed: None` · 모두 released 다(`mapper.rs:72 – 87` · T1a 남은 몫). → **VDA5050 상한은 T1a 매퍼(order update) 뒤에야 성립**한다. 그 전에는 VDA5050 로봇에게 상한을 보내지 않는다(계약 판 알림이 없어 `drives_by_release` 와 같이 걸러짐).
- **주의**: `interrupt_to_instant_actions` 의 와일드카드가 모르는 인터럽트를 `startPause` 로 바꾼다(`mapper.rs:141 – 144`). `Interrupt::SpeedCap` 이 여기 닿으면 상한마다 로봇이 서고 관제는 달리는 줄 안다(무언정지 · T1a 설계 55행이 Release 에 대해 적은 것과 같은 위험). → S3 에서 매퍼에 **명시 갈래(보내지 않고 거절 응답)** 를 둔다.
- 로봇별 실시간 속도 상한을 뜻하는 VDA5050 3.0 표준 instantAction 이 있는지 = **미확인**(저장소 표 `interface_contract.md:682 – 694` 에는 없음 · 원문 대조 필요). 3.0 구역 종류의 `SPEED_LIMIT`(TASK-228 23행)은 지도 쪽 정적 구역이라 로봇별 실시간 상한이 아니다.

## 5. 알람 · 관측

| 상황 | 처리 |
|---|---|
| 상한 때문에 base 끝에 선 로봇 · 오래 섬 | **새 알람 없음** — 지금과 같은 교통 대기라 `robot_drive_stalled`(문턱 기본 30 s · `drive_stall_config.rs:13`)가 holders 를 이름으로 싣고 선다. 바닥 속도 규칙(§3.2)이 기어가기로 알람을 미루는 시간을 묶는다 |
| 상한을 따르지 않음 — 메아리가 3 s 넘게 낮거나, 메아리는 맞는데 보고 속도가 상한 + 0.1 m/s 를 감속 시간 뒤에도 1 s 넘게 넘음 | Warning `traffic_speed_cap_unheeded`(세 언어 = S4) · **Pause 없음**(base 가 묶음 · P17) · 그 연결 동안 그 로봇을 상한 없는 로봇으로 다룸(쥔 상한은 바로 풂) · 다시 붙으면 내림 · 「답 없음」 쪽은 로봇이 최신 상한을 쥐었다고 말해도 내림(속도 불이행은 메아리가 맞는 채로 서므로 다시 붙을 때만) · 감속 시간 = 로봇이 알린 감속도, 없으면 0.3 m/s² · 저크를 알리면 S자 감속 시간(`slowing_ms`) · 새 상태 보고에서만 판정하고 보고 사이가 3 s 이상이면 다시 센다(#531 · `speed_cap.rs`) |
| 바닥 속도로 오래 기어감 | 따로 없음 — 기어가는 시간 자체가 base 길이로 묶인다. 판 지표 「상한 아래 움직인 시간 몫」으로 본다 |
| 그림자 마주 봄 | 그대로 `traffic_shadow_head_on` |

- **콘솔(Lux)**: 로봇 상세의 주행 한계에 출처 「관제 교통 상한」(지금 출처 표시 = `client/src/features/fleet/driveLimitsLive.ts` · 낱말 예 `slowing_held` 「감속에 묶임」 `client/src/locales/ko/solution.json:1036`) · 지도에서 상한을 받은 로봇 표시(모양 = Lux) · 정책 화면 칸 `traffic.speed_cap`(지금 정책 양식 = `client/src/features/solution/policyForm.ts`) · 새 알람 문구. 생성물(`generated*.ts`)은 메인.
- **관제 관측**: 틱 보고 `core.traffic.speed_cap` · 로봇 상태에 지금 상한(관제가 보낸 값 · 로봇 메아리) · 판 도구 지표(§6).

## 6. 측정 — 「정지 · 재출발이 줄고 처리량이 는다」

| 단계 | 판 | 무엇을 보나 |
|---|---|---|
| 결정 시험 | 결정론 시험 + 시험대(TASK-237) | 따라감 · 노드 교차 · 엇갈림 장면에서 상한이 서고 풀림 · 계약 6 로봇에 안 보냄 · 마주 봄은 그대로 · 떨림 없음. **지금 시험대는 한 틱에 링크 절반씩 움직여 속도 · 감속이 없다**(`TASK-237.md` §2) → 「같은 주행의 정지 수」를 시험대에서 보려면 S1b 의 속도 모드가 필요 |
| 짝 판 | TASK-220 기준선과 같은 매니페스트로 **정책 켬 · 끔 두 판씩** — 50 대(050c 조건) → 100 대(100e) · 200(200ad) · 300(300b)은 정보 | 아래 지표 |

- **지표**
  - **M1 정지 · 재출발** = 일하는 로봇이 경로를 쥔 동안 「선 → 움직임」 전이 수 ÷ 로봇 · 시간(선 = |v| ≤ 0.05 m/s · 작업 자리 · 도킹 제외). 지금 이 지표를 세는 도구는 없다 → S0 에서 `deploy/drills/run_shares.py`(같은 프레임 원천 · 문턱 0.05)에 더한다. 기준선의 「전」 값은 남아 있는 덤프로 다시 잰다(`storages/bench/redis-050c.txt` · `redis-100e.txt` · `redis-200ad.txt` · `redis-300b.txt` — 덤프가 판 전체를 덮는지 = 미확인 · `run_shares` 는 판 끝 600 s).
  - **M2 처리량** — **주의**: 50 대 판은 주문 도착 속도에 묶여 처리량이 곧 도착 속도다(050a 기록 「도착 속도에 묶임」 · `TASK-220.md` 판 기록표). 그런 판에서는 처리량이 늘 수 없다 → 처리량은 **포화 판**(도착 > 용량 · 300b ⑦ 「포화」 선례)에서 보고, 현장 부하 판에서는 주문 리드타임(도착 → 완료 p50 · p90)과 작업 / 시간을 본다. 판 사이 흔들림 ≈ 1 %(`TASK-220.md` 7행) → 효과가 그보다 커야 하고, 판을 둘씩 돌린다.
  - **안전 축(악화 없음이 조건)**: 충돌 0 · 보호 정지 수(기준선 이하) · 1 m 안 근접 · 무언정지 0(TASK-220 ④) · 그림자 일시정지 수 · `traffic_shadow` 대기 몫.
  - **정보**: 상한 아래 움직인 시간 몫(`run_shares` 새 칸) · 상한 메시지 수 / 로봇 · 분 · `core.traffic.speed_cap` p50 · p99.
- 시간 예상(참고): 50 대 판 1 시간 × 4(켬 · 끔 × 2) ≈ 판 4 시간 + 준비 — 시각은 띄울 때 지난 실측으로 적는다.

## 7. 조각

| 조각 | 몫 | 내용 | 끝났다고 말할 조건 |
|---|---|---|---|
| S0 | 메인 | Master 승인 → ADR-103 개정(D4 흐름 상한 · 계약 7 · 첫 판 범위) · conduit 칸 · 포트 변이 확정(§4.2) · `run_shares` 에 M1 · 상한 시간 몫 · 기준선 넷의 M1 「전」 값 · 300f 그림자 단계 초과 원인 확인 | ADR 개정 승인 · 기준선 M1 표 · 계약 diff 를 Pulse 와 맞춤 |
| S1 | 메인 | `cap_speeds`(§3.2) · `Phase::SpeedCap` · 보냄 · 메아리 재전송 · 재시작 회복 · 정책 칸 `traffic.speed_cap`(`ports/probe-fleet-interface/src/policy.rs` · 기본 = 꺼짐, S5 뒤 정함) · 결정론 시험 | 시험: 따라감 · 노드 교차 · 엇갈림에서 상한이 섬 · holder 가 서면 상한 없음 · 2 s 이력 · 올림 1 s · 계약 6 로봇 · 침묵 로봇 · 재시작 회복 · 마주 봄 그대로 · 정책 끔 = 지금과 같은 release |
| S1b | 메인 | 시험대 속도 모드(가속 · 감속 · 상한을 따르는 1 차 모델) | 따라감 장면에서 정책 끔 대비 정지 · 재출발 수가 준다(결정론) |
| S2 | **Pulse** | §4.3 — 받기 · envelope 최솟값 · 메아리 · `FLEET_TRAFFIC` 출처 · 계약 7 알림 · 끊김 · 낡음 · 0 · 출발 경고 | 로봇 시험: 상한 내림 → 저크 한도 감속 · 0 → 경로 위 정지(작업 · 런 상태 유지) · 풀림 → 가속 · 낡은 개정 · 다른 시도 버림 · 끊김 중 유지 · Pause 와 겹침 · 출발 경고 |
| S3 | 메인 | 메인 · Pulse 같은 merge 순서(T1a 계약 4 선례) · `ACCEPTED_CONTRACTS` 넓힘 · `traffic_speed_cap_unheeded` · VDA5050 매퍼 명시 갈래 · 실제 스택 작은 드릴(따라감 2 – 3 대) | 실제 스택에서 뒤 로봇이 서지 않고 따라간다 · 상한 무시 흉내에 알람 |
| S4 | **Lux** | §5 콘솔 — 주행 한계 출처 · 지도 표시 · 정책 칸 · 알람 문구 | 사진첩 |
| S5 | 메인 | §6 짝 판 50 → 100 대 · 정보 판 200 · 300 대 | **M1 감소 · M2(포화 판) 증가 · 안전 축 악화 없음 · `core.traffic.speed_cap` p99 ≤ 1 ms(300)** → 정책 기본값 결정 · 그림자 일시정지를 상한 0 으로 바꿀지 판단(보고) |
| S6 | 메인 | 측정 뒤 넓힘 후보 — 엇갈림 예측 지정(D5 순서로 진 쪽을 미리 감속 · 이긴 쪽에 간섭 링크를 먼저) · 구역 대기의 t_free · MS-015 61행 「구역을 세울 교차 지점을 줄이는 판정 기준」의 입력 | 착수 때 범위를 다시 적음 |

Pulse 지시 · Lux 지시는 메인이 `project_state.md` 📨 · 🖌 칸에 적고 `seat.py send` 로 알린다(S0 승인 뒤).

**S0 의 남은 몫(#531 대조)** — 계약 · `run_shares` 의 M1 과 상한 아래 움직인 시간 몫 · 기준선 M1 「전」 값(§7.2)은 섰다. 300f 그림자 단계 초과 = debug 빌드의 값(§3.3). S0 은 남은 몫이 없다.

### 7.1 S1b 결과 (#531)

시험대 속도 모드 = `servers/fleet/src/fleet_core/traffic_bench/speed.rs` — 가속 · 감속 0.5 m/s² · release 끝에 서도록 제동 · 자기 최고와 상한의 최솟값 · 상한 메아리 · 관제 시계 200 ms/틱. 저크 · 링크 속도 · 무선 지연은 없다. 재출발 = 경로를 가진 채 섰다가(|v| ≤ 0.05) 다시 움직인 횟수. 두 장면 모두 두 판정 순서의 값이 같다. 1 틱 = 0.2 s.

| 장면(뒤 · 막힌 로봇) | 정책 끔: 재출발 · 도착 틱 | 켬: 재출발 · 도착 틱 · 상한 메시지 | 변이: 풀기 이력 0 | 변이: 지연 여유 0 |
|---|---|---|---|---|
| 따라감(앞 0.4 m/s · 뒤 1.0 · 일방 선 11 링크) | 10 · 529 | **0** · 533 · 9 | 0 · 527 · 9 | 5 · 531 · 26 |
| 노드 교차(교차 로봇 0.3 m/s) | 1 · 182 | **0** · 188 · 3 | 0 · 180 · 3 | 1 · 187 · 3 |

- 정지 · 재출발은 사라진다(장면 합격). 앞 로봇의 도착은 같다.
- **켠 쪽이 0.8 – 1.2 s 늦게 닿는 몫은 모두 풀기 이력(`CAP_LIFT_AFTER_MS` 2 s)** 이다 — 길이 빈 뒤에도 2 초를 상한 속도로 간다. 이 시험대에는 속도 흔들림 · 지연이 없어 이력이 막는 떨림이 나타나지 않으므로 상수는 바꾸지 않았다. **S5 의 변수** = 2 s 대 0.5 – 1 s(실판의 상한 메시지 수와 함께).
- 지연 여유(`RELEASE_LATENCY_MS`)를 빼면 상한 로봇이 release 가 늘기 직전에 닿아 다시 선다 → 필요한 항.

### 7.2 기준선 M1 「전」 값 (#531)

`python deploy/drills/run_shares.py <덤프> <overlay.json>` · 네 덤프는 모두 **판 끝 600 s** 만 담는다. 단위 = 회 / 로봇 · 시간(경로를 가진 일하는 시간). 재출발마다 그 정지에서 보인 것으로 가른다: 관제 일시정지 → 제자리 회전(방향이 0.35 rad 넘게 바뀜) → 둘 다 아님.

| 판(대수) | 전체 | 둘 다 아님 · 선 시간 p50 | 제자리 회전 · p50 | 일시정지 |
|---|---|---|---|---|
| 050c (50) | 138.7 | 62.0 · 4.6 s | 76.7 · 3.6 s | 0 |
| 100e (100) | 104.0 | 50.7 · 4.8 s | 53.2 · 3.6 s | 0 |
| 200ad (200) | 121.3 | 65.2 · 6.0 s | 56.1 · 3.6 s | 0 |
| 300b (300) | 119.2 | 66.5 · 5.4 s | 52.7 · 3.6 s | 0 |

- 재출발의 40 – 55 % 는 제자리 회전이다. 상한이 줄일 수 있는 몫은 「둘 다 아님」 칸 안에 있고, 그 칸에는 교통 대기 말고 도킹 · 이재 단계의 정지와 보호 정지도 들어 있어 **상한의 상한값**이다.
- S5 의 판정은 「둘 다 아님」 칸과 전체를 함께 본다.

### 7.3 S3 실제 스택 드릴 결과 (Pulse #529 · 병합 #531)

`deploy/drills/speed_cap_drill.py` · world `5c4a599b` · dev-amr 두 대(감속 0.6 m/s² · 저크 한계를 알리지 않음). 장면 = 앞 로봇이 W1 로 들어가는 동안 뒤 로봇이 차선 출구 C1A 에서 기다림. 판 빌드는 관제의 새 보고 판정(`a7ca1e84`) 앞이다.

| 판 | 뒤 로봇의 C1A 대기 | 메아리한 상한 | 알람 | 판정 |
|---|---|---|---|---|
| 상한 off | 33.8 s | 없음 | `robot_drive_stalled` 1 | PASS |
| 상한 on 1 · 2 | 22.2 · 23.2 s | 0.2 – 0.74 m/s(450 프레임 중 308 · 309) | 없음 | PASS |
| 불이행 주입 `echoed` | 33.4 s | 관제가 상한을 멈춤 | 불이행 `over_speed`(cap 0.70 · speed 1.00) · stall 1 | PASS |
| 불이행 주입 `silent` | 34.6 s | 없음 | 불이행(말하지 않음) · 원인을 고친 지 2 s 뒤 내려감 · stall 1 | PASS |

- 두 주문의 전체 시간은 모든 판이 102 s 로 같다. off · on 1 · echoed 의 대기 시간은 측정 창 보정 전 값이라 약 1 s 짧다.
- 정상 로봇의 불이행 알람은 on 두 판에서 0 번이다. 저크를 알리지 않는 모델이라 저크 감속의 판정은 실제 스택에서 보지 못했다(시험으로만).
- **실제 따라감은 이 시드에서 서지 않는다** — 곡선 시드의 링크가 모두 양방향이라 링크 안의 로봇이 링크를 양쪽으로 쥔다. 상한은 대기를 줄이지만 서는 것은 남는다. 같은 링크를 따라가는 장면은 §7.1 의 결정론 시험과 S5 의 리허설 현장(일방 선)이 본다.
- 상한 0 으로 오래 선 로봇은 실제 스택에서 나오지 않는다(관제 바닥 0.2 m/s). 상한 0 의 출발 경고 · 브레이크 · 회전 규칙(§4.3)은 로봇 시험으로만 확인했다.
- 불이행 `echoed` 의 알람은 원인을 고쳐도 로봇이 다시 신고할 때까지 선다(설계대로) — 드릴은 알람이 이미 서 있으면 스택 재기동을 요구한다.

## 8. Master 에게 물을 것 (하나)

**Q1. 흐름 상한의 알고리즘 방향을 이대로 승인하나** — 「창이 막힌 로봇은 막은 로봇이 자리를 비울 예상 시각에 base 끝에 닿게 속도를 낮춘다」(따라감 · 교차 · 엇갈림 공통) · 엇갈림의 진 쪽은 첫 판에서 「이미 막힌 쪽」 · D5 순서의 예측 지정은 측정 뒤 · 마주 봄은 지금처럼 일시정지 + 알람 · 수단은 새 인터럽트 `SPEED_CAP`(계약 7 · RELEASE 와 같은 번호 규칙).

- 답에 따라 갈리는 것: 승인이면 S0(ADR 개정 · 계약)부터 들어간다. 예측 지정을 첫 판에 넣으라면 S1 에 「이긴 쪽에 간섭 링크를 먼저 내주는」 release 판정 변경이 붙어 S1 이 커지고, 측정에서 두 효과를 가를 수 없다.
- **권고 = 이대로 승인.** 근거 ① 한 규칙이 세 장면을 다 덮어 사례별 장치를 짓지 않는다 ② 상한은 최솟값으로만 합쳐지고 base · 그림자 일시정지 · 스캐너를 건드리지 않아 틀려도 지금보다 위험하지 않다(P19) ③ 예측 지정은 release 판정을 바꾸는 일이라 따로 재야 효과를 안다(해 보고 고친다).

**묻지 않고 정해 보고할 것**(교통 · 주행 수단 = AI 판단 범위): 바닥 속도 · 이력 · 빈도 숫자(초기값 → S5 조정) · 끊김 때 상한 유지 · 상한을 따르지 않는 로봇에 Pause 를 걸지 않음 · 그림자 일시정지를 상한 0 으로 바꿀지(S5 뒤) · 정책 기본값(S5 뒤).

## 9. 미확인

- VDA5050 3.0 에 로봇별 실시간 속도 상한 instantAction 이 있는지(원문 대조 필요).
- ~~로봇이 상한 0 으로 선 시간을 출발 경고의 「긴 정지」로 세는지~~ → S2 에서 확인 · 고침(§4.3 표).
- ~~로봇 모델별 최저 제어 속도~~ → 프로필 `min_linear_speed`(S2 · §4.3 표).
- 메시지 부하: 300 대에서 상한을 받는 로봇 수 · 분당 메시지 수(첫 추정 = 대기 중인 로봇만 · 로봇마다 1 초에 한 번 이하) — S5 실측.
