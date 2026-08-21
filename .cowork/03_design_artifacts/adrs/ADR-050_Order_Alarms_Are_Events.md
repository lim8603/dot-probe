# ADR-050 — 오더 알람은 이벤트다 (AlarmManager 는 로봇 fault 축의 것)

## ADR ID
`ADR-050`

## 제목
오더가 실패하거나 노출 기한을 넘겼을 때 관제에 올리는 알람은 **`AlarmRaised` 이벤트 레인**으로 발행한다.
상시 활성 알람 store(`core/probe-alarm`의 `AlarmManager`)는 쓰지 않는다 — 그것은 **상시 조건인 로봇
fault 축(B20 로봇축)의 것**이다. 오더 실패는 종결하는 **이산 사실**이라 이벤트 모델이 맞다.

## 상태
**Accepted (#159)** — Master 결정("주문 실패·데드라인 초과는 관제 자체에서만이니 이벤트로 충분").
실행 완료(fleet 코어가 `OrderFailed`/`DeadlineExceeded` 에 `AlarmRaised` 발행, 관제 알람 칩에 표시).

## 날짜
2026-08-21

---

## ADR 필요성 판단

- [x] **제약**: B20(알람 발행자 부재)은 실사 결과 **「배선 부재」**였다 — `core/probe-alarm`(Alarm/AlarmManager, ~40 테스트)·`ProbeEvent::{AlarmRaised,AlarmCleared}`·관제 `EventCategory::Alarm` 표시 레인이 **전부 있으나 실발행자가 0**. ADR-033 이 `OrderFailed→Alarm` 을 **B20 첫 실발행자**로 지목했다(TASK-066 ③-b).
- [x] **번복 방지**: *"왜 이미 있는 `AlarmManager` 를 안 배선했나"* 를 반드시 묻는다. 답 = **오더 알람과 로봇 알람은 수명이 다르다**(아래 Decision). `AlarmManager` 를 오더축이 먼저 지으면 로봇 fault 축과 소유가 뒤엉킨다.
- [x] **경계**: **상시 활성 알람 패널**(`FleetUpdate.alarms` + 코어 store)과 `AlarmGrade`/`SafetyZone` 을 Fleet 계약에 올리는 **모양 결정**(등급-only vs +zone, frame vs event)은 이 ADR 밖 — **로봇 fault 축 B20**(`design_decisions_robot_state_axes.md` §6-3·§8③)의 것이다.
- [x] **계약**: 새 전선 없음 — `ProbeEvent::AlarmRaised{source, alarm_code, grade, message}` 와 `AlarmRaised→EventCategory::Alarm` wire 매핑은 이미 있다. 새 건 **fleet 코어의 발행 지점 둘 + 코드·등급 어휘**뿐.

---

## Context (맥락)

**① 두 알람은 수명이 다르다.** 로봇 fault(E-stop 활성·모터 과열)는 **상시 조건**이다 — 올라와서 해소될
때까지 서 있고, 관제는 *지금 무엇이 켜져 있는가*를 알아야 한다(활성 집합 = `AlarmManager`). 오더 실패·
기한 초과는 **이산 사실**이다 — 오더가 종결되는 순간의 한 점이고, 해소되는 상태가 아니다. Master 정리:
*"주문 실패나 데드라인 초과는 관제 자체에서만이고, 관제 자체에서만이니까 이벤트로 충분하겠네."*

**② 표시 레인은 이미 있다.** `AlarmRaised → EventCategory::Alarm`(severity=grade) 이 관제 타임라인 알람
칩으로 흐른다. `TaskFailed → Alarm 레인(severity "Critical")` 이 *"실패가 알람 줄이 된다"* 의 선례다.
단 `OrderFailed` 는 Order 레인에만 떨어져 **알람 칩에 안 보였다** — 그 한 칸이 비어 있었다.

**③ 「모양」은 아직 열려 있다.** 등급·구역을 계약에 어떤 모양으로 올릴지는 로봇 fault 축의 큰 설계다
(§8③ *"③보다 크다"*). 오더 알람은 그 결정을 **기다릴 필요가 없다** — 이벤트 한 줄에 등급 문자열만 실으면
되고, `AlarmRaised.grade` 레인이 이미 그렇게(stringly-typed, 도메인 enum 과 분리) 설계돼 있다.

---

## Decision (결정)

**D1 — 오더 알람 = `AlarmRaised` 이벤트.** fleet 코어가 `OrderFailed`(주문 lifecycle 사실)과 **나란히**
`AlarmRaised`(운영자 경보)를 발행한다. 둘은 다른 사실이라 둘 다 남긴다 — 앞은 Order 레인, 뒤는 알람 레인.

**D2 — `AlarmManager` 는 안 쓴다(오더축에서는).** 상시 활성 알람 store 는 **상시 조건인 로봇 fault 축**의
것이다. 상시 활성 알람 목록(`FleetUpdate.alarms` + 코어 보유)이 실제로 필요해지면 **로봇축 B20** 이 자기
자리에서 `AlarmManager` 를 배선하고, 오더 이벤트는 그 위에 자연히 얹힌다(이벤트는 유지된다).

**D3 — 등급은 원인이 정한다(Master #159).**
| 원인 | 코드 | 등급 | 근거 |
|---|---|---|---|
| 노출 기한 초과 | `order_deadline_exceeded` | **Danger** | 운반물이 품질/안전 창을 넘겼을 수 있다 — 일반 실패보다 급하다 |
| 전 미션 실패 | `order_failed` | **Warning** | 일이 안 끝났으나 안전 정지급은 아니다 |
| 일부만 완료 | `order_partially_completed` | **Warning** | 일부 운반물이 안 옮겨졌음을 사람이 알아야 한다 |
완료된 주문은 알람을 안 올린다(성공에 알람을 달면 운영자가 알람 칩을 무시하게 된다).

**D4 — 등급 문자열은 `probe_robot::AlarmGrade` Display 를 미러한다.** `AlarmRaised.grade` 레인이 의도적으로
stringly-typed(도메인 enum 과 분리)이라 fleet 은 `probe-robot` 의존을 새로 걸지 않는다. 대신 한 곳(`fleet_core`
의 `order_alarm` 모듈)에만 정의해 드리프트를 막는다.

---

## Consequences (결과)

### 긍정적
- **B20 의 첫 실발행자가 섰다** — 알람 레인이 테스트 전용에서 벗어나 실물 알람을 처음 나른다.
- 오더 실패·기한 초과가 관제 **알람 칩**에 뜬다(전엔 Order 레인에만). `DeadlineExceeded`=Danger 와 실패=Warning 이 등급으로 갈린다.
- **로봇 fault 축과 소유가 안 엉킨다** — `AlarmManager` 는 그 축이 자기 수명 모델(상시 활성)로 배선한다.

### 부정적 / Trade-off
- **상시 활성 알람 패널이 아직 없다.** 오더 알람은 타임라인을 스쳐 가는 이벤트다 — 지나간 알람을 목록으로
  되짚는 표면은 로봇축 B20 이 `AlarmManager`+`FleetUpdate.alarms` 를 세울 때 온다.
- **등급이 fleet 코어에 하드코딩된다**(원인 3종 → 2등급). 운영자별/현장별 튜닝이 필요해지면 기준정보로 올려야 한다.

### 후속 (등재)
- **로봇 fault 축 B20** — `AlarmGrade`/`SafetyZone` 을 Fleet 계약에 올리는 모양 결정 + `AlarmManager`+상시 활성 패널 (`design_decisions_robot_state_axes.md` §6-3·§8③).
- **order-sim 대조 뷰** — `deadline_exceeded` 반영은 별개 프론트 슬라이스(알람과 무관).

---

## 관련 문서
- ADR-033 (오더 축 접수·미션 결속 — 슬라이스 ③ 에 `OrderFailed→Alarm` 등재) · ADR-034 (오더 거부/취소 어휘)
- `design_decisions_order_deadline.md` (③-a deadline tracer) · `design_decisions_robot_state_axes.md` §6-3·§8③ (로봇 fault 축 B20)
- `core/probe-alarm`(미배선 `Alarm`/`AlarmManager`) · `core/probe-event/src/event.rs`(`AlarmRaised`) · `servers/fleet/src/wire.rs`(`EventCategory::Alarm`)
- `04_implementation/task_registry.md` TASK-066 · 세션 로그 `session_2026-08-21_002.md` (#159)
