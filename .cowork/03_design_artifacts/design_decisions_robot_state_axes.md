# 로봇 상태를 어떻게 표현할 것인가 — 다섯 출처 대조와 비판적 검토

> **문서 역할:** Instance (설계 논의 기록). 결정은 ADR·`domain_model` 이 든다.
> **작성 계기 (#148, Master 지시)** — *"상태 전이와 상태값에 대해 한번 정리하고 지나가자,
> 공부하는 겸 해서."* TASK-166 이 축을 셋으로 가른 직후이고, **그 분할이 옳았는지 남의
> 판정으로 대조**하는 것이 이 문서의 목적이다.
> **⚠ 검토 결과 결함 후보 1건이 나왔다** — §4-A. 실AGV 에서 **비상정지가 도달할 수 없다.**

---

## 1. 한눈에 — 다섯 출처 × 축

각 출처가 **어느 축을 실체로 갖는가**. 빈칸은 *"그 축을 따로 두지 않았다"* 는 뜻이다.

|---|---|---|---|---|---|
| **권한 / 모드** | — | `ModelModeState`(Manual·Auto) + **`ModelMaintState`**(Auto·Maint) — **두 축** | **`ControlMode`**<br/>UNSPECIFIED·UNKNOWN·**AUTO·MANUAL·MAINTENANCE** | `operatingMode`<br/>AUTOMATIC·SEMIAUTOMATIC·MANUAL·SERVICE·TEACHIN | **`RobotModeState`**<br/>Unknown·Automatic·SemiAutomatic·Manual·Maintenance |
| **실행 / 활동** | `StateCode` **비트마스크** (Model 클래스) | 기본 상태 + Move/Load/Work **3단 패턴**(`Move`→`Moving`→`Moved`) | `OperationState`<br/>READY·BUSY·ERROR·CHARGE·**RESERVED·CONDITIONAL_READY** | `driving` + `paused` **불 2개** | **`RobotRunState`**<br/>Initializing·Idle·Navigating·Working (+ `paused` 불) |
| **이상 / 알람** | `StateCode` 비트마스크 (Module 클래스) — **동시 보유** · 이름에 `Info_`/`Warning_` 접두사 | 기본 상태에 `Emergency`·`Faulted` | `AlarmState`(ACTIVATED·CLEARED) + `AlarmLevel` — **알람 목록** | **`errors[]` 배열** + `errorLevel`(WARNING·FATAL) | **`RobotFaultState`**<br/>None·Fault·EmergencyStop — **단일 값** |
| **인터럽트** | — | **`ModelInterruptState`**<br/>None · Stop/Pause/Resume/Cancel/Reset **각 3단** | (`JobStatus.SUSPENDED` 가 대신) | (`instantActions` = 명령이지 상태 아님) | **없음** (`Interrupt` 는 명령 타입) |
| **작업/오더** | `TaskStatus` | 작업별 3단 + Blocked/Canceled/Faulted/Terminated | **`JobStatus` 11값**<br/>CREATED·RESERVED·ASSIGNED·SUSPENDED·IN_PROGRESS·COMPLETED·CANCELLED·ABORTED·PENDING·ABORTING·FAULTED | `actionStates[]` | `MissionState`(5) · `HostOrderState` · `Task` 도메인 |
| **연결** | — | — | **`ConnectionState`**<br/>DISCONNECTED·CONNECTED·CONNECTING | `connectionState`(별 토픽) | `HealthGrade::Offline` (한 값이 겸임) |
| **건강/전원** | `Battery` 장치 상태 | — | `ChargingStatus`(None·Busy·Idle·Error) | `batteryState` | **`HealthGrade`**(Nominal·Degraded·Critical·Offline) |
| **안전 상태** | `eEmergencyStatus` | — | — | **`safetyState`**(eStop · fieldViolation) | **없음** ⚠ §4-A |
| **파생 표시값** | — | — | (`OperationState` 가 겸임) | — | **`RobotStatus`**(준비·작업중·충전중·오류·오프라인) |


---

## 2. 각 출처가 실제로 한 것

### 2-4. VDA5050 3.0 — **축마다 표현 방식이 다르다**

| 사실 | 어떻게 나르나 |
|---|---|
| 모드 | `operatingMode` **단일 enum 5값** |
| 움직임·보류 | `driving` · `paused` **불 2개** (idle/working 구분은 없다) |
| 이상 | **`errors[]` 배열** + `errorLevel`(WARNING·FATAL) — **집합이고 등급이 값에 있다** |
| 안전 | **`safetyState`** 객체 (`eStop` · `fieldViolation`) — **이상과 별개 자리** |
| 작업 진행 | `actionStates[]` 배열 |
| 정보 | `information[]` (디버깅·시각화 전용, 판정 금지) |

**설계 교훈 둘** — ⓐ **모드는 단일 값, 이상은 집합**이다. 표준이 그 둘을 다르게 나르는 것은
의도된 것이다(모드는 배타, 이상은 동시 발생). ⓑ **비상정지는 `errors[]` 가 아니라
`safetyState` 다.**

### 2-5. Probe (지금 · TASK-166 ①② 반영)

```rust
// 사람이 물리 키로 — SW 는 읽기만 (IEC 60204-1 §9.2.3.5)
enum RobotModeState { Unknown, Automatic, SemiAutomatic, Manual, Maintenance }
// 관제가 만들고 로봇이 수행
enum RobotRunState { Initializing, Idle, Navigating, Working }   // 전부 진행형
// + paused: bool  (보류는 활동이 아니라 활동에 걸리는 수식어)
// 로봇이 보고
enum RobotFaultState { None, Fault, EmergencyStop }

// 작업 할당 = 정상만 인식 (Master #148)
mode.is_automatic() && fault.is_clear() && current_task.is_none()
```

여기에 **`HealthGrade`**(Nominal·Degraded·Critical·**Offline**)와 **`RobotStatus`**(로스터
5값, 파생)가 얹혀 있다.

---

## 3. 전이 — 누가 어떻게 옮기나

```mermaid
stateDiagram-v2
  direction LR
  [*] --> Initializing
  Initializing --> Idle
  Idle --> Navigating : 할당(이동)
  Idle --> Working : 할당(작업)
  Navigating --> Idle : 도착
  Working --> Idle : 완료
```

**이 그림에 없는 것이 요점이다.** 축이 하나였을 때 이 전이도는 `* → ManualControl` ·
그랬다). 그 `*` 가 바로 **직교성의 흔적**이다 — 모든 상태에서 갈 수 있다는 것은 전이가 아니라는
뜻이다.

