# 설계 노트 — 로봇 fault 축 (B20): 알람을 계약에 올린다

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = ADR-054 · ADR-055. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> §8③(`design_decisions_robot_state_axes.md`)이 남긴 **모양 결정**을 푼다.
> ADR-050 이 오더 알람을 **이벤트**로 갈라 두면서 **상시 활성 알람**(로봇 fault)을 이 축으로 넘겼다.

---

## 1. 결론부터 — 이것은 「배선 부재」다 (새로 지을 것이 거의 없다)

실사(#166)로 확인: B20 이 쓸 **타입은 거의 다 이미 있다.** 빠진 것은 **배선 셋**뿐이다.

| 층 | 이미 있는 것 | 상태 |
|---|---|---|
| 등급 | `AlarmGrade`(Caution 0.8×·Warning 0.5×·Danger 0.2×·Emergency 정지/복구가능·**Critical 정비필요/자동복구불가, Emergency 보다 상위**) — `core/probe-robot/types.rs` | ✅ |
| 구역 | `SafetyZone`(HardwareProtective=**물리 Reset**·SoftwareProtective=**자동복귀**·Warning=감속·Custom) — `ports/probe-device/protective_stop/types.rs` | ✅ (⚠ serde 없음) |
| 상시 store | `core/probe-alarm`: `Alarm{code,grade,message,source,raised_at_ms,timeout_ms}` · `AlarmManager`(키 `{code}@{source}`, raise/clear/expire/highest_grade/active_alarms) · `AlarmTransition`(Raised/Escalated/Degraded/Cleared) · ~40 테스트 | ✅ **호출자 0** |
| 이벤트 | `ProbeEvent::{AlarmRaised{source,alarm_code,grade,message}, AlarmCleared{source,alarm_code}}` | ✅ |
| 전선 레인 | fleet `wire.rs` `EventCategory::Alarm`(오더 알람이 이미 발행 — ADR-050) | ✅ |
| 콘솔 | 타임라인 알람 칩(일시적) · KPI 알람 스트립(**60초로 접음** — `AlarmCleared` 발행자가 없어서) | ✅ 일시적만 |
| 판정 요약 | `RobotFaultState`(None/Fault/EmergencyStop, 1비트) — 리포트/스냅샷/RobotLive 에 실림 | ✅ |

**빠진 배선 3 + 1:**
1. **로봇 fault 알람 발행자** — `AlarmManager` 를 무는 프로덕션 코드가 0. 로봇의 `AlarmGrade`/`SafetyZone` 가 계약까지 안 온다.
2. **상시 활성 집합을 나르는 전선** — `RobotLive` 도 `FleetUpdate` 도 알람 목록을 안 든다.
3. **콘솔 상시 활성 알람 패널** — 없다(지금은 전부 타임라인/KPI 의 일시적 파생).
4. **`AlarmCleared` 발행자** — 없다(KPI 가 시간으로 접는 이유가 바로 이것).

---

## 2. 흐름 — 무엇이 어디서 나서 어디로 가나

```mermaid
flowchart LR
  subgraph robot["로봇 층 (권위)"]
    ag["AlarmGrade\n(감속·정지·정비)"]
    sz["SafetyZone\n(물리Reset vs 자동복귀)"]
  end
  subgraph adapter["어댑터 (conduit/vda5050)"]
    rsu["RobotStateUpdated\n+ 활성 알람 목록 ⟵ 신설"]
  end
  subgraph fleet["Fleet 코어"]
    am["AlarmManager\n(상시 활성 집합)\n= core/probe-alarm"]
    ev["ProbeEvent::AlarmRaised/Cleared\n(전이에서 발행)"]
    fu["FleetUpdate.alarms ⟵ 신설\n(상시 활성 스냅샷)"]
    oa["오더 알람 (ADR-050)\n이벤트로만"]
  end
  subgraph console["콘솔"]
    panel["상시 활성 알람 패널 ⟵ 신설"]
    lane["타임라인 알람 칩\n(이미 있음)"]
  end
  ag --> rsu
  sz --> rsu
  rsu -->|reconcile\nraise/clear| am
  am -->|전이| ev
  am --> fu
  oa --> ev
  fu --> panel
  ev --> lane
```

**핵심 관용구 — 로봇이 자기 알람의 권위다.** 로봇은 자기 `AlarmGrade`/`SafetyZone` 를 안다(감속 계수도
로봇이 건다). Fleet 은 로봇이 보고한 **활성 집합**을 받아 `AlarmManager` 로 **재조정(reconcile)** 한다 —
새로 뜬 것은 `raise`(→`AlarmRaised`), 사라진 것은 `clear`(→`AlarmCleared`). 그래서 §4-B 의 원칙이 산다:
**`RobotFaultState` 는 1비트 판정 요약으로 두고, 상세(등급·구역·왜)는 알람 집합이 든다.**

## 3. 수명 — 왜 상시(state)이고 오더는 이벤트인가 (ADR-050 이 정한 축)

```mermaid
stateDiagram-v2
  [*] --> 활성: 조건 발생 (raise)
  활성 --> 활성: 등급 변동 (escalate/degrade)
  활성 --> [*]: 조건 해소 (clear)
  note right of 활성
    로봇 fault = 상시 조건
    떠 있는 동안 패널에 서 있다
    (AlarmManager 활성 집합)
  end note
```

오더 실패·기한초과는 **이산 사실**(종결점)이라 이벤트로 스쳐 간다(ADR-050). 로봇 fault 는 **해소될 때까지
서 있는 조건**이라 활성 집합에 머문다. 둘 다 같은 알람 레인(`EventCategory::Alarm`)으로 **전이**를 흘리되,
**상시 목록**은 로봇 fault 만 든다. → 오더 이벤트가 이 위에 자연히 얹힌다(ADR-050 D2 예고).

---

## 4. 모양 결정 (§8③ — **Master 결정 완료, #167**)

> **결정 (#167, AskUserQuestion):** 1-C(**둘 다** — RobotLive 로봇별 최고등급 + `FleetUpdate.alarms` 전체 집합)
> · 2-B(**등급 + 복구 성격** — `recovery: Manual|Auto|None`) · 3-A(**conduit 로봇**이 첫 실발행자). → ADR-054.

### 결정 1 — 상시 활성 집합을 어디에 싣나

| | 안 | 뜻 | 비용/이득 |
|---|---|---|---|
| **1-A** | **`FleetUpdate.alarms`** (플릿 전역 활성 집합) | 패널이 한 목록을 그대로 읽는다. ADR-050 이 이름까지 예고한 자리 | 패널 직결·발행 한 곳. 로스터 행별 등급은 나중 |
| **1-B** | **`RobotLive.alarms`** (로봇별) | 각 로봇이 자기 활성 알람을 실어 나른다. 패널은 클라에서 합친다 | 로스터 행에 등급 인라인 쉬움. 패널은 합산 로직 |
| **1-C** | **둘 다** | RobotLive=로봇별 최고등급(로스터 색/이상 상세) + FleetUpdate.alarms=전체 집합(패널) | 가장 완전·가장 큼 |

**추천 = 1-A (트레이서), 1-C 로 성장.** ADR-050 이 `FleetUpdate.alarms` 를 지목했고, 패널이 첫 소비자다.
로스터 행 등급(1-C 의 RobotLive 절반)은 색 규범(§docs/hmi)과 함께 다음 슬라이스.

### 결정 2 — 상세 깊이: 등급만인가, 구역(복구 성격)까지인가

| | 안 | 패널이 말할 수 있는 것 |
|---|---|---|
| **2-A** | **등급만** (`AlarmGrade` + code + message) | *"왜 느린가/정비 필요한가"* (심각도 + 무엇) |
| **2-B** | **등급 + 복구 성격** (`SafetyZone` → 물리Reset/자동복귀/해당없음) | 위 + ***"사람이 가서 눌러야 하나, 스스로 풀리나"*** (§6-3 이 관제가 알아야 한다고 못박은 것) |

**추천 = 2-B.** §6-3 의 핵심이 *"현장에 가야 하는지 자동복귀할지"* 다 — 등급만으로는 그 문에 못 답한다.
`Alarm` 에 `recovery: {Manual, Auto, None}` 한 칸(SafetyZone 에서 유도)이면 되고, `SafetyZone` 자체를
전선에 올릴 필요는 없다(serde 추가 회피).

### 결정 3 — 첫 실발행자 (트레이서)

| | 안 | |
|---|---|
| **3-A** | **conduit 로봇**(우리 네이티브 프로토콜·B2/#163 실물)이 실제 `AlarmGrade` 를 보고 | 등급의 발원부터 관통. 로봇/proto 확장 |
| **3-B** | Fleet 이 기존 fault 비트에서 알람 합성 | 로봇 무변경·빠름. **등급 발원을 안 탄다**(요점을 비켜감) |

**추천 = 3-A.** B20 의 요점이 *"등급/구역이 계약까지 온다"* 이므로 발원(로봇)부터 타야 관통이다.
conduit `RobotState` 는 우리 것이라 필드를 더할 수 있다(#163 이 executing_mission 을 더한 선례).

---

## 5. 추천 트레이서 슬라이스 (결정 후 착수)

1. `RobotStateUpdated` + conduit `RobotState` 에 **활성 알람 목록**(code·grade·message·recovery) 추가.
2. conduit 로봇이 알람 하나를 올렸다 내린다(실 gRPC/MQTT 왕복).
3. Fleet 이 로봇별 보고를 **`AlarmManager` 로 reconcile** → 전이에서 `AlarmRaised`/`AlarmCleared` 발행
   (→ **`AlarmCleared` 첫 발행자**가 서서 KPI 60초 접기 부채도 풀린다).
4. `FleetUpdate.alarms` 에 상시 활성 스냅샷 실어 fanout.
5. 콘솔 **상시 활성 알람 패널** — 활성 목록(등급 색=IEC 황→적 램프, 복구 성격 아이콘/문구, source·경과·code·message).
6. 불변식 테스트: `RobotFaultState::Fault ⟺ 그 로봇에 활성 알람 ≥ 1`(§4-C 선례) · reconcile 왕복 · 오더 이벤트가 패널 위에 얹힘.

색은 `docs/hmi/indicator_colour_requirements.md` 를 따른다(황=이상/Warning, 적=Danger/Emergency/Critical;
모드 색과 분리된 축). 등급-only 슬라이스면 5·6 이 얇아지고, 2-B 면 복구 성격 칸이 3·5 에 붙는다.

---

## 6. 관련
- ADR-050(오더 알람=이벤트, `AlarmManager` 는 이 축의 것) · `design_decisions_robot_state_axes.md` §4-B·§6-3·§8③
- `core/probe-alarm`(미배선) · `core/probe-event/event.rs`(AlarmRaised/Cleared) · `servers/fleet/wire.rs`(EventCategory::Alarm) · `docs/hmi/indicator_colour_requirements.md`
- 코드 상세 맵 = 세션 로그 #166
