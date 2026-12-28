# P16 무언정지 점검 — 설비 이재 실패 원인별 알람 (#310)

- 기준: develop `87e8172f` · 정적 읽기(시험 미실행) · 조사 = 분석 에이전트 · 핵심 갈래(M2 · M3)는 메인이 코드로 다시 확인(`core/probe-handshake/src/executor.rs:1049`–`:1052` · `:1085`–`:1100`).
- 원칙: [domain_principles.md](../domain_principles.md) §P16 — 로봇이 서거나 기다리거나 되돌아가는 갈래마다 「절차가 정한 상태인가」 → 아니면 그때 알람 · 등급이 처리 · 해제 증거로 내림(ADR-079 Am.10).
- 낱말: **사건** = 서지 않는 일회성 기록(`AlarmNoted`) · **보류** = 관제 `order_payload_held`(Warning · 서 있음) · **짐 판정** = 실패 순간 실행기가 보고하는 `payload` 칸(`executor.rs:599`–`:607`)을 관제 `judge_handshake`(`servers/fleet/src/payload_hold.rs:409`–`:436`)가 읽은 결과. 관제 처분은 원인보다 짐 판정으로 갈린다.
- 관제는 실패를 받아도 재시도 · 다른 로봇 배정을 하지 않는다(실패한 태스크는 다시 내지 않음 · 미션은 보류 또는 실패 · `fleet_core.rs:7559`–`:7618`). 재시도는 로봇 실행기의 `retries` 뿐이다.

## 0. Master 교정 (#310) 과 권고안 — 아래 §1 – §4 보다 우선

**교정** — ① PIO 로 이재하면 무언정지는 없다: 단계마다 시한이 있어 반드시 끝난다 → **M1 철회**(로봇은 서지 않고 물러나 실패를 보고한다). ② **PIO 타임아웃은 그 자체가 알람**이다 — 흐름 = 타임아웃 → 그 단계의 알람 → 등급대로 로봇 처리 → 이벤트로 오류 보고. ADR-079 Am.10 의 「이벤트로」는 셋째 고리이고, 지금 코드에 빠진 것은 첫 고리(알람을 세우는 일)다. 뒤집을 결정은 없다. ③ **주행 실패(경로 이탈 · 기대 각도 초과)는 주행 실패 알람.** ④ 물러나다 PIO 가 끝나기 전에 시한이 넘으면 그것도 PIO 타임아웃. ⑤ **알람은 여럿이 함께 설 수 있고(원인은 하나), 보고는 선 알람을 모두 싣는다.** ⑥ 단계마다 코드가 다르다 · 없으면 만든다.
→ M2(이재 뒤 도크 안 `Halted`) = 그 단계의 PIO 타임아웃 알람 · M3(물러남 실패) = 주행 실패 알람 + PIO 타임아웃 알람.

**지금 코드** — `PIO_TIMEOUT` = 「Never raised」(`core/probe-robot/src/alarm.rs:281`) · 단계 시한은 실행기가 재고(`executor.rs:723`–`:731`) 실패 보고에 `stage` · `cause` · `phase` · `payload` 를 싣는다 · 주행 실패 = `NavigationFailed { PathFault }` 이벤트뿐(`core/probe-robot/src/runtime.rs:178` · `LegFault` = `Kinematics` · `NoTurn`(출발 헤딩 틀어짐 · 회전 금지) · `Missed`(정밀 구간 끝에서 선 · 헤딩 허용 밖)) · 주행 중 이탈 감시는 찾지 못함(선까지 거리는 계산된다 · `path_follower.rs:189`) · 규약 단계 수 상한 없음 · 알람 보고(비트맵 → 관제 집합 대조)는 여럿을 싣는다.