- **모드**는 사람이 열쇠로 바꾸고 **어느 실행 상태에서든 바뀐다** → 전이가 아니라 **다른 축**
- **이상**도 어느 실행 상태에서든 얹힌다 → 같은 이유로 다른 축
- **보류**(`paused`)는 실행 상태를 **갈아치우지 않고 위에 걸린다** — `Navigating` + `paused`
  이고, 풀리면 그대로 `Navigating` 이다(전이가 없으니 복원할 것도 없다)

즉 **세 축 + 한 불의 조합이 로봇의 상태**이고, 전이도를 그릴 수 있는 것은 실행 축뿐이다.
그리고 각 축의 **이전 값을 원장이 든다**(`prev_*`) — 조합만으로는 *"방금 바뀌었다"* 를 말할 수
없고, 비상정지 이벤트 1회 발화나 *"열쇠가 자동으로 돌아왔다"* 판정이 전부 그 **엣지**를 읽는다.

---

## 4. 비판적 검토 — 쟁점 7건

### A. ⚠ **실AGV 에서 비상정지가 도달할 수 없다 (결함 후보)**

**사실** — VDA5050 은 비상정지를 **`safetyState.eStop`** 으로 말한다. 그런데
**우리 `Vda5050State` 에 `safetyState` 필드가 없다**(실측 0건). 그리고 #148 이 이상 축을
`errors[]` 에서만 뽑게 했으므로 — `fault_from_vda5050()` 는 `Fault` 나 `None` 만 낸다 —
**`RobotFault::EmergencyStop` 은 실로봇 경로에서 생성될 수 없다.** 지금 그 값을 만드는 곳은
시뮬 어댑터의 `Interrupt::EmergencyStop` **하나뿐**이다.

**함의** — 실 AGV 가 비상정지를 걸면 우리 원장은 `Fault`(오류가 있으면) 또는 `None`(없으면)로
읽는다. 후자면 **`is_available()` 이 참이 되어 작업이 할당된다.** ⓒ 와 같은 클래스의 결함이
한 칸 옆에 남아 있었던 것이고, **축을 나누자 비로소 보였다**(전에는 `EmergencyStop` 이 모드
칸에 있어서 「없는 값」이라는 사실이 가려졌다).

**규격 실측** (`VDA5050_EN.md` §7.8):

