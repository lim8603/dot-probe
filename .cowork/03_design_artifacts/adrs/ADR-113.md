# ADR-113 — 공개 전에 관제 ↔ 로봇 계약을 한 판으로 접고, 공개 뒤 바꾸기 비싼 칸을 그 판에 미리 넣는다

## ADR ID
`ADR-113`

## 제목
공개(0.1.0 · TASK-256) 전까지 관제 ↔ 로봇 계약은 사다리 없는 **한 판(7)**이다. 같은 판에 재시작 때 경로를 되찾는 칸(TASK-261) · 링크 위 위치와 링크 중간 허가 칸(TASK-134 T7) · 맵과 높이 칸(TASK-144)의 **모양만** 넣는다. 동작은 각 Task 가 구현한다.

## 상태
**Proposed (#580)** — Sage 리뷰 REQ-209(`review_2026-12-20_001.md` · 8 건 모두 반영 = 아래 D3 · D4 · D8) → 확인 리뷰 REQ-210(`review_2026-12-20_002.md` · 4 건 반영 = D2 · D3 · D4 · D8) → S5 Sage 리뷰에서 구현과 함께 확인 뒤 Accepted. 근거 = Master #578 「공개까지 가장 빠른 길 · 최소한 해야 할 것은 다 하고」 · 「계약을 바꾸는 큰 일은 공개 전에」(TASK-256 §5B).

## 날짜
2026-12-20

---

## ADR 필요성 판단

- [x] **공개 인터페이스 · 장기**: 계약 칸은 공개 뒤 제3자 로봇 · 어댑터가 기대는 모양이다. 공개 뒤에 바꾸면 깨는 변경이 된다.
- [x] **두 축 이상**: 안전(해제가 엉뚱한 경로에 적용되지 않음) · 대역폭(무선 · 300 대) · 재시작 복원(오더 유실 금지)이 얽힌다.

---

## 맥락

- 판 2 – 7 이 기능마다 상수(`DOORS_CONTRACT` – `SPEED_CAP_CONTRACT`)와 관제 관문으로 쌓였다(사다리). 출시된 로봇은 없고, 로봇 · robot-sim 은 모두 7 이다(Pulse #576). conduit 대역 로봇만 판 2 를 알리고 `Release` · `SpeedCap` 을 거절한다.
- 재시작 복원(TASK-260)은 관제가 로봇이 받은 경로를 모르는 빈칸을 추정으로 메우다가 리뷰마다 새 가장자리가 나왔다(TASK-261 §1). 로봇이 아는 것을 말하게 하는 것이 근본 해결이다.
- 상세 설계 · 대안 · 위험 = [contract_v7_fields.md](../design_notes/contract_v7_fields.md).

## 결정

### D1. 한 판 · 사다리 없음
`CONTRACT_VERSION` = 7 하나 · 관문은 `RobotAnnounce::speaks_contract()`(그 판과 같은가) 하나(구현 `b8520fdb` · `ACCEPTED_CONTRACTS` 범위는 지움). 기능별 판 상수와 관제의 판 관문(준비 · 교통 해제 · 속도 상한 · 알람 갈래)을 지운다. **다른 판을 알린 로봇은 거절한다**(조용한 오류 막기). 공개 전까지 판을 올릴 때도 사다리를 쌓지 않는다.

### D2. conduit 대역 로봇도 판 7 의 모든 것을 받는다
경로를 달리지 않는 대역 로봇도 실제 로봇처럼 `Release` · `SpeedCap` 을 받고 **받은 것을 되말한다**(쥔 해제 · 속도 상한 · 판 접기 뒤에는 `drives_by_release` 가 판 7 을 알린 모든 로봇에 참이므로, 되말하지 않으면 관제가 해제를 작업 끝까지 다시 보낸다 · REQ-210 R2). 쥔 경로 보고(D3)와 `SayRoute` 의 답도 받은 디스패치로 실제 로봇처럼 한다. 관제가 대역 로봇의 문 보고 · 링크 보고를 기다려 멈추지 않아야 한다(무언정지 금지). 움직이지 않는 대역 로봇은 **재합류 배차를 거절한다**(실제 로봇이 닿지 못하는 재합류를 거절하는 길 · 받으면 자세가 그대로라 재합류가 끝나지 않고 고립 알람이 가려진다 · S4 교차 검토 F1). 판을 알리지 않는 로봇(VDA5050 제3자)의 교통은 지금처럼 일시정지 갈래다 — 그 갈래는 죽은 코드가 아니다.

### D3. 로봇이 쥔 경로를 말한다 (TASK-261 의 모양)
- 위로 `RobotStateUpdated.held_route: Option<HeldRouteReport>` — `None` = 말하지 않음 · `Some { route: None }` = 쥔 경로 없음 · `Some { route: Some(HeldRoute) }`.
- `HeldRoute { attempt, hash, layout, starts_on_link, rejoin }` — 해시를 다시 계산하는 데 필요한 것을 모두 든다(REQ-209 R2). `layout` = 그 경로를 짠 배치 참조(`LayoutRef` · 로봇이 켠 배치가 아니라 디스패치가 실어 온 것). 경로를 쥔 동안 매 상태 프레임에 실린다.
- **노드 목록은 상태 프레임에 싣지 않는다**(R4 — 상태는 retained 로 발행되고 100 ms 변화 감지에 걸린다). 관제가 `Interrupt::SayRoute`(인자 없음 · R7)를 보내면 로봇은 지금 쥔 경로를 **따로 된 메시지 `RouteReport { task_id: Option<Uuid>, route: Option<HeldRoute>, nodes: Vec<String> }`**로 답한다 — 쥔 경로가 없으면 `task_id` · `route` 가 `None` 이고 `nodes` 는 비어 있다(REQ-210 R1).
- `RouteReport` 의 통로 = conduit 의 **이벤트 토픽**(retained 아님 · QoS 1 · 작업 이벤트와 같은 토픽) · 포트에서는 `RobotTaskEvent` 의 새 갈래로 관제에 온다(새 구독 경로를 만들지 않는다).
- 관제는 `RouteReport` 를 그 로봇의 **지금 상태**와 대조해 `(executing_task, held_route.attempt, held_route.hash)` 가 같고 `route_hash` 를 다시 계산한 값이 같을 때만 쓴다 — 다른 토픽이라 앞 작업의 답이 늦게 올 수 있다. 맞지 않으면 버리고, 답이 없으면 해제처럼 일정 간격으로 다시 묻는다. 관제 재시작 · 재접속 뒤 관제는 해시를 모르는 주행 로봇에 묻는다(재시작 직후 300 대 = 질의 300 · 답 300 이 한 번).
- **`held_route` 를 말하지 않는 로봇(`None` · VDA5050 제3자)에는 `SayRoute` 를 보내지 않는다** — 그 로봇은 지금 동작(S7)으로 읽는다.
- 아래로 `Interrupt::Release.route_hash`(필수) — 로봇은 실행 중인 작업의 쥔 경로 해시가 아니면 해제를 버린다(최종 방어선은 로봇). 같은 작업 · 미션 ID 로 다른 경로가 오면 거절 사유 `route_differs` — **실행 중인 작업만** 대조하고 이미 끝낸 작업의 재전송은 경로와 무관하게 `Held`(R7). 관제는 `route_differs` 를 일반 거절(백오프 재전송)이 아니라 `SayRoute` · 복원 진입으로 읽는다.
- `route_hash` = SHA-256 의 앞 16 글자(소문자 hex) · 입력 바이트 규격과 시험 벡터는 `handover.rs` 와 `conduit.proto` 주석에 고정한다(R8 — 공개 사양이라 제3자 구현이 갈리면 안 된다). 입력 = 배치 해시(소문자 hex 문자열의 UTF-8 · 길이(u32 big-endian)를 앞에 붙임 · 배치가 없으면 길이 0) · `starts_on_link` · `rejoin`(각 1 바이트 0x00 / 0x01) · 노드 수(u32 big-endian) · 노드마다 길이(u32 big-endian) + ID 의 UTF-8.

### D4. 링크 위 위치와 링크 중간 허가 (T7 의 모양)
- 위로 `route_offset_mm: Option<u32>`(배치 링크 형상 위, `route_next` 앞 노드로부터의 거리 · `route_next` 가 없으면 싣지 않는다 · R8).
- **로봇이 쥔 해제는 묶음 하나로 말한다**(R1 · R3): `released_until: Option<u32>` 를 `release: Option<ReleaseHeld { revision, until, beyond_mm }>` 로 바꾼다 — `SpeedCapHeld` 와 같은 꼴. 관제는 재시작 뒤 번호를 `revision` 다음부터 이어 매기고(지금의 「번호 ≤ 순번」 전제는 거리 허가가 생기면 깨진다), `None` 이면 지금처럼 「해제를 말하지 않는 로봇」이다. `beyond_mm` 이 묶음 안에 있으므로 0 과 「말하지 않음」이 갈린다.
- 아래로 `TaskSpec.released_beyond_mm` · `Interrupt::Release.released_beyond_mm`(정수 mm · 기본 0 = 노드에서 선다). 허가 순서 = (`until`, `beyond_mm`) 사전순 · 늘리기만(ADR-103 D2).
- **로봇은 해제를 (`until`, `beyond_mm`) 로만 거른다** — 쥔 것보다 멀지 않으면 버리고, `revision` 으로는 거절하지 않는다(REQ-210 R3 · 관제가 옛 retained 상태를 먼저 읽어 낮은 번호로 이어 매겨도 더 먼 해제가 버려지지 않는다). `revision` 은 관제가 되말함으로 「받았다」를 읽는 표지로만 남는다. 속도 상한의 `revision` 규칙은 그대로다.
- proto: `RobotState.released_until`(28)은 `reserved` 로 두고 `release` 는 새 번호(공개 전이라도 번호를 다른 타입으로 다시 쓰지 않는다).
- **로봇이 거절하는 거리 허가**(R6 · `release_refused` 를 넓힌다): 문 통과 구간의 앞 노드에서 `beyond_mm > 0` · 도크 진입 링크(진입 노드 뒤)에서 `beyond_mm > 0` · `beyond_mm` ≥ 그 링크 길이(다음 노드까지는 `(until + 1, 0)` 으로만) · 둥글린 모서리 구간 안쪽. 거절은 로봇이 노드에서 서는 쪽이다.
- 신고 `AnnouncedDrive.stops_on_links` — 이것을 신고한 로봇에만 0 이 아닌 값을 보낸다.

### D5. 맵과 높이 (TASK-144 의 모양)
위로 `map_id: Option<String>`(배치의 맵 이름 공간 · VDA5050 `agvPosition.mapId`) · `z: Option<f64>`(표시용 · 판정에 쓰지 않음). 맵이 여럿인 관제에서 말하지 않는 로봇은 층을 추정하지 않고 「위치 모름」으로 읽어 배정하지 않고 알람.

### D6. 칸을 못 채우는 로봇
모든 쪽이 같은 판이므로 「옛 쪽」 갈래는 없다. VDA5050 제3자 로봇처럼 칸을 못 채우는 로봇은 비워 보내고, 관제는 비었을 때 지금 동작(재시작 복원 S7 · 링크 전체 점유 · 단일 맵)으로 읽는다 — 어느 칸이든 비었을 때의 해석은 덜 들이는 쪽이다.

### D8. 전송 규칙과 무언정지 (REQ-209 R4 · R5 · R7)
- `route_offset_mm` · `z` 는 자세처럼 연속값이라 로봇의 변화 감지(`changed()`)에서 뺀다 — 자세와 같은 주기로 실린다. 링크 중간 추종의 정밀도는 자세와 같다(더 촘촘히 필요하면 T7 이 전송 주기를 정한다 · 계약 모양은 그대로).
- `SayRoute` 는 응답 대기(`awaits_ack`)를 하지 않는다 — 해제처럼 답(`RouteReport`)이 올 때까지 관제가 다시 보낸다. VDA5050 매퍼는 `SayRoute` · `Release` · `SpeedCap` 을 보내지 않는다(지금 모르는 끼어들기를 `startPause` 로 바꾸는 갈래에 걸리지 않게).
- 알람(동작 = TASK-261): 묻는데 답이 없거나 해시가 계속 어긋나는 로봇 · `executing_task` 는 있는데 `held_route` 가 「쥔 경로 없음」인 모순 — 관제가 그 로봇을 「경로 미확인」 알람으로 올린다. 그동안 점유는 지금의 넉넉한 점유(S7).
- conduit 대역 로봇은 실제 로봇처럼 `release` · `held_route` 를 말하고 `SayRoute` 에 답한다(D2 · REQ-210 R2 — REQ-209 처리 때의 「말하지 않는다」를 거꾸로 고침: 판 접기 뒤 관제가 판 7 로봇을 모두 해제로 달리는 로봇으로 읽기 때문).

### D7. 이 판에 넣지 않는 것
- 같은 관제 안 층 넘기의 **미션 중 배치 전환 지시**(아래쪽 칸) — ADR-087 Am.4(관제 하나 = 월드 하나 · 켜기는 교체 순간)로는 없다. 엘리베이터 운행 설계(TASK-144)와 함께 정한다. 0.x 판에서는 깨는 변경이 허용된다.
- 링크 용량 · 거리 간격은 관제 판정과 배치 설정이다(계약 칸 아님).

## 결과

- S4 구현(TASK-262) = D1 · D2 를 먼저, D3 – D5 의 칸 모양을 같은 판에. 동작(로봇의 경로 보관 · 해시 대조 · 링크 중간 정지 · 맵 보고 · 관제 복원)은 TASK-261 · TASK-134 T7 · TASK-144.
- 해제 메시지에 필수 칸이 늘고 `released_until` 이 `release` 묶음으로 바뀌어 관제 · 로봇 · 대역 로봇 · 시험 헬퍼가 함께 바뀐다(판 접기와 같은 판).
- 원장(`Task` · 관제 자체 이동)에 `starts_on_link` · `rejoin` 을 남기는 몫은 TASK-261(R2).
- VDA5050 3.0 대조(Sage REQ-209) = `distanceSinceLastNode` · `nodeStates` · `agvPosition.mapId` · `maps` · `enableMap` 존속 · 에지 중간 정지는 3.0 에도 없음 → VDA5050 로봇은 `held_route` · `z` 없음 · 거리 허가는 버리고 노드까지.

## 관계
- 연결: ADR-051(재시작 복원) · ADR-103(허가 창) · ADR-087(배치 받기) · ADR-022(크로스맵) · ADR-088(핸드오버) · TASK-262 §3A · TASK-256 §5B.