**권고안 — Master 「권고대로」(#310) · 정본 = ADR-085 §#310 보강 · 작업 = [TASK-222](../../04_implementation/tasks/TASK-222.md)** · J1 – J4(§2)는 이 결정으로 다음처럼 정리된다: J1 = 설비 ERROR 표시와 무관하게 로봇 단계 알람이 선다 · J3 = pause 시작 즉시 `EQUIPMENT_PAUSED` Caution · 상한(기본 300 s 잠정 · 포트 덮어쓰기) 넘으면 그 단계 PIO 타임아웃(Master 「권고대로」 · TASK-222 S11 · S7) · J2 = T2 와 맞춤(`PAYLOAD_ABSENT_AT_PORT` Warning · Master 「권고대로」 · TASK-222 S10) · J4 = T5 를 충전에(`PIO_TIMEOUT_CHARGE_NN` Emergency · 사람 리셋 · 따로 알람 없음) + 관제 문구 `held`(`f319de90`) · Master 「권고대로」

| # | 정할 것 | 권고 | 근거 |
|---|---|---|---|
| T1 | 코드 모양 | 방향 × 단계 번호 — `PIO_TIMEOUT_RECEIVE_00` … · `PIO_TIMEOUT_DELIVER_00` … · `PIO_TIMEOUT_CHARGE_00` … 각 16 개(00 – 15) + **규약 검증에 단계 수 상한 16**(Solution 저장 때 거절) · 번호 = 실패 보고의 `stage` 와 같은 수 · 옛 `PIO_TIMEOUT` 은 이름만 남김(재사용 금지) | 코드 수보다 긴 규약은 다른 알람으로 넘치므로 상한 검증으로 막음 · 표준 표는 11 단계(0 – 10). 갈래가 있는 규약의 번호 매기기는 ADR 에서 정함 |
| T2 | 이재 전 · 진입 노드에서 시한(도킹 전 단계 · 물러남을 마친 뒤) | **Warning** · 해제 = 로봇이 진입 노드에서 ALL_OFF 를 마침(안전 상태의 관측 증거) · 지금 절차(물러남 · ALL_OFF · 재시도 기본 0) 유지 | 해제를 시간이 아니라 관측으로 · 로봇은 도크 밖 |
| T3 | 이재 전 · 도크 안에서 시한 | 같은 코드 · 물러남 성공 → T2 처럼 해제 · **물러남 실패 → 주행 실패 알람(T7)이 함께 서고 타임아웃 알람은 해제 증거가 없어 남음 → 사람 리셋** | 교정 ④ ⑤ · M3 가 여기서 닫힌다 |
| T4 | 이재 중 시한 | 그 단계 코드(Emergency) **와** 지금의 `PIO_TRANSFER_FAULT`(Emergency · 전송 중 표시가 내려갈 때까지) 둘 다 · 사람 리셋 | 교정 ⑤ — 원인(시한)과 상태(짐이 움직이는 중)가 따로 선다 |
| T5 | 이재 뒤 · 도크 안 시한(완료 · 언도킹 허가 단계) | **Emergency · 사람 리셋** · 그 자리 정지(신호선을 든 채라 설비가 라이트 커튼을 뮤트했을 수 있다) | M2 가 여기서 닫힌다 |
| T6 | 이재 뒤 · 진입 노드 시한(언도킹 뒤 마지막 해제 단계) | **Warning** · 해제 = ALL_OFF 를 마침 · 짐은 이미 넘어감 | 로봇은 도크 밖 · 다음 일은 받는다 |
| T7 | 주행 실패 알람 | `PATH_LEG_UNDRIVABLE`(`Kinematics` · `NoTurn`) · `PRECISE_LEG_MISSED`(`Missed`) — **Emergency · 사람 리셋** + **주행 중 이탈 감시 신설**(선까지 거리 · 헤딩 오차가 모델 설정 문턱을 넘으면 `PATH_DEVIATION` · Emergency) | 교정 ③ |
| T8 | 충전 | 같은 코드 체계(T1) · 충전 중 단계는 시한 없음 또는 큰 값(짧은 시한이 붙으면 충전 중에 선다) | 충전기 표는 아직 초안 |

- 구현 몫: T1 – T8 의 알람을 세우는 자리 · 이탈 감시 = **Pulse**(실행기 · 런타임 · 카탈로그) · 단계 수 상한 검증 = **메인**(Solution 규약 검증 · 편집기) · 콘솔 번역 = 메인(B20 묶음과 함께).
- 기록: ADR-085 D7 · D9 의 보강(타임아웃 = 단계 알람 + 실패 보고) · ADR-079 카탈로그 · `design_decisions_direct_comm_profile.md` §타임아웃 의 「초과 시 거동」(아직 옛 「5 초 자동 리셋 · 재시도 · 원천 Control」)을 함께 고친다.

## 1. 무언정지 (알람 없이 의도되지 않게 섬 · 되돌아감) — §0 으로 대체됨(M1 철회 · M2 · M3 = T5 · T3)

| 기호 | 갈래 | 지금 | 처방 권고 |
|---|---|---|---|
| **M1** | PIO **받기 · 이재 전** · 짐 판정 = 설비 — `EquipmentDelay` · `PoseTolerance` · `Interlock` · `DirectionMismatch` · `RobotAction` · ALL_OFF 시한 | 로봇은 진입 노드로 물러나 실패 → 관제는 짐 없음 판정 → 주문 실패 + `order_failed` **사건만**. 로봇은 곧 다른 일을 받고, 같은 포트로 가는 다음 주문도 같은 실패를 되풀이할 수 있다 | **(a) 설비 쪽 원인**(`EquipmentDelay` · `Interlock` · `DirectionMismatch` · ALL_OFF 시한) = **관제 포트 알람** Warning · source = 포트 · params = 원인 · 단계 · 해제 = 같은 포트의 다음 받기 · 놓기가 정상 완료. 선례 = 충전기 `robot_charge_failed`(`fleet_core.rs:753` · `:5100`–`:5117` · 다음 충전 완료로 해제)를 받기 · 놓기 포트로 넓힘. **(b) 로봇 쪽 원인** = 로봇 알람 — `PoseTolerance` → 도킹 자세 허용 밖 Warning · 해제 = 다음 도킹이 허용 안 · `RobotAction` 중 이재 장치 고장 → 장치가 `Error` 인 동안 서는 알람(카탈로그에 이재 장치 고장 코드 없음 · 등급 = Master) |
| **M2** | PIO **놓기 · 이재 뒤 · 로봇이 도크 안** — `NoSignal` · `EquipmentDelay`(완료 · 언도킹 허가 단계) · `Interlock` · `RobotAction`(언도킹 주행 실패) | 실행기 `Halted`(`executor.rs:1049`–`:1052`) — 신호선을 든 채 도크 안에 서고 사건 · 알람 없음. 관제는 짐 = 설비라 보류하지 않고 주문 실패 + 사건만(ADR-085 §#261 ①) · 시험 주석도 「도킹한 채 서 있을 수 있다」(`fleet_core.rs:17479`–`:17482`). 작업 수락은 축 · 알람만 보아(`fleet_link.rs:470`–`:474`) 새 작업을 받을 수 있다 | **로봇 알람 「핸드셰이크가 도크 안에서 멈춤」** · **Emergency + 현장 Reset**(선례 `PIO_TRANSFER_FAULT` — 신호선을 든 채라 설비가 라이트 커튼을 뮤트했을 수 있어 주행하면 안 됨) · 자리 = 실행기 `halt` 공통 → `port_work` 명령 플래그 → `report_work_fault`(`LIFT_HEIGHT_NOT_REACHED` 와 같은 길) |
| **M3** | **이재 전 물러남 실패**(물러남 주행 실패 · `retreat_timeout` 초과 · 어느 원인이든) | `Halted`(`executor.rs:1085`–`:1100`) — 도크 안이나 중간에 선을 든 채 서고 알람 없음. 받기 · 짐 = 설비면 M1 처럼 사건만 · 보류되는 갈래는 보류 알람이 섬 | M2 와 같은 코드 · 자리(실행기 `halt` 공통) |

- PIO 받기 · 놓기의 `NoSignal`(이재 전)은 무언정지가 **아니다** — 선이 모두 꺼져 짐 판정이 「모름」 · 「로봇」이 되어 보류 알람이 선다(뜻이 설비가 아니라 짐이라는 점은 §3 ①).

## 2. 판단 필요 (현장 · 설비 사실 또는 Master 결정)

| 기호 | 갈래 | 물을 것 |
|---|---|---|
| **J1** | `Interlock` · `DirectionMismatch`(M1 안) | 설비가 자기 ERROR 를 경광등 · 설비 패널 · 상위 MES 에 스스로 띄우는가 — 띄운다면 관제 포트 알람은 「같은 포트 반복」 표시로 충분할 수 있다 |
| **J2** | 신호 없는 받기 · `PayloadAbsent`(진입 전 · 들기 전) | ADR-085 N2(#305 승인)는 「사건 기록만」. 상위가 「짐 있음」이라 했는데 없는 것이 의도되지 않은 상태인가 — N2 유지 / M1(a) 포트 알람에 넣음. 들기 전 갈래는 리뷰 002 R3 과 겹침 |
| **J3** | 설비 일시정지 신호(`executor.rs:716`–`:722`) | 설비가 pause 를 들고 있는 동안 단계 시계가 멈춰 상한 없이 기다린다 · 알람 없음. 현장에서 설비 pause 가 얼마나 길 수 있는가 · 상한 + 알람(Caution 「설비 일시정지 중」 등)이 필요한가 |
| **J4** | 충전 · 분리 뒤 실패(충전기가 놓아주지 않음 · `executor.rs:1023`–`:1028` · `port_work.rs:1471`) | 사람이 자동을 풀 때까지 충전기에 붙들리는데 로봇 알람 없음 · 관제 `robot_charge_failed` 는 서 있지만 뜻(30 s 뒤 다시 보냄)이 실제(사람이 올 때까지 정지)와 다르다. 이 알람으로 충분한가 · 로봇 쪽 「충전기에 붙들림」이 필요한가 |

## 3. 곁가지 (P16 밖 · 결함 후보)

1. **로봇 센서가 비었다고 읽어도 짐 판정이 「모름」** — `executor.rs:599`–`:607` 은 `own_load = Some(false)` 여도 링크가 끊겼거나 자재 비트가 0 이면 「모름」. 그래서 PIO 받기 `NoSignal` · NONE 받기 `RobotAction` · `PoseTolerance` 는 짐이 움직인 적 없고 로봇이 비었는데도 보류된다(로봇이 다른 일을 못 받음 · 사람 정리). 시험 미확인.
2. **`Halted` 뒤 정리 주체 미확인** — `run` 은 마지막 PIO 명령 · 전송 중 표시를 둔 채 돌아온다(`port_work.rs:1483`–`:1487`). 누가 선을 내리고 `set_transferring(false)` 를 하는지 · 다음 이동 주문이 선을 든 채 도크를 빠져나가는지 찾지 못했다 — M2 · M3 처방과 함께 본다.

## 4. 전체 표

열 = ① 원인 · 단계 · 갈래 / ② 코드 자리 / ③ 로봇 처리 · 절차 상태인가 / ④ 그때 서 있는 알람(로봇 · 관제) / ⑤ 등급 → 처리 / ⑥ 해제 증거 / ⑦ 판정

**PIO 갈래**

| ① | ② | ③ | ④ | ⑤ | ⑥ | ⑦ |
|---|---|---|---|---|---|---|
| NoSignal · 이전 · 연결 단계(링크 못 잡음) | `executor.rs:663`–`:668` | 진입 노드에서 바로 끝남 · 움직인 적 없음 · `retries` 무시 · 연결 대기 자체는 절차 | 로봇: PIO 모듈이 멈췄을 때만 `PIO_DEVICE_COMM_LOSS` · 관제: 받기 = 모름 → 보류 / 놓기 = 로봇 → 보류 | 로봇 Warning = 감속 · 보류 Warning = 다른 일 안 줌 | 모듈 통신 회복 / 보류 정리 · 재개(사람) | 아님(보류) |
| NoSignal · 이전 · 단계 시한(선 모두 꺼짐) | `:723`–`:731` → `:1054`–`:1071` | 물러남 → ALL_OFF → 재시도(도킹 뒤 단계 ∧ `at_start`) 또는 실패 · 받기는 자재 비트가 꺼져 재시도가 사실상 안 됨(읽기로만) | 로봇: 없음 · 관제: 보류 | 보류 Warning | 사람 | 아님(보류) |
| EquipmentDelay · 이전 | `:727` → `:1054` | 물러남 · 재시도 가능 | 로봇: 없음 · 관제: 받기 = 설비 → `order_failed` **사건** / 놓기 = 로봇 → 보류 | — | — | 받기 **M1** · 놓기 아님 |
| PoseTolerance · 이전 | `port_work.rs:860`–`:861` → `executor.rs:780` | 물러남 · 재시도 가능 | 같음 | — | (후보) 다음 도킹이 허용 안 | 받기 **M1(b)** |
| Interlock · 이전 | `executor.rs:697`–`:698` | 물러남 · 재시도 없음 | 같음 | — | — | 받기 **M1** + J1 |
| DirectionMismatch · 이전 | `:753`–`:759` | 물러남 · 재시도 없음 | 같음 | — | — | 받기 **M1** + J1 |
| RobotAction · 이전 | 주행 `port_work.rs:612` · `:623` · `:843` · `:869` · `:924` · 이재 장치 `:972` · `:981` · `:1010` · 컨택터 `executor.rs:711`–`:712` | 물러남 · 재시도 없음 | 로봇: 이재 장치 코드 없음(경로 쪽 원인 알람은 미확인) · 관제: 받기 = 설비 → 사건 / 놓기 → 보류 | — | (후보) 장치 Clear → Idle | 받기 **M1(b)** |
| 물러남 실패 · 이전(어느 원인이든) | `:1085`–`:1100` | `Halted` · 도크 안이나 중간 · 선 유지 | 로봇: 없음 · 관제: 짐 판정대로 | — | — | **M3** |
| ALL_OFF 시한 · 이전 | `:1148` | 진입 노드에서 끝남 | 원래 원인 · 짐 판정대로 | — | — | 받기 · 설비 = **M1** |
| 이재 중(NoSignal · EquipmentDelay · Interlock · RobotAction) | `:1044`–`:1048` → `port_work.rs:554` → `:1524` → `safety_thread.rs:1052`–`:1066` | `Halted` · 비상정지 | 로봇: `PIO_TRANSFER_FAULT` Emergency(전송 중 표시가 내려갈 때까지 · 그동안 리셋 거부) · 관제: 모름 → 보류 | Emergency = 정지 · 래치 | 사람 짐 정리 + 전송 중 표시 내림(누가 내리는지 미확인) | 아님 |
| LiftHeight · 이전(진입 링크 · 진입 노드 대기 상한) | `port_work.rs:883` · `:957` → `executor.rs:1040` | 그 자리 정지(ADR-094 D5 · D6) | 로봇: `LIFT_HEIGHT_NOT_REACHED` Critical · 관제: 받기 = 설비 → 사건 | Critical = 재시작 전까지 정지 | 재시작(ADR-079 Am.11) | 아님 |
| LiftHeight · 이재 중 | `port_work.rs:1002` → `executor.rs:1040` | 그 자리 정지 · halt 가 먼저라 `PIO_TRANSFER_FAULT` 는 실패 사건으로 서지 않음(링크가 끊기면 섬) | 로봇 LIFT Critical · 관제 → 보류 | Critical | 재시작 | 아님 |
| 이재 뒤 · 도크 안 | `executor.rs:1049`–`:1052` | `Halted` · 선 유지 · 작업 수락 막히지 않음 | 로봇: 없음 · 관제: 받기 = 로봇 → 보류 / **놓기 = 설비 → 사건만** | — | — | 놓기 **M2** · 받기 아님 |
| 이재 뒤 · 진입 노드 | `:1053` | 진입 노드에서 끝남 | 놓기 = 설비 → 사건 | — | — | 영향 작음 · M1 처방에 함께 |
| LoadMismatch · PIO | `port_work.rs:1004`–`:1010` | 생기지 않음(신호가 있으면 `Blocked` = RobotAction) | — | — | — | 해당 없음 |
| PayloadAbsent · PlaceOccupied · PIO | `:723`–`:726` | 생기지 않음(신호 있는 포트는 `judge` = Go) | — | — | — | 해당 없음 |

**신호 없는 갈래(NONE)** — 설비가 늘 「연결 · 신호 0」이라 NoSignal · EquipmentDelay · Interlock · DirectionMismatch 는 생기지 않는다(`executor.rs:520`–`:525` · 시한 → RobotAction `:724`–`:725`).

| ① | ② | ③ | ④ | ⑤ | ⑥ | ⑦ |
|---|---|---|---|---|---|---|
| PayloadAbsent · 이전 · 진입 전 | `port_work.rs:740` → `executor.rs:770`–`:780` | 진입 노드에 남음 | 로봇: 없음 · 관제: 받기 = 짐 없음 → 사건 | — | (후보) 같은 포트 다음 받기가 짐을 찾음 | **J2** |
| PayloadAbsent · 이전 · 들기 전 | `:690`–`:693` → `executor.rs:700`–`:708` | 들지 않고 물러남 | 같음 | — | — | J2 · 리뷰 002 R3 |
| PlaceOccupied · 이전 · 진입 전 | `:741` | 진입 노드에 남음 | 관제: 놓기 = 로봇 → 보류 | 보류 Warning | 사람 | 아님 |
| RobotAction · PoseTolerance · 이전(센서가 판단 못 함 `:745` 포함) | 위와 같음 | 물러남 | 로봇: 센서가 오래 침묵할 때만 `PAYLOAD_SENSOR_COMM_LOSS` · 관제: 받기 = 모름 → 보류 / 놓기 = 로봇 → 보류 | 보류 Warning | 사람 | 아님 · §3 ① |
| 이재 중(RobotAction) | `executor.rs:1044` → `port_work.rs:551`–`:552` | `Halted` | 로봇: `TRANSFER_LOAD_MISMATCH` Critical · 관제 → 보류 | Critical | 사람 리셋 + 재시작 | 아님 · 리뷰 002 R3 |
| LoadMismatch · 이재 뒤 | `port_work.rs:1006`–`:1008` → `executor.rs:1040` | 그 자리 정지 | 로봇 `TRANSFER_LOAD_MISMATCH` Critical · 관제 → 보류 | Critical | 재시작 | 아님 |
| 이재 뒤 · 도크 안(언도킹 실패) | `:1049` | `Halted` | 관제: 받기 = 로봇 → 보류 / 놓기 = 모름 → 보류 | 보류 Warning | 사람 | 아님 · M2 코드가 생기면 함께 |
| LiftHeight(이전 · 이재 중) | PIO 와 같음 | 그 자리 정지 | LIFT Critical | Critical | 재시작 | 아님 |
| 물러남 실패 | `:1085`–`:1100` | `Halted` | 대부분 보류 | 보류 Warning | 사람 | 아님 · 로봇 쪽 정지 장치 없음(M3 처방 공통) |

**충전 갈래**(방향 없음 · PIO)

| ① | ② | ③ | ④ | ⑤ | ⑥ | ⑦ |
|---|---|---|---|---|---|---|
| 접점 전 · 모든 원인 | PIO 이전 행들 | 물러남 | 관제 `robot_charge_failed` 서 있음(충전량에 따라 등급이 오름) | Warning – Emergency 사다리 · 30 s 뒤 다시 보냄 | 다음 충전 완료 | 아님 |
| 접점 뒤 · 분리 전 실패 | `executor.rs:1021`–`:1032` | 정상 꼬리(분리 → 해제 → 이탈) | 같음 | 같음 | 같음 | 아님 |
| 분리 뒤 실패 · 충전기가 놓아주지 않음 | `:1023`–`:1028` · `port_work.rs:1471` | 사람이 자동을 풀 때까지 붙들림 | 관제 `robot_charge_failed`(뜻이 다름) · 로봇: 없음 | 사다리 | 다음 충전 완료 | **J4** |
| 컨택터가 열리지 않음 | `executor.rs:983`–`:985` | `Halted` | 로봇 `INTERLOCK_CHARGE_CONTACTOR_CONDUCTING` Emergency + 관제 `robot_charge_failed` | Emergency | 리셋 | 아님 |
| MovedOff · 이재 중 | `executor.rs:937`–`:940` · `port_work.rs:466`–`:473` | 주행 없이 끝남 · 사람이 수동으로 잡음 | 관제 `robot_pulled_off_charger` = 사건 | — | — | 아님(사람이 의도한 조작) |

**기타**

| ① | ② | ③ | ④ | ⑤ | ⑥ | ⑦ |
|---|---|---|---|---|---|---|
| 설비 pause 무기한 | `executor.rs:716`–`:722` | 단계 시계가 멈춘 채 대기 | 없음 | — | — | **J3** |
| 원인 없음(`cause: None`) | conduit `equipment.rs:181` | 로봇은 늘 원인을 적음 · None 은 옛 관제가 새 원인을 읽을 때만 | 관제 처분은 짐 판정으로 같음 · cause 로 가르는 갈래만 못 탐 | — | — | 로봇 쪽은 해당 원인 행 그대로 |

## 5. 확인하지 못한 것

- 이재 장치 `Error` · 경로 실패(`NavigationFailed`) 때 다른 원천이 알람을 세우는지(카탈로그에는 코드 없음).
- 관제가 도크 안 `Halted` 로봇(M2 · M3)에 다음 경로를 어떻게 주는지 · 충전기에 붙들린 상태가 관제에 보고되는지.
- PIO 받기 `NoSignal` 의 재시도가 사실상 안 된다는 점은 읽기로만.
