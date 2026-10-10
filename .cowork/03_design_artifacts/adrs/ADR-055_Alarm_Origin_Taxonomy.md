# ADR-055 — 알람 원천 분류 체계 (Origin: Robot / Control / Platform)

## ADR ID
`ADR-055`

## 제목
알람에 **원천(Origin)** 축을 1급 필드로 세운다: `Robot`(로봇 발생) / `Control`(관제 판단) /
`Platform`(호스트·OS 인프라, 예약). `source` 식별자(누구에 관한가)와 원천(누가 만들었나)을 분리하고,
관제가 로봇 보고의 모순(정상 상태 + E-Stop 등)을 **은폐하지 않고 감지**해 `Control` 원천 알람으로 올린다.
표현 창구는 단일 통합을 유지하되 원천은 데이터에 보존한다.

## 상태
**Accepted (#169)** — Master 결정: 원천 3값 · agent=Control로 접힘 · sim 서버 제외 · `Platform`은
문서 canonical이되 **구현 보류**(agent OS 자원 알람 착수 시 승격).
**범위 정정 (#274 · ADR-079 Amendment 8)** — 미스매치 불변식은 「**정지 등급**(Emergency · Critical) 알람 있음 ⟺ 고장 ≠ 없음」이다. Danger 이하 알람은 로봇이 감속 · 일시정지로 계속 움직이는 상태라 고장이 아니며, 작업을 받을지는 알람마다의 「작업을 막음」 표시가 정한다. conduit 어댑터의 고장 파생과 관제 코어의 검사가 함께 바뀌었다(`299f75d7`).

## 날짜
2026-08-23

---

## ADR 필요성 판단
- [x] **제약**: 지금 알람 원천이 **저장 축의 우연**에 기대고 있다 — 로봇 알람=`AlarmManager` 상시 집합, 관제(주문) 알람=`AlarmRaised` 이벤트. 이는 「상시 vs 순간」 구분이지 「로봇 vs 관제」 구분이 아니라 우연히 겹칠 뿐이다. 원천을 물으면 코드가 답하지 못한다.
- [x] **번복 방지**: *"왜 origin을 `source` 문자열로 안 푸나"* — `source`는 **누구에 관한 알람인가**(robot_id/order_id)이고 origin은 **누가 만들었나**이다. 미스매치 알람은 `source=robot_id`(로봇 X에 관함)지만 `origin=Control`(관제가 만듦)이라 두 개념이 반드시 분리돼야 표현된다. *"왜 agent를 별도 origin으로 안 두나"* — agent는 관제의 팔다리(인프라)이지 로봇 같은 별도 발생원이 아니다. agent가 올린 조건이 알람이 되면 저자는 관제(`Control`)다.
- [x] **경계**: sim 서버(robot-sim/order-sim) up/down은 알람 밖(독립 동작 전제). agent SW 인스턴스 상태 축(Running/Unresponsive/Stopped, TASK-160)은 알람 아닌 별개 창구. `Platform`(agent OS 자원)은 문서상 canonical이되 이 배치에선 구현 보류.
- [x] **계약**: 신설 = `AlarmOrigin` enum + `Alarm.origin` · `AlarmLive.origin` · `AlarmRaised{origin}`. 기존 재사용 = `core/probe-alarm`(AlarmManager)·`ProbeEvent::AlarmRaised/Cleared`·`state.rs:318` 불변식(검사기화). ADR-054(계약 모양)·ADR-050(오더=이벤트) 위에 얹힌다.

---

## Context (맥락)
실사(Explore, #169) 결과:
- **원천 필드가 없다.** 어떤 알람 타입에도 `Robot`/`Control`/`Platform` 구분이 없다. `source`는
  식별자 문자열일 뿐(`alarm.rs:88`, `state.rs:192`, `conduit.proto:65`).
- **미스매치 감지가 없다.** 로봇 상태 정상 ↔ E-Stop 알람 같은 모순을 관제가 검출하는 로직이 0건이다.
  오히려 `from_pb_state`(conduit `lib.rs:176`)가 알람으로 로봇 상태를 **덮어써 모순을 은폐**한다
  (#168 #2의 처방 — 「비상 로봇이 초록 준비」를 알람이 이기게 함). `state.rs:318`의 불변식
  (alarms non-empty ⟺ fault≠None)은 **로봇이 지킬 것으로 선언만 되고 관제가 검사하지 않는다.**
- **관제 자체 발생은 주문 알람뿐**(ADR-050, 이벤트 축·source=order_id — `fleet_core.rs:189/1641`).
  통신두절·고아주문은 감지는 하나 알람으로 안 올린다.
- **프론트는 단일 통합 창구**지만 원천을 소실시킨다 — 이벤트 팬아웃에서 source(robot_id/order_id)가
  `robot_id` 한 칸으로 뭉개진다(`wire.rs:374`).

핵심 문제: 사용자에겐 원천이 안 보여야 정상이지만, **우리(개발자)까지 원천을 못 가르면** 미스매치
같은 관제 판단 알람을 세울 수 없고, 디버깅 시 "이 알람 누가 냈나"를 추론에 의존하게 된다.

---

## Decision (결정)

### D1 — 알람 분류는 4축 직교 모델
| 축 | 값 | 상태 |
|---|---|---|
| **원천(Origin)** | `Robot` / `Control` / `Platform` | **신설** |
| 지속성(Persistence) | `Standing`(AlarmManager) / `Event`(AlarmRaised) | 이미 있음(암묵) |
| 등급(Grade) | `Caution<Warning<Danger<Emergency<Critical` | 이미 있음 |
| 복구(Recovery) | `Auto`/`Manual`/`None` | 이미 있음 |

한 알람은 각 축에서 값을 하나씩 가진다. 원천은 `source`(식별자)와 직교한다.

### D2 — 원천 3값의 정의 (권위 층)
- **`Robot`** — 로봇 본체가 자기 상태 보고에 실어 올린다. 관제는 거의 그대로 반영(권위자=로봇).
  예: E-Stop, Fault. `reconcile_source`가 접는다.
- **`Control`** — 관제 로직이 스스로 판단해 raise. 로봇 보고가 아니다.
  예: 로봇 상태 미스매치, 주문 deadline/failed/partial, (승격 시) **agent발 관리SW 무응답**.
  agent는 관제의 팔다리이므로 agent발 조건의 저자는 `Control`이다.
- **`Platform`** — 호스트/OS 인프라(agent발 OS 자원: 디스크·메모리·CPU·온도). 이미 도는
  host-health 샘플(`SysinfoBackend`/`PushHostHealth`)에 임계 판정을 얹는다.
  **본 ADR에선 canonical로 명명만 하고 구현 보류**(Master #169) — 착수 시 enum 값 + 발행 슬라이스로 승격.

### D3 — 제외·별개 창구
- **sim 서버(robot-sim/order-sim)는 알람 대상이 아니다.** "있으나 없으나 독립 동작"이 전제라
  up/down이 운영 조건이 아니다. 단 시뮬이 채우던 **운영 채널 두절**(주문 인입 등)은 상대가
  sim이든 real이든 `Control` 알람이 될 수 있다 — 그건 "시뮬 서버 알람"이 아니라 채널 알람이다.
- **agent SW 인스턴스 상태 축**(Running/Unreachable/Unresponsive/Stopped, TASK-160)은 알람이 아니라
  별개 창구다. 그대로 둔다. 특정 조건의 알람 승격은 후속.

### D4 — 미스매치는 은폐가 아니라 감지 (`Control` 원천 상시 알람)
관제는 로봇 보고의 모순을 검사한다 — `state.rs:318` 불변식(alarms non-empty ⟺ fault≠None,
상태와 알람의 정합)을 begin_tick에서 검증하고, 위반 시 **`robot_state_mismatch`**
(`origin=Control`, `Standing`, 등급=Danger, 복구=Manual/확인 필요, `source=robot_id`)를 raise,
모순 해소 시 clear. 이는 `from_pb_state`의 "알람이 상태를 덮어쓴다"와 **공존**한다: 파생 fault는
계약을 완성해 운영을 이어가게 하되, 관제가 **"로봇이 모순된 보고를 보냈다"는 사실 자체를 별도
알람으로 남겨** 사람이 확인하게 한다.

### D5 — 표현은 단일 통합, 원천은 데이터에 보존
사용자에겐 원천이 안 보이는 단일 「알람」 창구를 유지한다. `AlarmLive`·`AlarmRaised`에 `origin`을
실어 프론트/디버깅이 원천을 잃지 않게 한다(`wire.rs:374` 뭉갬 보존). 원천별 UI 필터/아이콘은
선택적 후속이며 기본은 통합 표시.

### 범위 정정 (#274)
- 위 불변식의 「알람」은 **정지 등급 알람**으로 읽는다(ADR-079 Amendment 8 D8-5). 「알람 있음 = 고장」으로 읽으면 Caution 하나로도 로봇이 고장으로 보이고 배정에서 빠진다 — 로봇의 작업 수락 규칙(Danger 이상만 막음)과 반대로 어긋난다.

---

## Consequences (결과)
### 긍정적
- "이 알람 누가 냈나"가 데이터로 답해진다 — 추론 의존 제거. 개발자가 원천을 헷갈리지 않는다.
- 미스매치가 은폐에서 감지로 전환 — `state.rs:318` 불변식이 처음으로 강제된다.
- 관제 판단 알람(미스매치·주문·후속 통신두절)이 로봇 발생 알람과 명시적으로 갈린다.
- `Platform` 슬롯이 예약되어 agent OS 자원 알람이 나중에 축을 어지럽히지 않고 편입된다.

### 부정적 / Trade-off
- `Alarm`·`AlarmLive`·`AlarmRaised` 세 타입이 함께 움직인다(전선 확장, openapi/클라 재생성 동반).
- 미스매치 판정의 "정상 상태 ↔ 모순 알람" 정의를 정확히 잠가야 한다(오탐 시 상시 알람 노이즈).
- `Platform` enum 값을 지금 안 넣으므로, 승격 시 match 확장이 한 번 더 필요(예약 비용 = 문서에만 존재).

### 후속 (등재)
- `Platform` 원천 실 알람 = agent OS 자원 임계 판정 슬라이스(host-health 샘플 위).
- 통신두절(`robot_comms_lost`)·고아주문(`order_orphaned`)의 `Control` 알람 승격.
- 원천별 UI 필터/아이콘(선택).
- 임계 판정 위치(agent 국소 vs 관제 중앙)는 `Platform` 착수 시 결정.

## 관련 문서
- ADR-054(로봇 알람 계약 모양) · ADR-050(오더 알람=이벤트) · `design_decisions_robot_alarm_axis.md`
- `core/probe-alarm/src/alarm.rs`·`manager.rs` · `ports/probe-fleet-interface/src/state.rs`(§318 불변식) · `servers/fleet/src/wire.rs`·`fleet_core.rs` · `plugins/adapters/interfaces/probe-fleet-interface-conduit/src/lib.rs`
