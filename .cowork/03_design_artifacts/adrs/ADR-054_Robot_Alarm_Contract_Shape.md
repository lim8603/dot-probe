# ADR-054 — 로봇 알람을 계약에 올리는 모양 (B20)

## ADR ID
`ADR-054`

## 제목
로봇 fault 상세(`AlarmGrade`·`SafetyZone`)를 Fleet 계약에 올린다: **상시 활성 집합은
`FleetUpdate.alarms` + 로봇별 최고등급은 `RobotLive`**, 상세는 **등급 + 복구 성격**(`SafetyZone`
유도), 첫 실발행자는 **conduit 로봇**. `AlarmManager`(`core/probe-alarm`)가 로봇 보고를 재조정한다.

## 상태
**Accepted (#167 · #330 D5 정정 = 요청된 비상정지만 `EmergencyStop`)** — Master 결정(AskUserQuestion): 전선=둘 다 · 상세=등급+복구성격 · 발행자=conduit.

## 날짜
2026-08-23

---

## ADR 필요성 판단
- [x] **제약**: ADR-050 이 오더 알람을 이벤트로 갈라 두며 **상시 활성 알람(로봇 fault)과 그 계약 모양**을 B20 으로 넘겼다(§Consequences 후속). §8③ 이 *"등급만? 구역까지? 프레임이냐 이벤트냐"* 를 미결로 남겼다.
- [x] **번복 방지**: *"왜 `RobotFaultState` 에 목록을 안 넣나"* — 판정 축은 1비트여야 한다(§4-B, 「거부 목록」 재발 방지). 상세는 별도 알람 집합이 든다. *"왜 `SafetyZone` 를 통째로 안 올리나"* — 관제가 필요한 것은 구역 분류가 아니라 **복구 성격**(사람이 가야 하나/자동복귀)이라 한 칸으로 유도한다(serde 부채 회피).
- [x] **경계**: 예지보전 건강 KPI(§6-1)·로봇 예약(§6-2)은 이 ADR 밖. 오더 알람 이벤트 모델은 ADR-050 이 이미 정했고 이 위에 얹힌다.
- [x] **계약**: 신설 전선 = `RobotStateUpdated`(+conduit `RobotState`)의 **활성 알람 목록** · `FleetUpdate.alarms` · `RobotLive` 최고등급 한 칸. 기존 재사용 = `AlarmGrade`·`core/probe-alarm`(AlarmManager)·`ProbeEvent::AlarmRaised/Cleared`·`EventCategory::Alarm`.

---

## Context (맥락)
B20 은 실사 결과 **「배선 부재」**다 — `AlarmGrade`(5단계+감속계수)·`SafetyZone`(물리Reset/자동복귀)·
`AlarmManager`(~40 테스트)·알람 이벤트·콘솔 알람 레인이 **전부 있으나 로봇 fault 실발행자가 0**이다.
관제는 지금 로봇이 **왜 0.5배속인지**(Warning)·**정비를 요구하는지**(Critical)·**사람이 가서 물리 Reset
을 눌러야 하는지**(HardwareProtective) 모른다. `RobotFaultState` 1비트만 계약에 온다.

수명이 갈린다(ADR-050): 로봇 fault 는 **상시 조건**(해소까지 활성 집합에 서 있다), 오더 실패는 **이산
이벤트**. 그래서 상시 목록은 로봇 fault 만 들고, 둘 다 전이를 알람 레인으로 흘린다.

---

## Decision (결정)
**D1 — 로봇이 자기 알람의 권위.** 로봇(→어댑터)이 **활성 알람 목록**을 `RobotStateUpdated` 로 보고하고,
Fleet 이 로봇별로 `AlarmManager` 에 **재조정(reconcile)** 한다: 새로 뜬 것=`raise`(→`AlarmRaised`),
사라진 것=`clear`(→`AlarmCleared`). → **`AlarmCleared` 첫 실발행자**가 서서 KPI 60초-접기 부채(발행자
부재)도 풀린다.

**D2 — 전선은 둘 다 (1-C).** `FleetUpdate.alarms` = 플릿 전역 상시 활성 스냅샷(**상시 알람 패널**의
원천) · `RobotLive` = 로봇별 **최고등급** 한 칸(로스터 색/이상 상세, `docs/hmi` 색 규범 = 황 이상 → 적
Danger 이상).

**D3 — 상세 = 등급 + 복구 성격 (2-B).** `Alarm` 이 `grade`(AlarmGrade) + `recovery: {Manual, Auto,
None}`(SafetyZone 에서 유도: Hardware→Manual·Software→Auto)를 든다. `SafetyZone` enum 자체는 전선에
안 올린다(관제는 구역 분류가 아니라 *"사람이 가야 하나"* 만 필요·serde 부채 회피).

**D4 — 첫 실발행자 = conduit 로봇 (3-A).** 우리 네이티브 프로토콜(B2/#163)이 실 `AlarmGrade` 를 보고 →
등급 발원부터 계약까지 관통. conduit `RobotState` 에 알람 목록 추가(#163 `executing_mission` 선례).
VDA5050 매퍼는 2등급(WARNING/FATAL)뿐이라 등급/복구성격을 다 못 실음 → 그 어댑터는 근사만(§7 층 분리).

**D5 — `RobotFaultState` 는 그대로 1비트 판정 요약.** 불변식: `fault == Fault ⟺ 활성 알람 ≥ 1`(§4-C 선례).

- **#330 정정(Master 「로봇 한 대 배터리 없다고 전부 세울 게 아니잖아」)**: conduit 어댑터는 `Emergency` 등급이면 무엇이든 `EmergencyStop` 으로 읽어, 배터리 소진 · BMS · 경로 이탈 같은 그 로봇만의 정지가 관제 Fast Path(ADR-015 §1)의 **전체 비상정지 · 걸쇠**를 걸었다(드릴에서 가상 배터리 3 % 로 두 로봇이 섬). 이제 `EmergencyStop` = **요청된 비상정지만** — 배선된 비상정지 입력 `INTERLOCK_ESTOP_INPUT` · 소프트웨어 요청 `ESTOP_REQUESTED`(VDA5050 `activeEmergencyStop` 과 같은 뜻 · VDA5050 어댑터는 이미 그랬다). 그 밖의 `Emergency` · `Critical` = `Fault`(그 로봇만 · 작업 실패 사유 `TaskFailed`). 구현 = conduit `from_pb_state`.

---

## Consequences (결과)
### 긍정적
- 관제가 처음으로 **왜/얼마나/누가 고쳐야 하나**를 본다(등급·복구성격·source).
- `AlarmManager`·`SafetyZone`·`AlarmGrade` 가 테스트 전용에서 벗어나 실배선된다.
- `AlarmCleared` 발행자가 서서 알람이 **시간이 아니라 조건으로** 접힌다.
- 오더 알람(ADR-050 이벤트)이 이 위에 그대로 얹힌다.

### 부정적 / Trade-off
- `RobotStateUpdated`·`FleetUpdate`·`RobotLive` 세 계약이 함께 움직인다(전선 확장). openapi/클라 재생성 동반.
- VDA5050 경로는 등급/복구성격을 근사밖에 못 채운다(프로토콜 빈약 — §7). conduit 가 정본.
- 복구성격 유도 규칙(SafetyZone→recovery)이 한 곳(매퍼)에 하드코딩된다.

### 후속 (등재)
- 로스터 행 등급 인라인 + 색(1-C 의 RobotLive 절반 화면화) — `docs/hmi` 램프.
- 예지보전 건강 KPI(§6-1)·로봇 예약(§6-2)은 별도.

## 관련 문서
- ADR-050(오더 알람=이벤트) · `design_decisions_robot_alarm_axis.md`(이 축 설계·다이어그램) · `design_decisions_robot_state_axes.md` §4-B·§6-3·§8③
- `core/probe-alarm` · `core/probe-event/event.rs` · `ports/probe-fleet-interface/state.rs` · `servers/fleet/wire.rs` · `docs/hmi/indicator_colour_requirements.md`