```
safetyState {
  activeEmergencyStop : string  Enum {'MANUAL', 'REMOTE', 'NONE'}
      MANUAL — 로봇에서 사람이 직접 해제해야 한다
      REMOTE — 설비 비상정지, 원격으로 해제
      NONE   — 비상정지 없음
  fieldViolation      : boolean  보호 필드 침범 (레이저·범퍼)
}
```

**내 의견** — 슬라이스 ③ 에 넣는다. 비용은 구조체 하나 + 매핑 한 줄이고,
**양성·음성 대조가 곧 회귀 방어**가 된다.

⚠ **그리고 규격이 덤을 하나 준다** — `activeEmergencyStop` 이 **해제 주체까지** 말한다
(`MANUAL` = 현장에 사람이 가야 한다 · `REMOTE` = 원격 해제 가능). 화면이 *"무엇을 눌러야
하나"* 를 가를 수 있는 정보이고, B46 이 강제 종료에서 세운 논지 — *"둘의 차이는 운영자가
다음에 무엇을 눌러야 하는지를 바꾼다"* — 와 같은 부류다. 지금 받아 두면 그 화면이 공짜다.

⚠ **`fieldViolation` 은 이상이 아니다** — 보호 필드 침범은 *"사람이 앞에 있어 섰다"* 이고
정상 운영 중에도 난다. `RobotFault` 로 접으면 **멎은 로봇이 고장으로 기록**된다(ⓑ 와 같은
클래스의 실수). 받되 **판정에 쓰지 않는 관측값**으로 둔다.

### B. **이상은 세 시스템 모두 「집합」인데 우리만 단일 값이다**

**사실** — C++ 은 비트마스크(동시 보유), C# 은 알람 목록 + 등급, VDA5050 은 `errors[]` 배열.
우리 `RobotFault` 는 3값 **하나**다.

**함의** — 판정에는 충분하다(*"이상이 있나"* 한 질문에만 답하면 된다). **부족한 곳은 화면과
진단**이다 — *"무엇이 잘못됐나"* 를 물으면 우리 원장은 답할 수 없다. 이월 **B20**(알람 발행자
부재)이 정확히 이 자리이고, 실제로 발행되는 Alarm 레인 이벤트가 `TaskFailed` 하나뿐인 것과
같은 뿌리다.

