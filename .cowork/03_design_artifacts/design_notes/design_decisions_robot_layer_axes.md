# 로봇 층 상태 축 — 설계 결정과 근거 (TASK-168)

> **근거 노트(번호 없는 문서)** — 현재 결정의 정본 = `domain_model.md` 「로봇 층도 같은 세 축이다」 문단. 이 문서는 그 결정에 이른 논의 기록이며, 정본과 다르면 정본이 맞다.

> **자매 문서** = [design_decisions_robot_state_axes.md](design_decisions_robot_state_axes.md)
> (#148, Fleet 축). 이 문서는 **같은 병이 로봇 층에도 있다**는 것과, 그 층의 폭발
> 반경이 달라 답이 어떻게 갈리는지를 적는다.

---

## 0. 한 줄

`probe-robot::RobotInternalState` 8값은 Fleet 이 #148 에 가른 것과 **같은 혼합**을 그대로
든다. 그런데 실사해 보니 로봇 층의 문제는 Fleet 보다 **한 겹 더 나쁘다** — 8값 중
**넷은 아무도 만들지 않고**, 그중 하나(`ManualControl`)는 **실제로 도는 수동 조작 경로가
그 값을 안 쓰고 옆으로 지나간다.**

---

## 1. 지금 있는 것 — 한 칸에 접힌 세 축

```mermaid
flowchart TB
    subgraph now["RobotInternalState — 한 칸 8값"]
        direction LR
        I[Initializing]:::run
        D[Idle]:::run
        N[Navigating]:::run
        W[Working]:::dead
        A[Avoiding]:::dead
        M[ManualControl]:::dead
        E[EmergencyStop]:::fault
        F[Fault]:::dead
    end

    subgraph axes["실제로는 세 축이다"]
        direction LR
        RUN["**실행 축** — 로봇이 지금 하는 것<br/>진행형만 든다"]:::run
        MODE["**모드 축** — 사람이 물리 열쇠로<br/>SW 는 읽기만"]:::mode
        FAULT["**이상 축** — 로봇이 보고<br/>답은 한 비트"]:::fault
    end

    I --> RUN
    D --> RUN
    N --> RUN
    W --> RUN
    A --> RUN
    M --> MODE
    E --> FAULT
    F --> FAULT

    classDef run fill:#E3F2FD,stroke:#1565C0
    classDef mode fill:#F3E5F5,stroke:#8E24AA
    classDef fault fill:#FFEBEE,stroke:#C62828
    classDef dead stroke-dasharray: 5 5
```

**점선 = 아무도 만들지 않는 값** (§3 실측). `Working` · `Avoiding` · `ManualControl` ·
`Fault` 넷은 **`state.rs` 자기 테스트 밖에서 한 번도 생성되지 않는다.**

---

## 2. 옛 전이도 — `*` 테스트가 이미 답을 적어 두고 있었다

#148 이 얻은 판단 도구 셋(**시제 · 저자 · `*`)** 중 세 번째가 이 파일에서 가장 크게
울린다. `can_transition_to` 의 첫 두 줄이 그대로 증거다:

```rust
// Emergency stop and fault are reachable from any state.
if target == Self::EmergencyStop || target == Self::Fault { return true; }
// Manual control is reachable from any active or idle state.
if target == Self::ManualControl { return matches!(self, Idle | Navigating | Working | Avoiding); }
```

**전이표 앞에 예외가 세 개 서 있다.** 「모든 상태에서 떨어지는 화살표」가 필요하면
그것은 전이가 아니라 **다른 축**이다(#148 `*` 테스트). 세 예외는 정확히 **이상 축 둘 +
모드 축 하나**이고, 남은 진짜 전이표는 실행 축 하나뿐이다.

```mermaid
stateDiagram-v2
    direction LR
    [*] --> Initializing
    Initializing --> Idle
    Idle --> Navigating
    Idle --> Working
    Navigating --> Avoiding
    Avoiding --> Navigating
    Navigating --> Idle
    Working --> Idle
    Avoiding --> Idle

    note left of Initializing
        여기까지가 진짜 전이다.
        아래 셋은 「어디서든」이라 축이 다르다.
    end note
```

---

## 3. 실측 — 8값 중 넷은 아무도 만들지 않는다

전 리포에서 각 값이 **생성되는 자리**(전이 대상 · 필드 초기화)를 셌다.

| 값 | 축 | 로봇 층이 만드나 | 어디서 |
| --- | --- | --- | --- |
| `Initializing` | 실행 | ✅ | `RobotRuntime::new` |
| `Idle` | 실행 | ✅ | 초기화 · 도착 · 취소 · E-Stop 해제 |
| `Navigating` | 실행 | ✅ | `start_navigation` |
| **`Working`** | 실행 | ⛔ **없다** | `state.rs` 테스트 전용 |
| **`Avoiding`** | 실행 | ⛔ **없다** | `state.rs` 테스트 + `error.rs` 예시 |
| **`ManualControl`** | **모드** | ⛔ **없다** | `state.rs` 테스트 전용 |
| `EmergencyStop` | 이상 | ✅ | `emergency_stop` · 알람 Emergency/Critical |
| **`Fault`** | 이상 | ⛔ **없다** | `state.rs` 테스트 전용 |

### 3-1. ⚠ 가장 나쁜 한 건 — 수동 조작이 실재하는데 그 값을 안 쓴다

`ManualControl` 이 **비어 있는 이유가 「아직 안 만들어서」가 아니다.** 수동 조작 경로는
이미 있다 — `probe-runtime::teleop` 이 ADR-018 의 **2모드 배타 hold-to-run** 을 구현하고
`TeleopMode`(주행 / 어태치먼트)를 자기 열거로 든다. 그런데 그 경로는 **`RobotRuntime` 의
상태를 건드리지 않는다.**

그래서 지금 **사람이 조이스틱으로 로봇을 몰고 있어도 `RobotInternalState` 는 `Idle` 이고,
`can_dispatch()` 가 참이다.** #148 이 Fleet 축에서 고친 결함(*"수동 로봇에 작업이
할당되던 것"*)의 **로봇 층 판**이고, 이쪽은 아직 안 고쳐졌다.

### 3-2. 그리고 `can_dispatch()` 는 두 번째 판정자다

Fleet 은 #148 에서 작업 할당을 **허용 한 줄**로 세웠다:

```
mode.is_automatic() && fault.is_clear() && current_task.is_none()
```

로봇 층에는 `can_dispatch()` 가 따로 있고 그 정의가 **`state == Idle`** 이다. 판정자가
둘이면 언젠가 갈리고, 갈렸을 때 **어느 쪽이 참인지 정할 방법이 없다.**

---

## 4. 갈라야 하는가 — 폭발 반경이 Fleet 과 다르다

| | Fleet 축 (#148) | 로봇 층 (이 Task) |
| --- | --- | --- |
| 소비자 | 서버 · 화면 · 되감기 · VDA5050 어댑터 | **크레이트 3개**(`probe-robot` · `probe-runtime` · `probe-tests`) |
| 계약 노출 | REST · WS · proto · 되감기 세그먼트 | **없다** — 전선을 안 탄다 |
| 되감기 호환 | 제약이었다 | **무관** |
| 참조 | 광범위 | 99 (그중 **state.rs 테스트가 절반**) |

**계약을 안 타는 것이 이 층의 결정적 차이다.** Fleet 은 옛 세그먼트 호환 때문에 `Option`
칸을 늘리고 한 릴리즈 동안 옛 필드를 함께 살렸지만, 로봇 층은 **그냥 갈라도 된다.**

---

## 5. 결정 — 세 축 + 「모드는 입력이다」

```mermaid
flowchart LR
    subgraph after["갈랐을 때"]
        direction TB
        subgraph run["RobotRunState — 실행"]
            R1[Initializing] --> R2[Idle]
            R2 --> R3[Navigating]
            R3 --> R4[Avoiding]
            R4 --> R3
            R3 --> R2
            R4 --> R2
        end
        subgraph mode["RobotModeState — 모드"]
            M1["Unknown · Automatic · SemiAutomatic<br/>Manual · Maintenance"]
        end
        subgraph fault["RobotFaultState — 이상"]
            F1["None · Fault · EmergencyStop"]
        end
    end

    KEY(["물리 열쇠 / teleop 게이팅"]) -->|사람| mode
    SENSE(["안전 감시 · 알람"]) -->|로봇| fault
    PLAN(["작업 지시"]) -->|관제| run

    mode --> GATE{{"can_dispatch =<br/>automatic ∧ clear ∧ Idle"}}
    fault --> GATE
    run --> GATE

    style GATE fill:#E8F5E9,stroke:#2E7D32
```

### 5-1. 어휘는 Fleet 것을 그대로 쓴다 — 새로 짓지 않는다

`ports/probe-fleet-interface` 가 이미 `RobotModeState`(5값) · `RobotFaultState`(3값) 을
ISO 3691-4 · IEC 60204-1 근거로 들고 있다. **로봇 층이 다른 낱말을 지으면 어댑터가
번역표를 하나 더 들게 되고, 그 표가 드리프트 자리가 된다.**

⚠ **다만 크레이트 의존 방향을 뒤집지 않는다** — `probe-robot` 이 `probe-fleet-interface`
를 당기면 로봇 도메인이 관제 포트에 매인다. 〔결정거리 ①, §7〕

### 5-2. 실행 축은 Fleet 과 **한 값 다르다** — `Avoiding` 이 남는다

#148 이 `Avoiding` 을 Fleet 축에서 뺀 근거가 *"국소 장애물 회피는 `probe-robot` 에 산다"*
였다. **그 말이 이 층에서는 그대로 「남긴다」는 뜻이다.** 관제에는 회피가 `driving` 이지만
로봇 자신에게는 다른 일이다.

| | Fleet `RobotRunState` | 로봇 `RobotRunState` |
| --- | --- | --- |
| 값 | Initializing · Idle · Navigating · Working | Initializing · Idle · Navigating · **Avoiding** · Working? |

### 5-3. `Working` 은 어떻게 할 것인가 — 만들 자리를 함께 세우거나, 빼거나

`Working` 은 전이표에 있고(`Idle → Working`) **생산자가 없다.** 두 길뿐이다:

- **ⓐ 남기고 생산자를 세운다** — 작업 스텝(집기·놓기)이 로봇 층에 도착할 때. 지금
  `TaskSpec` 은 waypoint 만 든다.
- **ⓑ 뺀다** — 없는 값을 계약에 두면 화면이 없는 약속을 하는 것과 같은 부류다.

**AI 의견 = ⓐ 남긴다.** 이 값은 *"곧 온다"* 가 맞다(작업 명령 도메인 ADR-021 이 StepKind
를 이미 고정했고 로봇 층이 그것을 받는 것은 시간 문제다). `ManualControl` 과 다르다 —
저쪽은 **경로가 이미 도는데 값을 안 쓰는 것**이고 이쪽은 **경로가 아직 없는 것**이다.
〔결정거리 ②〕

### 5-4. 모드는 **전이가 아니라 입력**이다

지금 `can_transition_to(ManualControl)` 은 **false 를 낼 수 있다** — `Initializing` ·
`EmergencyStop` · `Fault` 에서 거절한다. 그것은 *"사람이 돌린 열쇠를 소프트웨어가
거부한다"* 는 뜻이라 **틀렸다**(IEC 60204-1 §9.2.3.5 — 선택기는 잠기고 SW 는 읽기만 한다).

갈고 나면 이 문장 자체가 **쓸 수 없게 된다** — 모드는 `transition_to` 의 인자가 아니라
별도 칸이라 거절할 문법이 없다. #148 의 규율 그대로다: *위험은 경고가 아니라 구조로
불가능하게.*

---

## 6. 슬라이스 분할

| | 무엇 | 왜 여기서 |
| --- | --- | --- |
| **①** | **축 분리** — `RobotRunState` · `mode` · `fault` 칸 + 전이표에서 예외 3줄 제거 | 계약을 안 타므로 한 번에 간다 |
| **②** | **판정 하나로** — `can_dispatch()` 를 허용 한 줄로(자동 ∧ 이상 없음 ∧ Idle) + `RobotError::NotIdle` 이 사유를 축별로 말한다 | 판정자가 둘인 상태를 오래 두지 않는다 |
| **③** | ⚠ **teleop 결선** — hold-to-run 이 잡히면 모드가 `Manual` 이 되고, 놓으면 돌아온다 | **§3-1 결함이 여기서 닫힌다.** ①② 만 하면 모드 칸은 여전히 아무도 안 만든다 |

⚠ **③ 을 빼면 이 Task 는 결함을 안 고친 것이다** — 축만 갈라 놓고 `ManualControl` 이
비어 있던 자리에 `mode` 가 비어 있게 된다. 이름만 바뀐다.

---

## 7. 결정 (Master #151 — 셋 다 확정)

| | 무엇 | 결정 |
| --- | --- | --- |
| **①** | 어휘를 어디에 둘 것인가 | ✅ **로봇 층에 자기 것 + 어댑터 번역.** 로봇 도메인이 관제 포트에 매이면 안 된다. 번역표는 **한 곳**(`probe-tests::robot_fleet_axes`)에만 서므로 드리프트 반경이 작고, 그 한 곳이 *"두 층이 같은 말을 하는가"* 를 테스트로 붙잡을 자리가 된다. 〔2026-12-19 갱신〕 실제 경로가 생긴 뒤 번역은 관제 링크의 전송 계약을 거친다(로봇 `servers/robot/src/fleet_link.rs` 가 쓰고 conduit 어댑터 `handover.rs` 가 읽는다) — 그 경로 밖에 따로 선 `robot_fleet_axes` 는 아무것도 지키지 않아 지우고, 같은 질문(모드 · 실행의 모든 낱말이 관제에 같은 낱말로 닿고 일 배정 판정이 바뀌지 않는가)은 로봇 `fleet_link` 시험 `every_mode_and_run_word_reaches_the_fleet_as_the_same_word` 가 실제 경로에서 붙잡는다. 고장 축은 번역되지 않는다 — 관제가 알람 등급으로 판정하고 conduit 시험이 지킨다 |
| **②** | `Working` 을 남기나 빼나 | ✅ **남긴다.** 경로가 아직 없는 것이지 안 올 것이 아니다 — ADR-021 이 StepKind 를 이미 고정했다. `ManualControl` 과 다르다: 저쪽은 **경로가 도는데 값을 안 쓰는 것**이라 결함이고, 이쪽은 「곧 온다」다 |
| **③** | teleop 결선을 이번에 하나 | ✅ **한다.** 빼면 축만 갈라 놓고 모드 칸이 여전히 비어 **이름만 바뀐다** |

### 7-1. ① 이 만드는 규율 — 번역표는 테스트가 지킨다

어휘를 각자 들면 *"두 층이 갈렸다"* 가 조용히 일어날 수 있다. 그래서 번역이 사는 그
한 곳에 **양방향 전수 테스트**를 세운다 — 로봇 층의 모든 값이 Fleet 값으로 가고,
`#[non_exhaustive]` 에 값이 붙으면 `match` 가 컴파일에서 멈춘다.

---

## 8. 아직 안 풀린 것 (정직하게)

- **모드의 실효 도래는 여전히 첫 실어댑터다**(이월 B2). teleop 결선은 **시뮬·로컬 경로**의
  모드를 만들 뿐이고, 실AGV 의 열쇠 상태는 VDA5050 어댑터가 물려야 온다.
- **`Avoiding` 의 생산자도 아직 없다.** 이 Task 는 값을 실행 축에 남기기만 하고, 국소 회피
  플래너가 그것을 세우는 것은 별개다(플러그인 층).
- **`Fault` 의 생산자** — 알람 축이 `AlarmGrade` 로 이미 말하고 있어 `RobotFaultState::Fault`
  와 이중이다. Fleet 쪽 B20(알람 축 배선)과 같은 자리라 그쪽과 함께 본다.
