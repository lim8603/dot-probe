# TASK-262 S4 ③ — 판 7 에 모양만 미리 넣을 계약 칸 셋 (설계 초안)

- 작성 = 설계 초안(Forge #580 · 2026-12-20 · 서브 에이전트 Fable 초안을 Forge 가 검수) · 결정 = [ADR-113](../adrs/ADR-113_One_Contract_Version_Before_Going_Public.md) · §4 의 Forge 결정 넷은 ADR-113 D3 · D4 · D5. **Sage REQ-209 반영(§6)이 §1 – §3 의 해당 줄보다 앞선다.**
- 범위 = 칸의 이름 · 타입 · 뜻 · 기본값 · 싣는 때 · 비었을 때 읽는 법. **동작은 각 Task 몫**(끝의 「Task 몫」).
- 전제 = 관제 · 로봇 · 대역 로봇이 모두 같은 판이다. 「옛 쪽이 모르면」 갈래는 없다. 남는 빈 칸은 「칸을 못 채우는 로봇(VDA5050 제3자)」 하나뿐이다.
- 이 문서의 기호: R2 · R4 · R5 · R6 = TASK-260 리뷰 005 의 남은 지적(TASK-261 §2) · S7 = TASK-260 의 조각 7(경로 없는 복원 주행의 지금 동작 · ADR-051 개정 6) · T7 = MS-015 의 조각 7(링크 진행률 · 거리 기준 해제).

## 0. 한눈에

| 칸 | 위로(로봇 → 관제 · `RobotStateUpdated`) | 아래로(관제 → 로봇) | 프레임당 늘어나는 양 |
|---|---|---|---|
| 1. 쥔 경로 (TASK-261) | `held_route: Option<HeldRouteReport>` — 매 프레임 해시 · 노드 목록은 물었을 때와 연결 직후에만 | `Interrupt::SayRoute` · `Interrupt::Release.route_hash` · 거절 사유 `ROUTE_DIFFERS` | 약 25 바이트(해시 16 글자 + 시도 번호) · 노드 목록은 한 번에 노드 수 × (ID 길이 + 2) |
| 2. 링크 위 위치 · 링크 중간 허가 (T7) | `route_offset_mm: Option<u32>` · `released_beyond_mm: u32` | `TaskSpec.released_beyond_mm` · `Interrupt::Release.released_beyond_mm` · 신고 `AnnouncedDrive.stops_on_links` | 약 4 – 7 바이트 |
| 3. 층 · 맵 (TASK-144) | `map_id: Option<String>` · `z: Option<f64>` | 없음(경로의 맵은 이미 `TaskSpec.layout.map`) | 맵 이름 길이 + 2 · z 는 실을 때 9 바이트 |

proto 칸 번호는 `conduit.proto` `RobotState` 의 35 부터 비어 있다(34 = `speed_cap` 까지 확인). 번호 배정은 판 접기 구현자 몫이다.

---

## 1. 로봇이 쥔 경로를 말한다 (TASK-261)

### 1.1 코드에서 확인한 지금 상태
- 로봇 보고에는 경로 안의 순번만 있다 — `route_next` · `released_until`(`ports/probe-fleet-interface/src/state.rs:367` · `:372`). 시도 번호(`attempt`)는 상태 프레임에 없다.
- 로봇은 받은 경로의 노드 ID 를 보관하지 않는다 — 노드 수만(`servers/robot/src/fleet_link.rs:329` `nodes: u32` · `:985`).
- **R5 의 자리** — `take_dispatch` 는 작업 ID 와 미션 ID 만 같으면 경로를 보지 않고 `Dispatch::Held`(수락)로 답한다(`servers/robot/src/fleet_link.rs:953`). 그래서 같은 ID 로 다시 짠 경로를 보내면 관제는 「받았다」로 읽고 로봇은 옛 경로를 달린다.
- 해제(`Interrupt::Release`)는 작업 ID · 시도 · 개정 번호 · 순번뿐이라(`types.rs:624`), 관제가 든 경로와 로봇이 쥔 경로가 달라도 로봇은 순번을 그대로 적용한다.

### 1.2 타입 스케치

```rust
// state.rs — RobotStateUpdated
/// The route the robot holds for its executing task. `None` on a robot that
/// does not say; `Some` with no `route` when it says it holds none.
#[serde(default, skip_serializing_if = "Option::is_none")]
pub held_route: Option<HeldRouteReport>,

/// Reported, so "not told" never reads as "none" (as `LayoutSlot` does).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct HeldRouteReport {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<HeldRoute>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldRoute {
    /// The try of the task the route came with (`TaskSpec::attempt`).
    pub attempt: u32,
    /// `route_hash` of the dispatch the robot took.
    pub hash: String,
    /// The whole route as taken, node ids in order. Empty = this frame carries
    /// the hash alone; a held route has at least one node, so empty never
    /// means an empty route.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub nodes: Vec<String>,
}

// handover.rs (RobotSettings::hash 옆 · sha2 는 이미 쓰고 있음)
/// First 16 hex digits of SHA-256 over: layout hash, `starts_on_link`,
/// `rejoin`, then each node id length-prefixed.
pub fn route_hash(spec: &TaskSpec) -> String;

/// The reason a robot refuses a dispatch of a task it holds whose route is
/// not the one it holds.
pub const ROUTE_DIFFERS: &str = "route_differs";

// types.rs — Interrupt
/// Asks the robot to carry `HeldRoute::nodes` in its next state frame.
SayRoute { task_id: Uuid, attempt: u32 },

Release {
    task_id: Uuid,
    attempt: u32,
    revision: u32,
    released_until: u32,
    /// `route_hash` of the route the index counts in. A robot holding another
    /// route drops the release.
    route_hash: String,
    // 칸 2 의 released_beyond_mm 도 여기에
},
```

proto 대응: `RobotState.held_route`(메시지 · 있음 = 말함) 안에 `optional HeldRoute route` · `InterruptKind` 에 `SAY_ROUTE` · `InterruptRequest.route_hash`.

### 1.3 뜻과 싣는 때

| 프레임의 값 | 뜻 |
|---|---|
| `held_route = None` | **로봇이 말하지 않는다**(VDA5050 제3자 · 이 칸을 못 채우는 로봇) |
| `Some { route: None }` | **말했는데 비었다** — 쥔 경로가 없다(쉬는 중 · 주행하지 않는 작업) |
| `Some { route: Some { hash, nodes: [] } }` | 경로를 쥐고 있고 해시는 이것이다 · 노드는 이 프레임에 없다 |
| `Some { route: Some { hash, nodes: [..] } }` | 위와 같고 받은 경로 전체를 싣는다 |

- **해시 · 시도 번호 = 경로를 쥔 동안 매 프레임.** 프레임 하나만 받아도 「관제가 든 경로와 같은가」가 판정된다.
- **노드 목록 = 세 경우에만** — ① 관제가 `SayRoute` 로 물은 직후의 프레임 하나 ② 브로커에 (다시) 붙은 직후 첫 프레임(`ConnAck` · 내장 브로커에서는 관제 재시작이 곧 재접속이다) ③ 디스패치를 받아 든 직후 첫 프레임. 모양은 어느 프레임에나 실을 수 있게 열어 두므로, 나중에 주기를 바꿔도 계약은 그대로다.
- 해시 범위에 `starts_on_link` · `rejoin` 을 넣는 이유 — 두 플래그가 「첫 노드가 출발점인가 목적지인가」를 바꾸므로 노드가 같아도 다른 경로다. 문(`doors`)은 경로와 배치에서 나오므로 넣지 않는다.

### 1.4 관제가 읽는 법

| 관제가 본 것 | 읽는 법 |
|---|---|
| 해시가 관제가 든 경로의 해시와 같다 | 받은 경로다 — 순번 · 허가를 그대로 읽는다 |
| 해시가 다르거나 관제에 경로가 없다 · 노드 없음 | `SayRoute` 를 보낸다(노드가 올 때까지 다시 · 해제의 재전송과 같은 방식). 그동안은 S7 의 넉넉한 점유 |
| 노드가 왔고 `route_hash` 로 다시 계산한 값이 `hash` 와 같다 | 그 노드로 경로와 허가를 되찾는다(추정 없음). 다르면 버리고 다시 묻는다 |
| 노드가 왔는데 관제 배치에 없는 노드가 있다 | 되찾지 않는다 · S7 동작 + 알람(배치 불일치) |
| `route: None` 인데 관제는 주행 작업으로 안다 | 로봇은 달리지 않는다 — 점유를 넓히지 않고 작업 대조(`robot_task_mismatch`)로 넘긴다 |
| `held_route = None`(말하지 않음) | 지금 동작(S7) 그대로 — 일시정지 → 선 뒤 취소 → 다시 보냄 · 넉넉한 점유 |

### 1.5 세 안에서 관제가 아는 것

| 상황 | A. 노드를 매 프레임 | B. 해시 매 프레임 + 노드는 물을 때 · 연결 직후 (고름) | C. 물을 때만(해시도 없음) |
|---|---|---|---|
| 프레임 유실 | 다음 프레임에 전부 | 해시는 다음 프레임 · 노드 프레임을 잃으면 다시 물음 | 다시 물음 |
| 관제 재시작 | 첫 프레임에 전부 | 내장 브로커 = 재접속 첫 프레임에 전부 · 외부 브로커 = 첫 프레임에 「모르는 해시」 → 물음 → 왕복 한 번 | 물어야 하는지조차 프레임으로는 모름 — 모든 주행 로봇에 물어야 함 |
| 링크 끊김 뒤 복귀 | 첫 프레임에 전부 | 첫 프레임에 전부(재접속) | 물어야 앎 |
| 같은 ID 재전송(R5) | 다음 프레임에서 다름을 앎 | 다음 프레임의 해시로 다름을 앎 + 로봇이 `ROUTE_DIFFERS` 로 거절 + 해시가 다른 해제는 로봇이 버림 | 모름(지금과 같음) |
| 대역폭 | 노드 100 개 × ID 12 바이트 ≈ 1.4 kB 가 매 프레임 · 300 대 | 평소 약 25 바이트 · 노드는 사건 때 한 번 | 평소 0 |

**B 를 고른 이유**
1. 평소에 관제가 필요한 것은 「같은 경로인가」 하나이고 해시면 충분하다. 노드가 필요한 때는 복원 · 불일치뿐이다 — 드문 일에 매 프레임 값을 치르지 않는다(원칙 「부하는 느려짐」 · 무선 우선).
2. C 는 「말하지 않음」과 「아직 안 물음」을 가를 수 없고 R5 를 못 잡는다.
3. B 의 빈틈(물음과 답 사이 한 왕복)은 새 동작이 필요 없다 — 「말하지 않는 로봇」용으로 어차피 남는 S7 동작이 그동안을 덮는다.
4. **해제에 해시를 싣는 것은 안전 몫이다.** 관제 쪽 판정만으로는 재전송과 해제가 다른 토픽으로 추월할 때 틈이 남는다. 로봇이 「내가 쥔 경로의 순번이 아니면 버림」을 하면 최종 방어선이 로봇에 선다(안전 최우선).

### 1.6 VDA5050 대응
- 닮은 것 = `state.nodeStates` · `edgeStates`(로봇이 아직 지나지 않은 노드 · 에지 목록을 매 상태에 싣는다 — A 안의 표준판) · `orderId` + `orderUpdateId`(어느 판의 주문을 쥐었는가 — 해시의 표준판).
- VDA5050 어댑터는 지금 `node_states` 를 읽지 않는다(어댑터 `types.rs:258` 의 `Vda5050State` 에 그 칸이 없음). 어댑터가 `nodeStates` 로 `HeldRoute.nodes` 를 채우는 것은 가능하지만 **지난 노드가 빠진 꼬리**라 해시가 맞지 않는다 → VDA5050 로봇은 `held_route = None` 으로 두고 S7 로 읽는 것이 초안의 답이다(TASK-261 에서 다시 볼 수 있음).
- 해시 · `SayRoute` · `Release.route_hash` 는 우리 확장이다.

### 1.7 위험
- **안전** — 해시가 맞지 않는 노드 목록을 믿으면 엉뚱한 노드를 잡는다 → 관제는 받은 노드로 해시를 다시 계산해 맞을 때만 쓴다. 해시 16 글자(64 비트)는 같은 작업 · 같은 시도 안에서만 견주므로 충돌은 무시할 수 있다.
- **무언정지** — 물어도 노드가 오지 않는 로봇이 조용히 S7 에 머물면 안 된다 → S7 의 정체 감시(`robot_drive_stalled` 갈래 `restored`)에 그대로 든다. 알람 자리는 이미 있다.
- **대역폭** — 재시작 직후 300 대가 한꺼번에 노드를 싣는다(300 × 약 1.4 kB ≈ 0.4 MB 한 번). 패킷 상한은 1 MB(`MAX_PACKET_BYTES`)라 경로 하나는 넉넉하다.
- **모양 위험** — `Release` 에 필수 칸이 늘어 대역 로봇 · 시험 헬퍼가 함께 바뀐다(판 접기와 같은 변경에 넣으면 한 번).

### 1.8 TASK-261 이 나중에 할 동작
- 로봇(Pulse): 받은 경로의 노드 ID 와 해시 보관 · 세 경우에 노드 싣기 · `Held` 판정에 해시 대조(`ROUTE_DIFFERS`) · 해시가 다른 해제 버림.
- 관제(Forge): 해시 대조로 `RouteHead::heard` 대체 · `SayRoute` 재전송 · 받은 노드로 경로 · 허가 · 점유 복원 · S7 갈래를 「말하지 않는 로봇」으로 좁힘.
- 계약과 별개(TASK-261 §3): R4(신고 전 프레임에서 복원 판단을 미룸) · R6(배정 전 작업의 신고 대기 알람). R2 는 노드를 되찾으면 일시정지 자체가 사라져 함께 없어진다(말하지 않는 로봇에는 남음).

---

## 2. 링크 위 위치 · 링크 중간까지 허가 (TASK-134 T7)

### 2.1 타입 스케치

```rust
// state.rs — RobotStateUpdated
/// Where the robot stands on the route's link into `route_next`: the distance
/// from the node before it, along the link as the layout draws it, mm. `None`
/// while `route_next` is 0 or the route's length, or on a robot that does not
/// say.
#[serde(default, skip_serializing_if = "Option::is_none")]
pub route_offset_mm: Option<u32>,

/// How far past the node at `released_until` the robot holds a release, along
/// the link to the next route node, mm. 0 = up to the node.
#[serde(default, skip_serializing_if = "is_zero")]
pub released_beyond_mm: u32,

// types.rs — TaskSpec · Interrupt::Release (둘 다 같은 칸)
/// How far past the node at `released_until` the robot may drive, along the
/// link to the next route node, mm: where its reported pose comes to rest at
/// the latest. 0 = stop on the node.
#[serde(default, skip_serializing_if = "is_zero")]
pub released_beyond_mm: u32,

// handover.rs — AnnouncedDrive (joins_links 옆)
/// It stands where a release ends between two nodes.
#[serde(default)]
pub stops_on_links: bool,
```

### 2.2 뜻
- **자(尺)는 배치의 링크 형상이다.** 로봇은 모서리를 둥글려 달리므로(`Job::route_of` 설명 · `fleet_link.rs:250`) 실제로 달린 거리와 링크 길이가 다르다. 양쪽이 같은 배치 해시를 쥐므로(ADR-087) 「링크 형상 위에 투영한 거리」로 정하면 두 쪽 숫자가 같은 뜻이 된다. 값은 0 이상 링크 길이 이하로 자른다.
- **허가의 순서 = (`released_until`, `released_beyond_mm`) 사전순.** 「늘리기만 한다」(ADR-103 D2)가 그대로 선다 — 로봇은 쥔 것보다 멀지 않은 해제를 버린다. `released_until` 이 경로의 마지막 노드면 `released_beyond_mm` 은 0 이어야 한다.
- **정수 mm** 인 이유 — 관제는 로봇이 되말한 값이 보낸 값과 같은지로 「도착했다」를 읽는다(재전송 판정). 실수는 같음 비교가 깨지고, `Interrupt` 는 `Eq` 를 유지한다(`speed_cap_mmps` 와 같은 선택).
- 문 통과 구간 안에서 끝나는 허가는 지금처럼 거절(`release_refused` · `fleet_link.rs:425`) — 거리도 같은 규칙.

### 2.3 싣는 때 · 비었을 때
- `route_offset_mm` = 경로를 달리는 동안 매 프레임(`route_next` 와 한 쌍). `None` 이면 관제는 지금처럼 「링크 전체를 쥔 로봇」으로 읽는다 — 링크에 한 대뿐 · 활주로 용량 계산에 넣지 않음. 놓치는 쪽이 아니라 덜 들이는 쪽이다.
- `released_beyond_mm` 아래로 = `stops_on_links` 를 신고한 로봇에만 0 이 아닌 값을 보낸다. 신고하지 않은 로봇(VDA5050 제3자 포함)은 언제나 0 = 노드에서 선다.
- 위로 되말한 `released_beyond_mm` 이 0 이면 「노드까지만 쥐었다」 — 말하지 않음과 같은 값이어도 안전 쪽(더 짧게 읽음)이라 가를 필요가 없다.

### 2.4 VDA5050 대응
- 위로 = `state.distanceSinceLastNode`(m · 마지막 노드를 지난 뒤 달린 거리)와 닮았다. 다른 점 = 우리는 mm 정수이고 「달린 거리」가 아니라 「링크 형상 위 위치」다. VDA5050 어댑터는 이 칸이 오면 `route_offset_mm` 으로 옮길 수 있다(둥글림이 없는 직선 링크에서는 같은 값).
- 아래로 = **표준에 대응이 없다 · 우리 확장.** VDA5050 의 허가(base)는 노드 · 에지의 `released` 참 · 거짓이고 base 는 노드에서 끝난다. VDA5050 어댑터는 `released_beyond_mm` 을 버리고 노드까지만 내준다(더 일찍 서는 쪽).
- 3.0 원문에서 `distanceSinceLastNode` 가 남아 있는지 · 에지 중간 정지가 생겼는지는 **확인하지 못했다**(§5).

### 2.5 대안과 고른 이유
- **진행률(%)** — Master 선례의 말(「몇 % 갔는지」)이지만 % 는 링크 길이를 곱해야 거리 간격이 된다. 거리로 받고 화면에서 % 로 보이는 쪽이 손실이 없다.
- **「노드 앞 몇 mm 에서 서라」(뒤에서 재기)** — 순서 비교가 뒤집혀(값이 작을수록 멀리) 「늘리기만」 규칙이 어색해진다. 앞에서 재는 쪽을 골랐다.
- **링크 ID + 거리** — 경로 밖 링크도 가리킬 수 있지만 허가는 언제나 경로 위다. 순번 + 거리가 기존 `released_until` 의 자연스러운 연장이다.
- **링크 용량(최대 N 대) · 거리 간격** — 관제의 판정과 배치 설정이지 계약 칸이 아니다. 넣지 않는다.

### 2.6 위험
- **안전** — 정지 기준점을 「로봇이 보고하는 자세의 점」으로 정했다. 차체 앞 여유 · 감속 거리는 관제가 더해 계산한다(`field_stand_reach_m` 과 같은 방식). 로봇이 지나쳐 서면 지금의 허가 초과 감지와 같은 자리에서 잡아야 한다(T7 몫).
- **무언정지** — 링크 중간에 선 로봇은 「노드에 선 로봇」이 아니다. 관제의 자리 읽기(ADR-103 D11)와 정체 감시가 이 서 있음을 알아야 한다(T7 몫 · 계약은 `route_offset_mm` 으로 충분).
- **재출발** — 링크 중간에서 다시 출발하는 것은 이미 `starts_on_link` 가 있다(`types.rs:445`).
- **대역폭** — 약 4 – 7 바이트. 문제없음.

### 2.7 T7 이 나중에 할 동작
- 로봇(Pulse): 링크 형상 투영으로 `route_offset_mm` 계산 · 중간 정지 감속 · `stops_on_links` 신고 · 허가 비교를 쌍으로.
- 관제: 링크 용량 · 거리 간격 줄 · 거리 기준 해제 창 · 링크 위 점유 구간 · ADR-103 개정.

---

## 3. 층 · 맵 — `map_id` · `z` (TASK-144)

### 3.1 타입 스케치

```rust
// state.rs — RobotStateUpdated (x · y · theta 옆에 평평하게)
/// The map `x`/`y`/`theta` are in, by the name a layout carries
/// (`LayoutRef::map`). `None` on a robot that does not say.
#[serde(default, skip_serializing_if = "Option::is_none")]
pub map_id: Option<String>,

/// Height in that map, m. Shown, never judged: the map names the floor.
/// `None` on a robot that does not say.
#[serde(default, skip_serializing_if = "Option::is_none")]
pub z: Option<f64>,
```

proto: `optional string map_id` · `optional double z`. 빈 문자열은 어댑터가 `None` 으로 접는다.

### 3.2 뜻 · 싣는 때
- `map_id` = **자세가 어느 맵의 좌표인가.** 값은 배치 묶음의 맵 이름(`LayoutRef.map` · `handover.rs:144`)과 같은 이름 공간이다. 위치를 잡은 동안 매 프레임.
- `handover.layout_active` 와 겹쳐 보이지만 다른 사실이다 — 앞은 「어느 배치를 켰는가」, 이것은 「지금 자세를 어느 맵에서 읽었는가」. 층을 넘는 동안(배치 전환 · 위치 다시 잡기)에는 둘이 어긋날 수 있고, VDA5050 로봇은 `layout_active` 가 없고 `mapId` 만 있다.
- `z` = 표시용(2.5D). 층 판정은 `map_id` 로만 한다 — 높이로 층을 추정하지 않는다.
- 아래로는 새 칸이 없다 — 경로의 맵은 이미 `TaskSpec.layout.map` 이 말한다. 크로스맵 미션은 맵마다 작업을 나누고 사이를 엘리베이터 자원으로 잇는다(ADR-022 결정 2).

### 3.3 비었을 때 관제가 읽는 법

| 관제가 본 것 | 읽는 법 |
|---|---|
| `map_id = Some(m)` | 자세는 맵 m 의 좌표 |
| `None` 이고 `layout_active` 를 말함 | 켠 배치의 맵으로 읽는다 |
| `None` 이고 둘 다 말하지 않음 · 관제가 맵 하나만 듦 | 그 맵으로 읽는다(지금 동작) |
| `None` 이고 둘 다 말하지 않음 · 관제가 맵 여럿을 듦 | **층을 추정하지 않는다** — 로봇 설정에 고정 맵이 있으면 그것, 없으면 「위치 모름」으로 읽어 배정하지 않고 알람 |
| `map_id` 가 관제가 모르는 맵 | 위치 모름 + 알람(배치 불일치와 같은 계열) |
| `map_id` 가 `layout_active` 의 맵과 다름 | 전환 중으로 읽는다 — 그 로봇에 새 주행을 주지 않음 · 오래 이어지면 알람 |

### 3.4 VDA5050 대응
- `map_id` = `state.agvPosition.mapId` 그대로. 어댑터 타입에는 이미 칸이 있고(`probe-fleet-interface-vda5050/src/types.rs:140`) 관제 쪽 `RobotStateUpdated` 에 받을 자리가 없어 버려지고 있다.
- 아래로 = `nodePosition.mapId` — 어댑터가 지금 `None` 으로 보낸다(`mapper.rs:60` · `:442`). `TaskSpec.layout.map` 으로 채우면 된다(새 계약 칸 불필요 · TASK-144 몫).
- `z` = 표준 `agvPosition` 에 없다 · 우리 확장. VDA5050 로봇은 `None`.
- 맵 전환 자체는 VDA5050 3.0 의 `state.maps` · `enableMap` 과 우리 `layout_active` · `layout_ready`(ADR-087)가 같은 자리다.

### 3.5 대안과 고른 이유
- **`layout_active.map` 만으로 읽기(새 칸 없음)** — VDA5050 로봇에 자리가 없고 전환 중 어긋남을 못 본다. 버림.
- **`Pose` 타입으로 바꿔 싣기** — `RobotStateUpdated` 는 `x` · `y` · `theta` 를 평평하게 든다. 판 접기 중에 구조를 바꾸면 소비처 전체가 움직인다. 평평한 칸 둘을 더하는 쪽이 작다.
- **층 번호(정수)** — 맵 이름이 이미 신원이고 표준과 맞는다. 층 번호는 배치의 속성으로 충분하다.
- **`z` 를 빼기** — 관제 판정에는 쓰지 않으므로 뺄 수 있다. `Pose.z` 가 이미 있고(`core/probe-world/src/types.rs:19`) 9 바이트짜리 선택 칸이라 넣는 쪽을 권고하지만, Forge 가 빼도 설계는 성립한다.

### 3.6 위험
- **안전** — 맵을 틀리게 읽으면 다른 층의 로봇을 같은 평면의 교통에 넣거나 뺀다. 그래서 「추정하지 않는다 · 모르면 위치 모름」으로 정했다. 빼는 쪽(다른 층으로 오독해 점유를 놓침)이 위험한 쪽이므로, 맵이 여럿인 관제에서 말하지 않는 로봇은 배정하지 않는다.
- **무언정지** — 「위치 모름」으로 읽는 갈래마다 알람이 서야 한다(TASK-144 몫).
- **대역폭** — 맵 이름 길이만큼 매 프레임. 문제없음.

### 3.7 TASK-144 가 나중에 할 동작
- 로봇: 자세와 함께 맵 이름 싣기 · 층 전환 뒤 배치 전환과 위치 다시 잡기.
- 관제: 원장 · 화면의 자세에 맵 · 높이 반영 · 맵별 교통 분리 · `ResourceLease{Elevator}` · 위 표의 알람 · VDA5050 어댑터의 `mapId` 왕복.

---

## 4. 결정 (Forge #580 검수 · ADR-113 D3 · D4 · D5)

> 아래 넷은 초안의 권고대로 정했다: ① `Release.route_hash` 필수 ② 해시 16 글자 ③ `z` 넣음 ④ `stops_on_links` 넣음. §5 의 「배치 전환을 미션 중에 지시하는 아래쪽 칸」은 ADR-087 Am.4(관제 하나 = 월드 하나 · 켜기는 교체 순간)로 확인했다 — 같은 관제 안 층 넘기에는 그 칸이 실제로 없다 → TASK-144 설계 몫(0.x 판의 깨는 변경 허용 · ADR-113 D7). 넷 모두 Sage REQ-209 에서 타당 판정.

### 4.0 초안의 원문

**없음.** 셋 다 계약 모양이고 현장 물리 절차를 정하지 않는다. 엘리베이터 탑승 절차(누가 부르고 무엇으로 도착을 아는가)는 TASK-144 착수 때 물을 일이고 이 칸들은 그 답과 무관하게 성립한다.

Forge 가 판에 넣기 전에 정할 것(권고 포함):
1. **`Interrupt::Release` 에 `route_hash` 를 필수 칸으로 넣는가** — 권고 = 넣는다. 로봇 쪽 방어선이 되고, 공개 뒤에 넣으면 해제 메시지의 뜻이 바뀌는 변경이 된다. 대가 = 판 접기 변경에 대역 로봇 · 시험 헬퍼 수정이 얹힌다.
2. **해시 길이** — 권고 = 16 글자(8 바이트). 배치 · 설정 해시는 64 글자 전체를 쓰고 있어 일관성을 택하면 64 글자(프레임당 +48 바이트).
3. **`z` 를 넣는가** — 권고 = 넣는다(선택 칸 · 판정에 쓰지 않음).
4. **`stops_on_links` 신고 칸을 지금 넣는가** — 권고 = 넣는다. 없으면 T7 때 「어느 로봇에 거리 허가를 보내도 되는가」를 가릴 자리가 없어 신고 모양을 바꿔야 한다.

## 5. 확인 못 한 것

- **VDA5050 3.0 원문** — `distanceSinceLastNode` · `nodeStates` · `agvPosition` 의 3.0 이름과 존속 여부, 에지 중간 정지가 3.0 에 생겼는지. 위 대응은 2.x 기억과 저장소 어댑터 타입에 기댄 것이다. 원문 대조 필요.
- **실제 로봇의 상태 프레임 주기** — conduit 의 심박 1 초(`STATE_HEARTBEAT`)만 확인. 주행 중 변화 프레임의 빈도를 못 찾아 A 안의 대역폭은 「프레임당」으로만 적었다.
- **노드 ID 의 실제 길이 · 경로의 실제 노드 수 분포** — 12 바이트 · 100 개는 가정이다.
- **배치 묶음 하나가 맵 하나인가** — `LayoutRef { map, hash }` 의 주석(「the map it draws」)으로 그렇게 읽었다. 맵 여럿을 드는 관제에서 로봇이 층마다 배치를 바꿔 켜는지, 슬롯 둘(`active` · `ready`)로 충분한지는 TASK-144 설계에서 확인해야 한다. 부족하면 **배치 전환을 미션 중에 지시하는 아래쪽 칸**이 더 필요할 수 있고, 그것은 이 초안에 없다(공개 뒤 계약 변경 위험 하나).
- **`dot-probe-s4` 트리의 판 접기 진행 상태** — 읽지 않았다. 위 줄 번호는 메인 트리 `develop`(`db403d45d`) 기준이다.
- **`AnnouncedDrive` 의 지금 칸 구성** — `joins_links` 가 있다는 것만 `types.rs:447` 주석으로 확인했다.
- ADR-051 개정 4 · 6, ADR-103 D2 · 후속 후보, ADR-022 결정과 #174 명료화는 읽었다. ADR-106 · ADR-087 본문은 읽지 않았다.

## 6. Sage REQ-209 반영 (`review_2026-12-20_001.md` · #580)

| 지적 | 고친 모양 (ADR-113) |
|---|---|
| R1 해제 번호 복원 불변식 | `released_until` → `release: Option<ReleaseHeld { revision, until, beyond_mm }>`(`SpeedCapHeld` 꼴) · 관제는 재시작 뒤 `revision` 다음부터 (D4) |
| R2 해시 재계산 재료 | `HeldRoute` 에 `layout` · `starts_on_link` · `rejoin` · 원장 영속은 TASK-261 (D3) |
| R3 0 과 말하지 않음 | `beyond_mm` 이 `Option` 묶음 안 (D4) |
| R4 변화 감지 · retained | 노드는 상태 프레임에서 빼고 `SayRoute` 의 답 `RouteReport`(retained 아님) · `route_offset_mm` · `z` 는 변화 감지에서 뺌 (D3 · D8) |
| R5 무언정지 갈래 | 「경로 미확인」 알람(답 없음 · 해시 계속 어긋남 · 실행 작업은 있는데 쥔 경로 없음) · 대역 로봇은 `held_route` · `release` 를 말하지 않음 (D8) |
| R6 거리 허가 경계 | 문 앞 · 도크 진입 · 링크 길이 이상 · 둥글린 모서리 안쪽 = 로봇 거절 (D4) |
| R7 프로토콜 함정 | 끝낸 작업은 `Held` · `route_differs` = 복원 진입 · `SayRoute` 인자 없음 · `awaits_ack` 없음 · VDA5050 매퍼는 보내지 않음 (D3 · D8) |
| R8 공개 규격 · 표기 | 해시 바이트 규격 + 시험 벡터 고정 · `route_offset_mm` 은 `route_next` 가 있을 때만 · 3.0 표기 · 절 참조 고침 (D3 · D4) |
| REQ-210 R1 `RouteReport` 모양 · 통로 · 대조 | `Option` 모양 · 이벤트 토픽 · `RobotTaskEvent` 새 갈래 · `(executing_task, attempt, hash)` 대조 · 말하지 않는 로봇엔 `SayRoute` 없음 (D3) |
| REQ-210 R2 대역 로봇 | 실제 로봇처럼 해제 · 쥔 경로를 되말함(REQ-209 처리를 거꾸로 고침) (D2 · D8) |
| REQ-210 R3 번호 복원 경합 | 로봇은 (`until`, `beyond_mm`) 로만 거름 · `revision` 거절 없음 · proto 28 reserved (D4) |
| REQ-210 R4 해시 규격 | 배치 해시 = 소문자 hex · 길이(u32 BE) 접두 (D3) |
