# TASK-253 S0 — 관제 재시작 때 잃는 판정 상태: 무엇을 어디에 남기나

> 상태: **S1 구현됨(#480)** — ADR-051 Am.5 로 승격. 근거 조사 = 세션 로그 #470 「재시작 때 잃는 것」 · [TASK-253](../../04_implementation/tasks/TASK-253.md) §2.
>
> **구현에서 안과 달라진 것(#480)**: 마이그레이션 번호 = 0019(0018 은 그 사이 다른 표가 씀) · A3 · A4 의 복원분은 로봇이 다시 붙기 전 「현장에서 빠진 로봇」으로 오판하지 않게 **인계 뒤 클레임 창**까지 기다림(안에 없던 상한) · A3 의 복원분은 재시작 뒤 첫 안정 보고로 정산(새 세션에는 미안정 표본이 없음 = 리뷰 R2 와 같은 기제) · B2 는 로봇 기준 줄에 문 목록(알람 인자의 로봇) · 관제 이동의 경로는 복원 때 로봇 위치를 몰라 보관했다가 그 이동을 보고할 때 되살림 · 디스패치와 커밋 사이 창은 수용(무언 아님).

## 1. 원칙

재시작 뒤 판정에 쓰는 사실은 셋 중 하나에서 돌아와야 한다.

| 출처 | 무엇 | 지금 |
|---|---|---|
| ① 로봇 보고 | 로봇이 **말할 수 있는** 실행 사실 — 하는 작업 · 끝낸 작업 · 위치 · 진행 · 짐 | ADR-051 · ADR-052(conduit = 결속을 보고로 되찾음) |
| ② Solution 인계 | 기준정보 · 현장 옵션 · 월드 | ADR-039 |
| ③ 관제 원장 | **관제가 정한 사실** — 주문 · 미션 · 접수 때의 지명 · 관제 자신이 보낸 이동 · 응답을 기다리는 판정 | 주문 · 미션 · FleetPersist 로봇의 결속뿐 |

빈틈은 모두 ③이다: 「로봇이 말할 수 있다」는 전제로 원장에서 뺀 것 가운데 **로봇이 말할 수 없는 것**(시작 전 지명 · 관제 자신의 이동이라는 사실 · 취소의 뜻)이 섞여 있었다.

## 2. 무엇을 어디에

### 2-1. 주문에 딸린 것 → `ledger.orders.bindings` jsonb 에 칸 추가 (마이그레이션 없음)

- **A1 지명** — `bindings.named = {mission_id: robot}`. 접수 때 정한 지명(주문의 `robot` · SW 업데이트 주차 · 대기 미션의 결속)은 **로봇 채널과 무관하게** 쓴다(스스로 되찾는 로봇 필터 밖). 복원 = `mission_robot` + `named_missions` 를 함께 채운다. 옛 행(칸 없음) = 지금과 같음.
- **B1 `endings`** — `bindings.endings = {mission_id: Ending}`(먼저 끝난 미션의 사유 · 짐 위치 · 설비 실패). 주문이 끝나면 행과 함께 닫힌다.

### 2-2. 주문 밖 관제 상태 → 새 표 `ledger.fleet_state` (마이그레이션 0018)

```text
ledger.fleet_state(
  robot_id   uuid  NOT NULL,      -- 로봇마다 한 줄 묶음
  kind       text  NOT NULL,      -- own_move | unanswered | unheard_way | cancel_mark | door_open | charge_memory
  body       jsonb NOT NULL,
  updated_at timestamptz NOT NULL DEFAULT now(),
  PRIMARY KEY (robot_id, kind)
)
```

- **A2 관제 자신의 이동** `own_move` = `{task, kind: charge_nav|charge|park|wait|rejoin, node, charger?, giving_way_task?, route}`. 복원 = 해당 맵(`charge_assignments` · `park_moves` · `wait_moves` · `rejoin_moves` · `giving_way`)에 다시 넣고 `is_own_task` 가 참 → `robot_task_mismatch` · Hold 없음 · **`restore_routes` 대상에 관제 자신의 이동을 넣는다**(경로를 다시 세워 교통이 그 구간을 쥠). 충전 배정은 충전기 플러그인 예약과 맞물리므로 복원 때 충전기 상태와 대조(미확인 항목 — S1 에서 플러그인 쪽을 본다).
- **A3 `unanswered`** = `{task, sent_at_wall}` — 복원 = 그 로봇 몫으로 다시 잡고 첫 보고로 판정(TASK-251 A2 그대로).
- **A4 `unheard_way`** = `{task, route, until}` — 복원 = 점유를 다시 잡고, 다시 들리면 지금처럼 판정.
- **A5 `cancel_mark`** = `{task, why: take_back|reroute|yield, keep_off?, node?}` — 복원 = 해당 맵. 취소 응답을 보통 실패로 읽지 않는다.
- **B2 `door_open`** = `{door_id, task, since}` — 복원 = 알람을 다시 세운다(사람 확인 = `door_closures` 로 지움 · 지금과 같음).
- **B3 `charge_memory`** = `{stopped?, failed?, soc_jump?}` — ADR-085 #281 은 「잃어도 된다」로 수용했다. **수용을 뒤집는 근거** = 고장 충전기로 곧바로 다시 보냄(같은 고장 반복 · 알람 소실) → 남긴다. 값이 작아 비용이 거의 없다.

C(효율 · 사소)는 남기지 않는다 — 잃어도 한 번 더 시도하고 다시 적히며 판정이 틀리지 않는다(`door_detours` · `reroutes` · `task_doors` · `trip_left` · `handed` · `changed_at` · `stood_in_the_way` · `rejoin_refused`). `task_doors` 의 거짓 `ended_kept` 만 S2 에서 비용을 보고 고른다.

### 2-3. 쓰는 때

- 주문 행: 지금 그대로(바뀐 주문만 틱 뒤 한 번).
- `fleet_state`: 틱 끝에 **바뀐 (robot, kind) 만** upsert · 사라진 것은 delete. 코어가 `fleet_state_rows()` 로 지금 값을 내고, 러너가 직전 값과 비교해 차이만 쓴다(주문 행 쓰기와 같은 길 · 틱 밖 비동기). 200 대 판 기준 틱당 바뀌는 줄은 수 개 — 부하는 무시할 만함(S1 에서 판 하나로 확인).
- 쓰기 실패는 주문 행 쓰기와 같은 알람 · 재시도 규칙.

## 3. 대안과 기각

- **로봇이 관제 이동을 보고에 표시**(작업 종류 · 「관제 이동」 표지) — 로봇 계약 변경 · VDA5050 로봇은 못 함 · 취소의 뜻 · 지명은 여전히 원장이 필요 → 기각(부분 보조로만 가능).
- **스냅숏 한 덩어리(코어 전체 직렬화)** — 매 틱 큰 쓰기 · 필드가 늘 때마다 형식이 깨짐 · 「다시 만들어지는 것」까지 저장해 재시작 뒤 낡은 값을 믿게 됨 → 기각.
- **A2 를 「모르는 작업 = 멈추게 하고 경고만」으로 완화** — 로봇이 이미 받은 구간을 교통이 모르는 안전 빈틈은 그대로 → 기각.

## 4. 시험 (S1 — 고치기 전 빨강)

- `ledger_restart.rs`: A1 = 실지명 이동 · 외부 지명 칸 변형 · conduit 로봇(스스로 되찾는) + 비지명 대조군 · A2 = 충전 이동 중 · 대기 노드 이동 중 · 양보 이동 중 재시작 → Hold 없음 · 경로 복원 · A3 – A5 · B1 – B3 각 한 장면.
- 드릴(S3 · Pulse) = robot-sim 관제 재시작 드릴에 지명 주문 · 충전 중 · 대기 노드 이동 중 · 비켜 주기 취소 직후 장면.

## 5. 결정이 필요한 것

없음(AI 범위로 본다): 원장 표 하나 추가는 기존 원장 결정(ADR-077) 안의 일이고, 「관제가 정한 사실은 원장에」는 ADR-051 · 052 의 원칙을 빈틈까지 적용한 것이다. ADR-085 #281 의 「충전 기억 = 잃어도 됨」 수용은 위 근거로 뒤집는다(보고).
