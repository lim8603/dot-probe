# 설계 노트 — 오더 기한 축 (TASK-066 슬라이스 ③-a, deadline tracer)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-050. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> ADR-033 슬라이스 ③ 중 **deadline tracer** 부분. 알람(B20 `OrderFailed→Alarm`)은 ③-b 로 분리(Master #159).
> 실사 지도 = 세션로그 #159 · Explore 정찰. 정본 착수 전 **구조 + 결정 포인트** 합의용.

---

## 1. 무엇을 세우나 (한 줄)

**페이로드 기준정보의 「최대 노출 시간」을 넘긴 오더는 `DeadlineExceeded` 로 종결되고, 그 사실이
관제·상위(order-sim 대조)까지 흐른다.** 도착 시각의 권위는 Fleet 틱이 갖는다(포트 계약 — #122).

---

## 2. 컴포넌트 흐름 (선례 = InitFleet 기준정보 배선)

```mermaid
sequenceDiagram
    participant P as solution: payloads<br/>(기준정보 0007)
    participant IF as InitFleet<br/>(세계·로봇 기준정보 채널)
    participant FC as fleet core<br/>(sans-IO, ADR-015)
    participant HP as HostInterfacePort<br/>(report_status)
    participant OS as order-sim<br/>(대조/최근 발행)

    P->>IF: max_exposure_secs (신규 컬럼)
    IF->>FC: payload_deadlines: Map<payload_type, secs>
    Note over FC: intake: 오더 도착 시각 + max_exposure<br/>→ order.deadline_ms 스탬프 (Transport 만)
    loop 매 틱 finish_tick
        FC->>FC: now > deadline_ms & 미종결?<br/>→ OrderState::DeadlineExceeded<br/>+ 연결 미션 실패
        FC->>HP: OrderStatusReport{ state: DeadlineExceeded }
        HP->>OS: OrderProgress::DeadlineExceeded
        Note over OS: tally.deadline_exceeded += 1<br/>(Failed 와 별개 종결)
    end
    Note over FC: OrderFailed→Alarm 발행은 ③-b (B20)
```

## 3. 선례 대응 (새 방향 없음)

| 새로 세우는 것 | 이미 있는 선례 | 근거 |
|---|---|---|
| `payloads.max_exposure_secs` | `payloads` 테이블 CRUD (0007, entities/payloads.rs) | 기준정보에 컬럼 하나 |
| InitFleet 로 deadline 맵 전달 | 세계·로봇 기준정보가 이미 InitFleet 로 온다 (`JobTemplate` 도 같은 자리) | 새 방향 불요 |
| `OrderState::DeadlineExceeded` | `Failed` 전이 (order.rs:515~573) 미러 | is_terminal/name/can_transition_to 확장 |
| `HostOrderState` += 변형 | `:265` 주석이 이미 "deadline axis 슬라이스 ③" 예고, `#[non_exhaustive]` | 예고된 확장점 |
| `OrderProgress` += 변형 + 대조 카운터 | `Failed`/`Rejected` 종결 카운터 (lib.rs:732) | 대조가 별개로 세야 함 |
| proto `OrderState` += `ORDER_DEADLINE_EXCEEDED=7` | 기존 7값 열거 | 전선 |

## 4. 결정 포인트 (합의 필요)

| | 결정 | 안 | 근거 |
|---|---|---|---|
| **D1** | 최대 노출 시간 **출처** | ✅ **결정(#159): 페이로드 기준정보(solution payloads) → InitFleet** | ADR-033 문자 그대로 "페이로드 기준정보". 오더에 실으면 축이 틀림(메모리 `master-data-and-capability`) |
| **D2** | **"실패 보고 페이로드 위치"** | **③-a 에서 뺀다 → TASK-169 의존으로 이관** | 진실한 위치는 ADR-035 증거 사다리(미구현=TASK-169)가 있어야 나온다. tracer 가 없는 출처를 지어내면 안 됨(메모리 `declared-is-not-effective`) |
| **D3** | `DeadlineExceeded` = **독립 종결 상태** vs `Failed`+사유 | **독립 상태** | 운영 의미가 다름(미션 실패 아니라 운반물 과노출). 대조가 따로 세야 하고, ③-b 알람 등급도 갈릴 수 있음 |
| **D4** | 기한 초과가 **비행 중** 왔을 때 로봇/운반물 | **③-a: 오더 DeadlineExceeded + 연결 미션 실패까지.** 운반물 점유·잠금 귀결은 TASK-169 | 점유는 ADR-035 축. tracer 는 오더·미션 종결까지만 |

## 5. ③-a 범위 (D2 반영)

**In:** payloads 컬럼 + InitFleet 배선 + fleet core deadline 스탬프·체크 + `DeadlineExceeded` 전 계층(proto/port/order-sim) + 대조 카운터 + 실기동/단위 검증.
**Out(이관):** 실패 보고 페이로드 위치(→TASK-169) · `OrderFailed→Alarm`(→③-b, B20).

## 6. 구현 완료 (#159, 2026-08-21)

**15개 파일 · 전 계층 관통.** 선례(InitFleet 기준정보·`Failed` 전이·`intake_cancellations` 취소 sweep)를
그대로 미러했다 — 새 방향 없음.

| 계층 | 무엇 |
|---|---|
| 전선 | `proto/order.proto` `ORDER_DEADLINE_EXCEEDED=7` · `proto/fleet.proto` `InitFleetRequest.payloads` + `PayloadDeadline` |
| 포트 | `HostOrderState::DeadlineExceeded`(예고된 확장점) |
| 기준정보 | solution 마이그레이션 **0037**(`payloads.max_exposure_secs`, NULL=제한없음·CHECK>0) + entity + `fleet_client::payload_deadline_configs` → InitFleet |
| fleet 코어 | 신규 `payload_deadlines.rs`(TemplateRegistry 미러) · `FleetCore.payload_deadlines` + `set_payload_deadlines` · `submit_order` 가 접수 시각+노출로 `order_deadline` 스탬프 · `OrderRecord.deadline_ms` + `OrderManager::overdue`/`expire` · **`expire_overdue_orders()`** 를 `begin_tick` 에서 `intake_cancellations` 옆에 — 만료→`DeadlineExceeded`+연결 미션 취소(인터럽트)+상위 보고 |
| serve | `proto_order_state` 명시 arm · `ServerCommand::SetPayloadDeadlines` + `sync_payload_deadlines` + `payloads_from_configs` + `init_fleet` 배선 · runtime forward |
| order-sim | `OrderProgress::DeadlineExceeded` + `Tally.deadline_exceeded`(실패와 별개) + `progress()` 매핑 |

**판정 = `ProbeEvent` 는 `OrderFailed`("deadline exceeded"), 정밀 상태는 fanout 행·상위 보고가 진다** —
`PartiallyCompleted` 와 같은 비대칭(ProbeEvent 조 coarse, wire precise). 알람 배선은 ③-b.

**검증**: fleet lib **220** 그린(신규 = fleet_core deadline 4 · order 3 · order_manager 3 · payload_deadlines 3) ·
order-sim **56** 그린(신규 tally 1) · workspace check · clippy/fmt 0.

**이월(게이트)**:
- ⚠ **solution DB 왕복 + 실 3프로세스 InitFleet 전달 미실시**(도커 미기동) → **TASK-067** 게이트(④-c/④-d 와 같은 자리).
- **order-sim 대조 뷰**(`orderSimTypes.ts` union + `Tally` + 라벨 ko/en/zh + 분포 행)에 `deadline_exceeded` 추가 → **프론트 뷰 슬라이스**(현재는 백엔드 tracer라 화면 미반영).
- **실패 보고 페이로드 위치**(D2) → **TASK-169**(ADR-035 증거 사다리).
- ~~**`OrderFailed→Alarm`**(B20) → **③-b**~~ **✅ ③-b Done (#159, [ADR-050](../adrs/ADR-050_Order_Alarms_Are_Events.md))** — 오더 알람=이벤트(`AlarmRaised`), 기한 초과=Danger·실패=Warning, 관제 알람 칩 표시. AlarmManager·상시 활성 패널은 로봇 fault 축 B20 으로.