**내 의견** — **단일 값을 유지한다.** 이 축의 소비자는 *판정*이고, 진단은 **알람 축이 들어야**
한다(C# 도 `OperationState.ERROR` 와 알람 목록을 갈라 뒀다 — 같은 결론). 이상 상세를
`RobotFault` 에 밀어 넣으면 판정 코드가 목록을 순회하게 되고, 그것이 「거부 목록」의 재발이다.
**대신 B20 에 이 근거를 적어 둔다.**

### C. **같은 사실을 세 번 말하고 있지 않나 — `RobotFault` · `HealthGrade` · `AlarmGrade`**

**사실** — `grade_for(fault, battery)` 라 `HealthGrade::Critical` ⟺ `fault` 있음이다. 그리고
`domain_model` §3.5 에 **`AlarmGrade`**(Critical/Warning/Info)가 또 있다(`probe-robot` 소관).

**함의** — `HealthGrade` 는 이제 **파생값**이다: `Critical` = fault 있음 · `Degraded` = 저전력 ·
`Offline` = 미보고 · `Nominal` = 나머지. 즉 `(fault, battery, 보고 여부)` 세 사실의 **요약**이다.
요약은 편하지만 **저자가 둘이 되는 함정**(#141)의 후보다.

**내 의견** — 지금은 남긴다. `HealthGrade` 는 **로스터가 읽는 표시 어휘**이고 `RobotFault` 는
**판정 입력**이라 청중이 다르다. 다만 ⓐ `Offline` 이 이 enum 에 얹혀 있는 것은 어색하다(연결은
별 축이다 — C# 은 `ConnectionState` 를 따로 뒀다) ⓑ 슬라이스 ③ 에서 로스터 서열을 다시 쓸 때
**`HealthGrade` 를 은퇴시키고 `RobotStatus` 를 세 축 + 연결에서 직접 파생**시키는 편이 더
깨끗할 수 있다. **③ 착수 시 판단하자.**

### D. **파생값이 계약에 실체로 서 있다 — `RobotStatus`**

**사실** — `RobotStatus`(준비·작업중·충전중·오류·오프라인)는 스냅샷에서 계산되지만 와이어에
**값으로** 실린다. C# `OperationState`(READY/BUSY/…)도 같은 부류다.

**함의** — 파생값을 계약에 두는 것은 *의도된 선택*이다(`wire.rs` 주석: *"판정 주체를 서버
하나로 유지"*). 위험은 **원본과 파생이 갈라지는 것** — 클라가 `mode`·`fault` 를 함께 받으면서
`status` 도 받으면, 셋이 어긋난 프레임을 그릴 수 있다.

**내 의견** — 파생을 서버에 두는 것은 계속 맞다(클라마다 다시 구현하면 그게 더 나쁘다).
대신 **③ 에서 불변식 테스트 한 줄**을 둔다: *"`status == Fault` ⟺ `fault` 가 있다"* 류.

### E. **우리에게 「예약」 축이 없다 — C# 은 그것을 상태로 뒀다**

**사실** — C# `OperationState` 에 **`RESERVED`** 와 **`CONDITIONAL_READY`** 가 있다.
우리는 `is_available()` 불 하나로 답하고, 충전 사이클만 `charging: bool` 로 따로 나른다.

**함의** — 지금은 아프지 않다(배차가 한 틱 안에서 끝난다). 아파지는 순간은 **예약이 시간을
가질 때** — 다구간 오더 · 협력 이송 · 층간 인계(B28: *"1층이 2층에게 나 SIM-01 보낼 거야"* =
정확히 `RESERVED` 다). `CONDITIONAL_READY` 도 실재하는 개념이다(*"배터리가 이 작업에는
충분하지만 다음 작업에는 아니다"*).

**내 의견** — **지금 만들지 않는다.** 다만 **B28 에 이 대응을 적어 둔다** — 층간 인계 3상을
구현할 때 *"예약 상태를 신설할지"* 가 첫 결정이 되고, 그때 이 낱말이 이미 남의 계약에 있다는
사실이 근거가 된다.

### F. **`Paused` 의 집이 세 시스템 다 다르다 — 우리 선택은 잠정이다**

| 어디에 두었나 | 출처 |
|---|---|
| ~~**실행 축**~~ (`RobotRunState::Paused`) | ~~우리 (초안)~~ |
| **독립 불** (`paused`) | VDA5050 · **✅ 우리 (확정, #148)** |

✅ **해소 (#148) — 불로 뺐다. 결정 근거는 Master 가 준 것이다.**

> *"RunState 의 열거형 값들은 전부 -ing 를 뜻하지. Idle 도 사실상 Idling 으로 표현해도
> 무방하고, 근데 **Paused 는 과거형** 있잖아? Pausing 이라면 모를까."*

**시제가 소속 판정이다.** 실행 축의 값은 전부 **진행형** — *"지금 무엇을 하는 중"* 이다.
`Paused` 는 과거분사, 즉 **결과 상태**이고 *"붙잡혀 있음"* 이지 하는 일이 아니다. `Pausing` 이면

⚠ **내 원래 논거는 Master 가 기각했고, 그것이 맞다** — *"실행 축에 두면 앞 상태가 소실된다"* 고
적었는데, `currentState`/`prevState` 를 함께 드는 것은 **당연한 관례**이고 그 조합을 쓰는 일이
흔하다(Master). 즉 소실은 **축의 문제가 아니라 설계 게으름**이었다. 그래서 두 가지를 함께 했다:
**`paused` 를 불로 빼고**(시제), **세 축 전부에 `prev_*` 를 두었다**(원장이 든다).

**얻은 것** — `Navigating` + `paused` 와 `Working` + `paused` 가 **다른 상황으로 남는다**.
그리고 `Resume` 이 `current_task.task_type` 을 되읽어 복원하던 코드가 **사라졌다** — 실행 상태를
갈아치우지 않았으니 되돌릴 것이 없다.

## 5. 결정거리 — Master 판단 대기

| | 무엇 | 언제 |
|---|---|---|
| **①** | ⚠ **`safetyState` 를 받아 E-Stop 을 실경로에서 살린다** (§4-A — 결함) | **슬라이스 ③** — AI 판단으로 진행 |
| ~~②~~ | ~~`Paused` 를 독립 불로~~ **✅ 해소 (#148)** — 시제 기준으로 뺐고 `prev_*` 를 함께 세웠다 (§4-F) | 완료 |
| **③** | `HealthGrade` 를 은퇴시키고 `RobotStatus` 를 세 축 + 연결에서 직접 파생할까 (§4-C) | ③ 로스터 서열 재작성 시 |
| **④** | 「예약」 축(`RESERVED`)은 **B28 층간 인계**와 함께 (§4-E) | 트리거 대기 |
| **⑤** | 이상 상세는 `RobotFaultState` 가 아니라 **알람 축(B20)** 이 든다 — 이 근거 등재 (§4-B·G) | 기록만 |
| **⑥** | ⚠ **로봇 층(`probe-robot::RobotInternalState`)이 같은 혼합을 그대로 든다** — 게다가 `can_transition_to(ManualControl)` 이 **false 를 낼 수 있다**(사람이 돌린 열쇠를 SW 가 거부할 수 있다는 뜻이라 틀렸다) · `can_dispatch()` 는 `is_available()` 과 **두 번째 판정자** | **슬라이스 ⑤ 신설** |

---

## 6. ⚠ 어느 표준이 무엇에 권위를 갖는가 (Master #148 교정)

> *"내 경력상 아무리 봐도 VDA5050 은 많이 부족한 프로토콜인데, AI 인 너도 VDA5050 을 앞세워서
> 거기선 이렇게 한다고 이야기하는구나."*

**맞는 지적이고, 실제로 한 번 논거를 잘못 세웠다.** §4-F(`Avoiding` 제거)에서 든 이유 셋 중
*"VDA5050 이 표현 못 한다"* 를 두 번째로 놨는데, 그건 **거꾸로**다 — 관제는 프로토콜보다 많이
알아야 한다(자기 태스크 원장·트래픽·예약을 안다). 전선이 못 나른다는 사실은 *우리가 그 축을
갖지 말아야 할 이유*가 아니라 **어댑터에서 그 값을 채울 수 없다는 사실**일 뿐이다. 그 판단을
조건**으로 둔 선례였다.

### 이 문서의 자료만으로도 VDA5050 의 빈약함이 드러난다

| 자리 | 부족한 것 |
|---|---|
| 실행 축 | `driving`·`paused` **불 둘** — *"섰는데 작업 중인가 대기인가"* 를 못 말한다. **우리 축이 더 풍부하고 그게 맞다** |
| 모드 축 | `SERVICE`·`TEACHIN` 을 우리가 **`Maintenance` 하나로 접는다** — 프로토콜이 거칠어서 **우리가 정보를 잃는다** |
| 진단 | `information[]` 은 규격이 *"논리에 쓰지 말라"* 고 못 박아 **나를 자리가 사실상 없다** |
| 인계 | **master control 간 인계 개념이 없다**(1 AGV = 1 master 전제) — B28 이 *"우리 몫이다"* 로 이미 적어 둔 자리 |
| 운반물 | `loads` 뿐 — 소재 판정 축이 통째로 없다(B26) |
| 형상 | ISO 10218-1 의 **T1/T2 를 나를 수 없다** — 고정 로봇에는 이 프로토콜이 답이 아니다 |

### 그래서 층을 갈라 쓴다

| 무엇에 | 권위 | 왜 |
|---|---|---|
| **안전·모드 어휘** | **ISO 3691-4 · IEC 60204-1** | 규제·인증이 걸려 있다. 실제 권위다 |
| **전선 계약의 하한선** | **VDA5050** | *"벤더가 실제로 무엇을 보내는가"* 라는 **사실**에만. 갭 지적(§4-A `safetyState` 부재 · `operatingMode: ERROR` 없음)은 이 자격으로 유효하다 |

**`paused` 를 불로 뺀 근거도 이 순서로 고쳐 적는다** — ① **시제**(모든 실행 상태는 진행형인데
`Paused` 는 과거분사다, Master #148) ② **앞 상태 보존**(held-while-driving ≠ held-while-working)
③ VDA5050 1:1 은 **부수 이득**.

---

## 7. 남는 한 줄

**동시 보유 집합**으로 두었다. **한 칸에 접어 둔 것은 우리뿐이었다.**

그리고 남의 계약을 읽은 값이 하나 더 있다 — **접힌 축은 그 안에 「없는 값」을 숨긴다.**
`EmergencyStop` 이 모드 칸에 있던 동안 그 값이 **실로봇에서 만들어지지 않는다**는 사실은
보이지 않았다(§4-A). 축을 나눈 첫 이득이 결함 발견이었다는 것이, 이 작업이 리팩터링이 아니라
**결함 수정**이라는 최초 진단과 정확히 같은 이야기다.
