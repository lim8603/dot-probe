# 설계 메모 — 비킬 칸 없는 쉬는 로봇 뒤에 선 주행을 거둬 다시 배정한다 (ADR-104 #408 ⓑ 보강 안)

- 상태: **승인 · 구현(#467)** — Master 「그래, E 드릴 쪽도 진행하자」 · 결정 = ADR-104 #467 개정 · 구현에서 더한 것 = 막은 로봇을 「비킬 칸 없음」으로 남기는 `stood_in_the_way`(§3 R3 의 전제를 지키는 장치)
- 계기: Pulse #469 E 드릴(`deploy/drills/link_loss_drill.py`) 장면 5 · 2 · 1 FAIL(세션 로그 `session_2026-11-21_003.md` 「스택 창」 · 메인 #467)
- 관련: [ADR-104](../adrs/ADR-104_A_Robot_Done_With_Its_Work_Goes_To_The_Nearest_Wait_Node_Its_Model_May_Use.md) #406 · #408 개정 · [ADR-106](../adrs/ADR-106_A_Robot_Changes_Course_At_A_Node_Once.md) D2 · D3 · ADR-097(밀기) · ADR-103 D9(돌아가기)

## 1. 무엇이 일어났나

- 곡선 시드(`-CurveDrill -WorkDone stay -DriveLimits`): 로봇 둘(CONDUIT-01 · CONDUIT-02) · 대기 노드는 N3 너머 W1 하나 · 일을 마친 로봇은 제자리(`stay`).
- 장면 5: 셀 1 주문이 들어올 때 CONDUIT-01(N1)은 링크가 막 돌아와 일을 받지 않는다(드릴 기대 그대로) → 관제가 N3 의 CONDUIT-02 에게 준다.
  경로 N3 → N1 → … 의 N1 에 CONDUIT-01 이 쉬고 있다 → 밀기(ADR-097)는 비킬 칸을 못 찾는다(W1 은 CONDUIT-02 가 선 N3 너머) →
  `unpushed` → 돌아갈 길도 없다 → #408 ⓑ 대로 **기다린다** → CONDUIT-01 이 받을 다음 주문은 바로 그 주문뿐이라 **영영 풀리지 않는다**
  (`robot_drive_stalled` `traffic_lane` · 드릴이 300 s 뒤 취소).
- 장면 2: 시간 기준 배정(#439 기본)이 셀 1 주문을 CONDUIT-01 이 아니라 CONDUIT-02 에게 먼저 줬다 — 경로 위 쉬는 로봇은
  `BusyWeights.standing_ms`(5 s)만 더할 뿐 「지나갈 수 없음」으로 세지 않는다. 장면 1 은 같은 꼴로 보이나 막은 로봇을 스트림이 잃었다.

## 2. 어느 공통 정책의 사례인가

ADR-104 #408 「비킬 칸이 없는 Idle 로봇 앞은 사람 없이 푼다」. 빈틈은 둘이다.

1. **「비킬 칸 없음」은 밀기를 시도하고 실패한 뒤에야 선다**(`unpushed` · `wait_retry`). 그래서 ⓐ(배정 때 보류 · 막은 로봇에게)는
   첫 배정에는 걸리지 않는다 — 누군가 이미 그 뒤에 서 있어야 알게 된다.
2. **이미 출발한 주행은 ⓐ 를 다시 받지 않는다.** ⓑ 는 「막은 로봇이 다음 주문을 받으면 풀린다」를 전제하는데, 그 다음 주문이 바로
   막힌 주행 자신이면(작은 현장 · 주문이 뜸한 시간 · 그 길목의 유일한 일) 전제가 깨진다.

빈틈 1 을 배정 때 미리 막으려면 틱마다 쉬는 로봇마다 「비킬 칸까지 길이 있는가」를 계획해야 한다(비싸고, 밀기 판정과 둘로 갈린다).
빈틈 2 를 메우면 빈틈 1 도 한도 시간 뒤에 풀린다 → **빈틈 2 만 메운다.**

## 3. 안 — 거둬서 다시 배정 (R1 – R5)

- **R1 조건** — 아래가 모두 참이면 그 주행을 거둔다.
  1. 주행이 교통 대기(`node_waits` · `traffic_waits`)로 서 있고, 막은 로봇이 **모두** 비킬 칸 없는 쉬는 로봇(`unpushed` 또는
     `wait_retry` 이면서 대기 노드 밖)이다.
  2. 돌아갈 길이 없다(ADR-103 D9 돌아가기가 길을 못 찾았다 · 같은 틱의 `reroute_blocked` 결과).
  3. 그 주행의 미션이 **아직 받기 · 놓기를 하지 않았다** — 로봇에 짐이 없고(`laden` 아님 · `payload_aboard` 없음), 미션에서 끝난
     태스크가 없다. 짐을 실은 로봇의 일은 그 로봇만 할 수 있다(오더 유실 금지).
  4. 주문이 그 로봇을 **지명하지 않았다**(지명 주문은 다른 로봇에게 갈 수 없다).
  5. 막은 로봇 가운데 하나가 그 일을 할 수 있다(능력 · 배정과 같은 판정). 아무도 못 하면 거둬도 소용없다.
  6. 정체 한도(`drive_stall_timeout_ms` · 기본 30 s) 넘게 서 있었다 — 잠깐의 막힘에는 거두지 않는다.
- **R2 거두는 법** = ADR-106 D2 · D3 그대로(일감 불러오기 `call_back_from_wait` 와 같은 꼴): release 로 달리는 로봇은 release 를 더
  늘리지 않고 release 끝 노드에 선 뒤 취소 · 아니면 설 수 있는 노드에서 취소 · 같은 노드에서 두 번 바꾸지 않는다(`may_change_course`).
- **R3 취소 답 뒤** — 태스크는 `Pending` 으로 · `task_robot` · `mission_robot` 결속을 푼다(미션이 시작 전이므로 `under_way` 아님) ·
  경로 · release 정리. 다음 배정에서 #408 ⓐ 가 그대로 일한다: 막은 로봇이 「비킬 칸 없는 쉬는 로봇」이므로 그 뒤 로봇에게는 보류되고,
  **막은 로봇 자신은 예외**(그 주행이 로봇을 옮긴다) → 막은 로봇이 받는다. 거둔 로봇은 그 주행이 `behind_idle` 로 보류되는 동안
  다시 받지 않는다(`still_behind_idle` · `WAIT_RETRY_MS`).
- **R4 기록 · 알람** — 거둘 때 한 줄 로그(`a drive held behind idle robots with nowhere to go is taken back to be offered again`) ·
  새 알람 없음(서 있던 로봇의 `robot_drive_stalled` 는 움직이면 내려간다 · 막은 로봇이 받지 못하고 다시 보류되면 기존
  `fleet_order_behind_idle` 이 선다). 거둠 횟수는 판 보고서에 센다.
- **R5 범위 밖** — 짐을 실은 로봇 · 지명 주문 · 아무도 못 하는 일 = #408 ⓑ 그대로(기다림 + 정체 알람). 배정 때 미리 아는 것(빈틈 1)은
  하지 않는다. 효율 목적의 작업 교체(이월 B89)와 다르다 — 이것은 스스로 풀리지 않는 막힘을 푸는 것이다(무언정지 금지 · 사람 조치 최소).

## 4. 거둔 뒤의 흐름 (E 드릴 장면 5)

```mermaid
sequenceDiagram
  participant F as 관제
  participant B as CONDUIT-02 (N3)
  participant A as CONDUIT-01 (N1 · 쉼)
  F->>B: 셀 1 주행 (A 는 링크 안정 중이라 제외)
  B-->>F: N1 앞에서 섬 (교통 대기 · 막은 로봇 A)
  F->>F: 밀기 — A 의 비킬 칸 없음 (unpushed)
  F->>F: 돌아가기 — 길 없음
  Note over F: 30 s 뒤 R1 충족 (짐 없음 · 지명 아님 · A 가 할 수 있음)
  F->>B: 취소 (설 수 있는 노드에서)
  B-->>F: 취소 답 → 태스크 Pending · 결속 해제
  F->>F: 배정 — B 는 A 뒤라 보류 · A 는 예외
  F->>A: 셀 1 주행
  A-->>F: 완료
```

## 5. 시험 · 확인

- **시험대 장면**(`traffic_bench.rs` · 곡선 시드를 줄인 지도): 줄 W1 – N3 – N1 – N2 – 셀, 쉬는 A 가 N1(비킬 칸 = W1 뿐), 주문 → B(N3) 출발 →
  30 s 뒤 거둠 → A 가 받아 완료. **변이** = B 에 짐(거두지 않음) · 지명 주문(거두지 않음) · A 에 능력 없음(거두지 않음) · 30 s 전(거두지 않음).
- **드릴**: Pulse E 드릴 장면 5 재실행. 장면 2 의 「주문이 CONDUIT-02 에게 가지 않는다」는 시간 기준 배정과 맞지 않는다 →
  Pulse 가 드릴 기대를 「거둔 뒤 CONDUIT-01 이 끝낸다」로 고치거나, 장면 2 배정이 CONDUIT-02 로 간 까닭을 관제 로그로 먼저 확인.
- **판**: 200 대 판의 거둠 횟수 · `fleet_order_behind_idle` 횟수(큰 현장에서는 주문이 많아 거의 0 이어야 한다).

## 6. 구현 자리 (승인 뒤)

- `push_idle_blockers` 바로 뒤에 `take_back_behind_idle(inputs)` — `unpushed` 가 그 틱에 갱신된 다음 판정. 서 있던 시간 = 기존
  정체 판정의 시작 시각(`robot_drive_stalled` 의 기준과 같게).
- 새 칸 `taken_back: HashMap<Uuid /*task*/, Uuid /*robot*/>` — 취소 답(`apply` 의 취소 처리)에서 태스크를 `Pending` 으로 되돌리고 결속을
  푼다. 돌아가기 취소(`reroute_cancels`)와 같은 자리에서 갈라진다(돌아가기는 결속을 유지한다).
- 지명 여부 = 주문 스펙의 로봇 이름(`OrderSpec` 지명 · `mission_robot` 을 접수 때 묶는 곳 7366 부근).
